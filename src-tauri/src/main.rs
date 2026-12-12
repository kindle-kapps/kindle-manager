#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod covers;
mod device;
mod jobs;
mod library;
mod lua;
mod manga;
mod screen;
mod settings;
mod status;
mod tools;

use base64::{engine::general_purpose::STANDARD, Engine};
use device::{DeviceTransport, Local, Mode, Ssh, Usb};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Cursor, Write},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{Manager, State};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub fn fail(text: impl Into<String>) -> Box<dyn std::error::Error + Send + Sync> {
    std::io::Error::other(text.into()).into()
}

pub fn write_local(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| fail("Ruta del PC no válida."))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    if replace {
        file.persist(path).map_err(|e| e.error)?;
    } else {
        file.persist_noclobber(path).map_err(|e| e.error)?;
    }
    Ok(())
}

pub fn picture(data: &[u8], w: u32, h: u32) -> Result<String> {
    let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode()?.thumbnail(w, h);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(out.into_inner())
    ))
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    mode: Mode,
    name: String,
    hide_serial: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::Device,
            name: "Mi Kindle".into(),
            hide_serial: true,
        }
    }
}

struct App {
    data: PathBuf,
    sim: Arc<Local>,
    runtime: Arc<tokio::runtime::Runtime>,
    ssh: Mutex<Option<Arc<Ssh>>>,
    usb: Mutex<Option<Usb>>,
    discovery: Mutex<()>,
    mutations: Mutex<()>,
    jobs: Arc<jobs::Queue>,
}

impl App {
    fn new(data: PathBuf) -> Result<Self> {
        fs::create_dir_all(&data)?;
        let sim = Arc::new(Local {
            root: data.join("simulador"),
        });
        if sim.size(".km-sim-ready").is_err() {
            for folder in [
                "documents/Cómics",
                "documents/Notas",
                "documents/Cuaderno de viaje.sdr",
                "koreader/settings",
                "koreader/patches",
                "koreader/fonts",
                "system",
            ] {
                sim.mkdir(folder)?;
            }
            for (file, bytes) in [
                ("system/version.txt", "Kindle 5.16.2.1.1"),
                ("koreader/git-rev", "2025.10"),
                ("JAILBROKEN.txt", "Demo WinterBreak"),
                (
                    "documents/Cuaderno de viaje.txt",
                    "Cuaderno de viaje\n\nCuando llegamos al valle, el sol ya estaba bajo.",
                ),
                ("documents/Notas/Ideas.txt", "Una biblioteca portátil.\n"),
                (
                    "documents/._Cuaderno de viaje.txt",
                    "Archivo auxiliar de ejemplo.",
                ),
                (
                    "documents/Cuaderno de viaje.sdr/metadata.txt.lua",
                    r#"return { percent_finished = 0.64, doc_props = { title = "Cuaderno de viaje", authors = "Inés Vidal" }, annotations = {{ text = "el sol ya estaba bajo", note = "Primera visita al valle", page = 18 }} }"#,
                ),
                (
                    "koreader/settings.reader.lua",
                    r#"return { lastfile = "/mnt/us/documents/Cuaderno de viaje.txt", night_mode = false, page_turns_tap_zones = "left_right", full_refresh_count = 6, night_full_refresh_count = 3, screensaver_type = "cover", footer = { battery = true, time = true, percentage = true } }"#,
                ),
                (
                    "koreader/settings/gestures.lua",
                    r#"return { gesture_reader = { one_finger_swipe_right_edge_up = { increase_font = 1 } } }"#,
                ),
                (
                    "koreader/patches/2-manga-sin-modo-oscuro.lua",
                    "-- Parche de ejemplo del simulador.\n",
                ),
            ] {
                if sim.size(file).is_err() {
                    sim.write(file, bytes.as_bytes(), false)?;
                }
            }
            sim.write(".km-sim-ready", b"1", false)?;
        }
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?,
        );
        Ok(Self {
            data,
            sim,
            runtime,
            ssh: Mutex::new(None),
            usb: Mutex::new(None),
            discovery: Mutex::new(()),
            mutations: Mutex::new(()),
            jobs: jobs::Queue::new(),
        })
    }

    fn usb(&self) -> Option<Usb> {
        self.usb
            .lock()
            .unwrap()
            .clone()
            .filter(|usb| usb.root.is_dir())
    }

    fn wifi(&self) -> Result<Arc<Ssh>> {
        self.ssh
            .lock()
            .unwrap()
            .as_ref()
            .filter(|ssh| ssh.connected())
            .cloned()
            .ok_or_else(|| fail("Activa el servidor SSH en KOReader y pulsa «Buscar mi Kindle»."))
    }

    fn transport(&self, mode: Mode) -> Result<Arc<dyn DeviceTransport>> {
        if mode == Mode::Simulator {
            return Ok(self.sim.clone());
        }
        if let Some(usb) = self.usb() {
            return Ok(Arc::new(Local { root: usb.root }));
        }
        if let Ok(ssh) = self.wifi() {
            return Ok(ssh);
        }
        Err(fail("Conecta el Kindle por USB o activa el servidor SSH de KOReader. Para que aparezca por USB, sal de KOReader y vuelve a conectar el cable."))
    }

    fn discover(&self, scan: bool, address: Option<Ipv4Addr>) -> Result<()> {
        let _guard = self.discovery.lock().unwrap();
        *self.usb.lock().unwrap() = device::find_usb();
        if let Ok(ssh) = self.wifi() {
            if address.is_none_or(|ip| ssh.ip == ip) && ssh.exec("true", 50, 2).is_ok() {
                return Ok(());
            }
        }
        *self.ssh.lock().unwrap() = None;
        let key = device::key_path()?;
        if !key.is_file() {
            if scan {
                return Err(fail("Instala la clave SSH con el asistente de conexión. El USB ya se ha comprobado."));
            }
            return Ok(());
        }
        let saved = self.data.join("kindle-ip");
        let pin = self.data.join("kindle-host-key");
        let preferred = address.or_else(|| fs::read_to_string(&saved).ok()?.trim().parse().ok());
        let try_ip = |ip| Ssh::connect(ip, &key, &pin, self.runtime.clone());
        let mut connection = preferred.and_then(|ip| try_ip(ip).ok());
        if connection.is_none() && scan && address.is_none() {
            connection = device::candidates()
                .into_iter()
                .filter(|ip| Some(*ip) != preferred)
                .find_map(|ip| try_ip(ip).ok());
        }
        if let Some(ssh) = connection {
            write_local(&saved, ssh.ip.to_string().as_bytes(), true)?;
            *self.ssh.lock().unwrap() = Some(Arc::new(ssh));
        } else if scan {
            if self.usb().is_none() || address.is_some() {
                return Err(fail("No se encontró el Kindle por wifi. Conecta el PC y el Kindle a la misma red y activa Ajustes → Red → SSH server en KOReader. Si el Kindle cambió de identidad SSH, vuelve a vincularlo por USB."));
            }
        }
        Ok(())
    }
}

