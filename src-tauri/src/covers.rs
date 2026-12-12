use crate::{
    device::{file_name, DeviceTransport},
    fail,
    library::{ext, image, natural, protected},
    picture, Result,
};
use quick_xml::{
    events::{BytesStart, Event},
    Reader, XmlVersion,
};
use std::io::{self, Read, Seek, SeekFrom};
use zip::ZipArchive;

const WIDTH: u32 = 300;
const HEIGHT: u32 = 440;
const IMAGE_LIMIT: u64 = 10 * 1024 * 1024;
const XML_LIMIT: u64 = 512 * 1024;

struct BookFile<'a> {
    device: &'a dyn DeviceTransport,
    path: &'a str,
    size: u64,
    position: u64,
    start: u64,
    buffer: Vec<u8>,
    budget: u64,
}

impl<'a> BookFile<'a> {
    fn open(device: &'a dyn DeviceTransport, path: &'a str) -> Result<Self> {
        Ok(Self {
            device,
            path,
            size: device.size(path)?,
            position: 0,
            start: 0,
            buffer: Vec::new(),
            budget: 18 * 1024 * 1024,
        })
    }
}

impl Read for BookFile<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        const CHUNK: u64 = 128 * 1024;
        if out.is_empty() || self.position >= self.size {
            return Ok(0);
        }
        if self.position < self.start || self.position - self.start >= self.buffer.len() as u64 {
            self.start = self.position / CHUNK * CHUNK;
            let length = CHUNK.min(self.size - self.start);
            self.budget = self
                .budget
                .checked_sub(length)
                .ok_or_else(|| io::Error::other("Límite de lectura de la portada alcanzado."))?;
            self.buffer.resize(length as usize, 0);
            match self.device.read_at(self.path, self.start, &mut self.buffer) {
                Ok(actual) if actual == length as usize => {}
                outcome => {
                    self.buffer.clear();
                    return Err(match outcome {
                        Err(error) => io::Error::other(error),
                        Ok(_) => io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "El libro cambió durante la lectura.",
                        ),
                    });
                }
            }
        }
        let offset = (self.position - self.start) as usize;
        let length = out.len().min(self.buffer.len() - offset);
        out[..length].copy_from_slice(&self.buffer[offset..offset + length]);
        self.position += length as u64;
        Ok(length)
    }
}

impl Seek for BookFile<'_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.position = match from {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.size.checked_add_signed(offset),
        }
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Posición de lectura inválida.")
        })?;
        Ok(self.position)
    }
}

fn asset<R: Read + Seek>(archive: &mut ZipArchive<R>, path: &str, limit: u64) -> Result<Vec<u8>> {
    let entry = archive.by_name(path)?;
    if entry.size() > limit
        || entry.is_dir()
        || entry.is_symlink()
        || entry.enclosed_name().is_none()
    {
        return Err(fail("El recurso de portada no es un archivo válido."));
    }
    let mut bytes = Vec::new();
    entry.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(fail("La portada supera el límite de tamaño."));
    }
    Ok(bytes)
}

fn attr(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    tag.try_get_attribute(name)
        .ok()??
        .normalized_value(XmlVersion::Implicit1_0)
        .ok()
        .map(|value| value.into_owned())
}

fn resolve_href(package: &str, href: &str) -> Option<String> {
    let raw = href.split(['#', '?']).next()?;
    let path = percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .ok()?;
    if path.starts_with('/') || path.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut parts = package
        .rsplit_once('/')
        .map_or(Vec::new(), |(parent, _)| parent.split('/').collect());
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    let resolved = parts.join("/");
    (!resolved.is_empty()).then_some(resolved)
}

fn epub_cover<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Option<String> {
    let container = asset(archive, "META-INF/container.xml", XML_LIMIT).ok()?;
    let mut reader = Reader::from_reader(container.as_slice());
    let package = loop {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == "rootfile" => {
                if let Some(path) = attr(&tag, "full-path") {
                    break path;
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    };
    let content = asset(archive, &package, XML_LIMIT).ok()?;
    let mut reader = Reader::from_reader(content.as_slice());
    let mut legacy_id = None;
    let mut images = Vec::new();
    loop {
        let tag = match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) => tag,
            Event::Eof => break,
            _ => continue,
        };
        match tag.local_name().as_ref() {
            "meta" if attr(&tag, "name").as_deref() == Some("cover") => {
                legacy_id = attr(&tag, "content");
            }
            "item" => {
                let Some(href) = attr(&tag, "href") else {
                    continue;
                };
                let Some(path) = resolve_href(&package, &href).filter(|path| image(path)) else {
                    continue;
                };
                if attr(&tag, "properties")
                    .is_some_and(|props| props.split_whitespace().any(|name| name == "cover-image"))
                {
                    return Some(path);
                }
                if let Some(id) = attr(&tag, "id") {
                    images.push((id, path));
                }
            }
            _ => {}
        }
    }
    let legacy_id = legacy_id?;
    images
        .into_iter()
        .find_map(|(id, path)| (id == legacy_id).then_some(path))
}

