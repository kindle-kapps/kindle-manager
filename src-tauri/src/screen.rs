use crate::{background, device::Mode, fail, write_local, Result, Shared};
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::read::GzDecoder;
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
use serde::Serialize;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::PathBuf,
    sync::OnceLock,
};

const WIDTH: usize = 600;
const HEIGHT: usize = 800;
const STRIDE: usize = 608;
const SIZE: usize = STRIDE * HEIGHT;
const DEMO: &[u8] = include_bytes!("../fixtures/framebuffer.png");

fn decode(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() != SIZE {
        return Err(fail(
            "El framebuffer no tiene el tamaño previsto para el Kindle de 8.ª generación.",
        ));
    }
    let mut visible = Vec::with_capacity(WIDTH * HEIGHT);
    for row in bytes.chunks_exact(STRIDE) {
        visible.extend_from_slice(&row[..WIDTH]);
    }
    Ok(visible)
}

fn demo() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let visible = image::load_from_memory(DEMO)
            .expect("Imagen de simulación válida")
            .to_luma8();
        let mut bytes = vec![0; SIZE];
        for (src, dst) in visible
            .as_raw()
            .chunks_exact(WIDTH)
            .zip(bytes.chunks_exact_mut(STRIDE))
        {
            dst[..WIDTH].copy_from_slice(src);
        }
        bytes
    })
}

fn pixels(app: &crate::App, mode: Mode) -> Result<Vec<u8>> {
    if mode == Mode::Simulator {
        return decode(demo());
    }
    let ssh = app.wifi()?;
    let script = r#"
        case "$(cat /proc/usid)" in ???0K9*|???0KA*|???0DU*) ;; *) exit 15;; esac
        if [ -r /sys/class/graphics/fb0/bits_per_pixel ]; then
            [ "$(cat /sys/class/graphics/fb0/bits_per_pixel)" = 8 ] || exit 16
        fi
        if command -v gzip >/dev/null 2>&1; then
            dd if=/dev/fb0 bs=608 count=800 2>/dev/null | gzip -1
        else
            dd if=/dev/fb0 bs=608 count=800 2>/dev/null
        fi
    "#;
    let raw = ssh.exec(script, SIZE + 4096, 3).map_err(|_| fail("No se pudo capturar la pantalla en formato 600 × 800. Comprueba que KOReader sigue abierto."))?;
    if raw.starts_with(&[0x1f, 0x8b]) {
        let mut bytes = Vec::with_capacity(SIZE);
        GzDecoder::new(raw.as_slice())
            .take((SIZE + 1) as u64)
            .read_to_end(&mut bytes)?;
        decode(&bytes)
    } else {
        decode(&raw)
    }
}

fn png(visible: &[u8]) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    PngEncoder::new(&mut output).write_image(
        visible,
        WIDTH as u32,
        HEIGHT as u32,
        ExtendedColorType::L8,
    )?;
    Ok(output)
}

#[derive(Serialize)]
pub struct Frame {
    hash: String,
    image: Option<String>,
}

#[tauri::command]
pub async fn live_frame(
    app: Shared<'_>,
    mode: Mode,
    previous: Option<String>,
) -> std::result::Result<Frame, String> {
    background(app, move |app| {
        let visible = pixels(&app, mode)?;
        let mut hasher = DefaultHasher::new();
        visible.hash(&mut hasher);
        let hash = format!("{:016x}", hasher.finish());
        let image = if previous.as_deref() == Some(hash.as_str()) {
            None
        } else {
            Some(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(png(&visible)?)
            ))
        };
        Ok(Frame { hash, image })
    })
    .await
}

#[tauri::command]
pub async fn save_frame(
    app: Shared<'_>,
    mode: Mode,
    destination: PathBuf,
    displayed: Option<String>,
) -> std::result::Result<(), String> {
    background(app, move |app| {
        if destination
            .extension()
            .and_then(|s| s.to_str())
            .is_none_or(|s| !s.eq_ignore_ascii_case("png"))
        {
            return Err(fail("Selecciona un archivo PNG."));
        }
        let bytes = if let Some(frame) = displayed {
            let encoded = frame
                .strip_prefix("data:image/png;base64,")
                .filter(|s| s.len() <= 800_000)
                .ok_or_else(|| fail("La captura mostrada no es un PNG válido."))?;
            let bytes = STANDARD.decode(encoded)?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(fail("La captura mostrada no es un PNG válido."));
            }
            bytes
        } else {
            png(&pixels(&app, mode)?)?
        };
        write_local(&destination, &bytes, true)
    })
    .await
}

#[tauri::command]
pub async fn refresh_eink(app: Shared<'_>, mode: Mode) -> std::result::Result<(), String> {
    background(app, move |app| {
        if mode == Mode::Device {
            app.wifi()?.exec(
                "cd /mnt/us/koreader && LD_LIBRARY_PATH=libs ./fbink -q -s -f",
                1024,
                5,
            )?;
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_stride_per_row() {
        let mut sample = vec![0xff; SIZE];
        sample[..WIDTH].fill(42);
        sample[STRIDE..STRIDE + WIDTH].fill(51);
        let image = decode(&sample).unwrap();
        assert_eq!(image.len(), 600 * 800);
        assert_eq!(&image[598..602], &[42, 42, 51, 51]);
        assert!(decode(&sample[1..]).is_err());
        assert_eq!(decode(demo()).unwrap().len(), WIDTH * HEIGHT);
    }
}