type Shared<'a> = State<'a, Arc<App>>;

async fn background<T: Send + 'static>(
    app: Shared<'_>,
    operation: impl FnOnce(Arc<App>) -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || operation(app))
        .await
        .map_err(|e| format!("La operación se interrumpió: {e}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn get_preferences(app: Shared<'_>) -> Preferences {
    fs::read(app.data.join("preferencias.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[tauri::command]
async fn save_preferences(
    app: Shared<'_>,
    mut preferences: Preferences,
) -> std::result::Result<(), String> {
    background(app, move |app| {
        preferences.name = preferences
            .name
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(50)
            .collect();
        if preferences.name.is_empty() {
            return Err(fail("Escribe un nombre para tu Kindle."));
        }
        write_local(
            &app.data.join("preferencias.json"),
            &serde_json::to_vec_pretty(&preferences)?,
            true,
        )
    })
    .await
}

#[tauri::command]
async fn device_status(
    app: Shared<'_>,
    mode: Mode,
    scan: bool,
    address: Option<String>,
) -> std::result::Result<status::Status, String> {
    background(app, move |app| {
        if mode == Mode::Simulator {
            return Ok(status::collect(None, None, Some(app.sim.as_ref()), true));
        }
        let ip = address
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().parse::<Ipv4Addr>())
            .transpose()
            .map_err(|_| fail("Introduce una dirección IPv4 válida."))?;
        if ip.is_some_and(|ip| !ip.is_private() && !ip.is_link_local()) {
            return Err(fail(
                "La dirección del Kindle debe pertenecer a la red local.",
            ));
        }
        if scan {
            app.discover(true, ip)?;
        } else {
            let _ = app.discover(false, ip);
        }
        let usb = app.usb();
        let ssh = app.wifi().ok();
        let transport = app.transport(mode).ok();
        Ok(status::collect(
            usb.as_ref(),
            ssh.as_deref(),
            transport.as_deref(),
            false,
        ))
    })
    .await
}

#[tauri::command]
async fn setup_key(app: Shared<'_>, mode: Mode, relink: bool) -> std::result::Result<(), String> {
    background(app, move |app| {
        if mode == Mode::Simulator {
            return Ok(());
        }
        let _guard = app.discovery.lock().unwrap();
        let usb = device::find_usb()
            .ok_or_else(|| fail("Conecta el Kindle por USB después de salir de KOReader."))?;
        device::install_key(&Local { root: usb.root }, &device::key_path()?)?;
        if let Some(serial) = usb.serial.as_deref() {
            write_local(&app.data.join("kindle-serial"), serial.as_bytes(), true)?;
        }
        if relink {
            let pin = app.data.join("kindle-host-key");
            if pin.exists() {
                fs::remove_file(pin)?;
            }
            *app.ssh.lock().unwrap() = None;
        }
        Ok(())
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            let state = App::new(data).map_err(|e| std::io::Error::other(e.to_string()))?;
            app.manage(Arc::new(state));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_preferences,
            save_preferences,
            device_status,
            setup_key,
            screen::live_frame,
            screen::save_frame,
            screen::refresh_eink,
            jobs::list_jobs,
            jobs::cancel_job,
            jobs::retry_job,
            library::list_library,
            library::library_folder,
            library::move_item,
            library::remove_items,
            library::upload_files,
            library::book_cover,
            manga::manga_preview,
            manga::manga_convert,
            settings::read_settings,
            settings::preview_settings,
            settings::apply_settings,
            settings::setting_backups,
            settings::restore_settings,
            settings::list_assets,
            settings::upload_asset,
            settings::toggle_patch,
            tools::set_amazon,
            tools::set_autostart,
            tools::restart_device,
            tools::archive_koreader,
            tools::export_notes,
            tools::reading_stats
        ])
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar Kindle Manager");
}