pub fn cover(device: &dyn DeviceTransport, path: &str) -> Result<Option<String>> {
    if protected(path) {
        return Ok(None);
    }
    if image(path) {
        return Ok(picture(&device.read(path, IMAGE_LIMIT)?, WIDTH, HEIGHT).ok());
    }
    for folder in crate::status::metadata_paths(path)
        .iter()
        .filter_map(|s| s.rsplit_once('/').map(|(folder, _)| folder))
    {
        if let Ok(entries) = device.list(folder) {
            for item in entries
                .iter()
                .filter(|item| item.name.starts_with("cover.") && image(&item.name))
            {
                if let Ok(cover) = device
                    .read(&item.path, IMAGE_LIMIT)
                    .and_then(|bytes| picture(&bytes, WIDTH, HEIGHT))
                {
                    return Ok(Some(cover));
                }
            }
        }
    }
    let format = ext(path);
    if matches!(format.as_str(), "mobi" | "azw3") {
        let data = crate::manga::mobi_cover(&mut BookFile::open(device, path)?, IMAGE_LIMIT)?;
        return Ok(data.and_then(|data| picture(&data, WIDTH, HEIGHT).ok()));
    }
    if !matches!(format.as_str(), "epub" | "cbz") {
        return Ok(None);
    }
    let mut archive = ZipArchive::new(BookFile::open(device, path)?)?;
    if format == "epub" {
        if let Some(path) = epub_cover(&mut archive) {
            if let Ok(cover) = asset(&mut archive, &path, IMAGE_LIMIT)
                .and_then(|data| picture(&data, WIDTH, HEIGHT))
            {
                return Ok(Some(cover));
            }
        }
    }
    let mut names = archive
        .file_names()
        .filter(|name| {
            image(name)
                && !name.contains("__MACOSX")
                && !file_name(name).starts_with("._")
                && (format == "cbz" || file_name(name).to_ascii_lowercase().contains("cover"))
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    names.sort_by(|a, b| natural(a, b));
    for name in names.iter().take(6) {
        if let Ok(cover) =
            asset(&mut archive, name, IMAGE_LIMIT).and_then(|data| picture(&data, WIDTH, HEIGHT))
        {
            return Ok(Some(cover));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Local;
    use std::{fs::File, io::Write};
    use zip::{write::SimpleFileOptions, ZipWriter};

    const PNG: &[u8] = include_bytes!("../fixtures/framebuffer.png");

    #[test]
    fn follows_epub_cover_metadata_even_when_its_filename_is_generic() {
        let temp = tempfile::tempdir().unwrap();
        let device = Local {
            root: temp.path().into(),
        };
        let file = File::create(temp.path().join("Libro.epub")).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        zip.start_file("META-INF/container.xml", options).unwrap();
        zip.write_all(br#"<container><rootfiles><rootfile full-path="OPS/package.opf"/></rootfiles></container>"#).unwrap();
        zip.start_file("OPS/package.opf", options).unwrap();
        zip.write_all(br#"<package><manifest><item id="front" href="../Art/foto%201.png" properties="nav cover-image"/></manifest></package>"#).unwrap();
        zip.start_file("Art/foto 1.png", options).unwrap();
        zip.write_all(PNG).unwrap();
        zip.finish().unwrap();

        assert!(cover(&device, "Libro.epub")
            .unwrap()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(resolve_href("OPS/package.opf", "../../fuera.png").is_none());
    }

    #[test]
    fn reads_cover_from_a_cbz_larger_than_the_thumbnail_read_budget() {
        let temp = tempfile::tempdir().unwrap();
        let device = Local {
            root: temp.path().into(),
        };
        let file = File::create(temp.path().join("Tomo.cbz")).unwrap();
        let mut zip = ZipWriter::new(file);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("extra.bin", options).unwrap();
        let block = vec![0; 1024 * 1024];
        for _ in 0..30 {
            zip.write_all(&block).unwrap();
        }
        zip.start_file("p10.png", options).unwrap();
        zip.write_all(b"not an image").unwrap();
        zip.start_file("p2.png", options).unwrap();
        zip.write_all(PNG).unwrap();
        zip.finish().unwrap();

        assert!(cover(&device, "Tomo.cbz")
            .unwrap()
            .unwrap()
            .starts_with("data:image/png;base64,"));
    }
}
