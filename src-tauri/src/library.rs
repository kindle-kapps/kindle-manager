use crate::{
    background,
    device::{clean, file_name, link, DeviceTransport, Item, Mode},
    fail,
    jobs::Work,
    picture, Result, Shared,
};
use serde::Serialize;
use std::{
    cmp::Ordering,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const BOOKS: &[&str] = &["epub", "pdf", "mobi", "azw3", "fb2", "txt", "cbz", "cbr"];
const IMAGES: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tiff", "tif"];

pub fn ext(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
pub fn image(path: &str) -> bool {
    IMAGES.contains(&ext(path).as_str())
}

pub fn protected(path: &str) -> bool {
    path.split('/').any(|part| {
        let name = part.to_ascii_lowercase();
        [
            ".kfx",
            ".azw",
            ".kfx.sdr",
            ".azw.sdr",
            "metadata.kfx.lua",
            "metadata.azw.lua",
        ]
        .iter()
        .any(|suffix| name.ends_with(suffix))
            || (name.starts_with("update") && name.ends_with(".bin"))
    })
}

pub fn component(name: &str) -> Result<&str> {
    clean(name)?;
    let reserved = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if name.trim().is_empty()
        || name.len() > 230
        || name.ends_with(['.', ' '])
        || name.contains(['/', '<', '>', '"', '|', '?', '*'])
        || matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (reserved.len() == 4
            && (reserved.starts_with("COM") || reserved.starts_with("LPT"))
            && reserved.as_bytes()[3].is_ascii_digit())
    {
        return Err(fail("Elige un nombre de archivo válido para Windows."));
    }
    Ok(name)
}

fn documents(path: &str, root: bool) -> Result<&str> {
    clean(path)?;
    if (path == "documents" && root) || path.starts_with("documents/") {
        Ok(path)
    } else {
        Err(fail(
            "La biblioteca solo puede acceder a la carpeta documents.",
        ))
    }
}

fn writable(path: &str) -> Result<&str> {
    if protected(path) {
        Err(fail("Este archivo de Amazon está protegido."))
    } else {
        Ok(path)
    }
}

pub fn walk(
    device: &dyn DeviceTransport,
    root: &str,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<Item>> {
    let mut pending = vec![root.to_string()];
    let mut all = Vec::new();
    while let Some(folder) = pending.pop() {
        check()?;
        for item in device.list(&folder)? {
            if all.len() >= 20_000 {
                return Err(fail(
                    "La carpeta contiene demasiados archivos para esta operación.",
                ));
            }
            if item.directory && !protected(&item.path) {
                pending.push(item.path.clone());
            }
            all.push(item);
        }
    }
    Ok(all)
}

fn junk(name: &str) -> bool {
    name.starts_with("._")
        || (name.starts_with("KPPMainAppV2_") && name.to_ascii_lowercase().contains("crash"))
}

#[derive(Serialize)]
pub struct Entry {
    #[serde(flatten)]
    item: Item,
    protected: bool,
    junk: bool,
    format: String,
}

fn entry(item: Item) -> Entry {
    Entry {
        protected: protected(&item.path),
        junk: junk(&item.name),
        format: if item.directory {
            "Carpeta".into()
        } else {
            ext(&item.name).to_ascii_uppercase()
        },
        item,
    }
}

#[tauri::command]
pub async fn list_library(
    app: Shared<'_>,
    mode: Mode,
    folder: String,
    cleanup: bool,
) -> std::result::Result<Vec<Entry>, String> {
    background(app, move |app| {
        let device = app.transport(mode)?;
        documents(&folder, true)?;
        let items: Vec<Item> = if cleanup {
            let mut found = walk(device.as_ref(), "documents", &mut || Ok(()))?;
            found.extend(device.list("")?.into_iter().filter(|item| !item.directory));
            found
                .into_iter()
                .filter(|item| !item.directory && junk(&item.name))
                .collect()
        } else {
            device
                .list(&folder)?
                .into_iter()
                .filter(|item| {
                    !item.name.starts_with(".km-")
                        && !(item.directory && item.name.ends_with(".sdr"))
                })
                .collect()
        };
        Ok(items.into_iter().map(entry).collect())
    })
    .await
}

#[tauri::command]
pub async fn library_folder(
    app: Shared<'_>,
    mode: Mode,
    folder: String,
    name: String,
) -> std::result::Result<(), String> {
    background(app, move |app| {
        let _guard = app.mutations.lock().unwrap();
        let path = format!("{}/{}", documents(&folder, true)?, component(&name)?);
        app.transport(mode)?.mkdir(writable(&path)?)
    })
    .await
}

#[tauri::command]
pub async fn move_item(
    app: Shared<'_>,
    mode: Mode,
    path: String,
    folder: String,
    new_name: String,
) -> std::result::Result<(), String> {
    background(app, move |app| {
        let _guard = app.mutations.lock().unwrap();
        let device = app.transport(mode)?;
        writable(documents(&path, false)?)?;
        let name = component(&new_name)?;
        let target_folder = writable(documents(&folder, true)?)?;
        let target = format!("{target_folder}/{name}");
        writable(&target)?;
        if target == path { return Ok(()); }
        let (parent, _) = path.rsplit_once('/').unwrap();
        let siblings = device.list(parent)?;
        let item = siblings.iter().find(|item| item.path == path).ok_or_else(|| fail("El elemento ya no existe."))?;
        if item.directory {
            if target.starts_with(&format!("{path}/")) { return Err(fail("No se puede mover una carpeta dentro de sí misma.")); }
            if walk(device.as_ref(), &path, &mut || Ok(()))?.iter().any(|item| protected(&item.path)) {
                return Err(fail("La carpeta contiene archivos protegidos de Amazon."));
            }
        }
        let old_ext = ext(&path);
        if !item.directory && ext(&target) != old_ext {
            return Err(fail("Conserva la extensión original al renombrar el libro."));
        }
        let mut sidecars = Vec::new();
        if !item.directory && BOOKS.contains(&old_ext.as_str()) {
            for transform in [false, true] {
                let sidecar = |name: &str| format!("{}.sdr", if transform { name } else { name.rsplit_once('.').map_or(name, |(stem, _)| stem) });
                let old = sidecar(&path);
                let new = sidecar(&target);
                if old != new && siblings.iter().any(|item| item.path == old) { sidecars.push((old, new)); }
            }
        }
        device.rename(&path, &target)?;
        for (index, (old, new)) in sidecars.iter().enumerate() {
            if let Err(error) = device.rename(old, new) {
                for (prior, moved) in sidecars[..index].iter().rev() { let _ = device.rename(moved, prior); }
                return match device.rename(&target, &path) {
                    Ok(()) => Err(error),
                    Err(_) => Err(fail("El libro se movió, pero no se pudo mover su carpeta de lectura. Revisa ambas carpetas.")),
                };
            }
        }
        Ok(())
    }).await
}

fn read_tree(device: &dyn DeviceTransport, path: &str, work: &Work) -> Result<Vec<Item>> {
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut root = device
        .list(parent)?
        .into_iter()
        .find(|item| item.name == name)
        .ok_or_else(|| fail("El elemento ya no existe."))?;
    root.path = path.into();
    let mut entries = if root.directory {
        walk(device, path, &mut || work.check())?
    } else {
        Vec::new()
    };
    entries.insert(0, root);
    for item in &entries {
        writable(&item.path)?;
    }
    Ok(entries)
}

#[tauri::command]
pub async fn remove_items(
    app: Shared<'_>,
    mode: Mode,
    paths: Vec<String>,
    backup: Option<PathBuf>,
    confirmed: bool,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        if !confirmed {
            return Err(fail("Confirma el borrado en la biblioteca."));
        }
        if paths.is_empty() || paths.len() > 20_000 {
            return Err(fail("Selecciona de uno a 20 000 elementos."));
        }
        for path in &paths {
            if path.contains('/') || !junk(path) {
                documents(path, false)?;
            }
            writable(clean(path)?)?;
        }
        let weak = Arc::downgrade(&app);
        let batch = Mutex::new(None);
        app.jobs
            .start(mode, "Borrado de biblioteca".into(), move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                let mut batch = batch
                    .try_lock()
                    .map_err(|_| fail("Este borrado ya está en curso."))?;
                run_remove(&app, mode, &paths, backup.as_deref(), &mut batch, work)
            })
    })
    .await
}

struct Removals {
    entries: Vec<Item>,
    next: usize,
}

fn run_remove(
    app: &crate::App,
    mode: Mode,
    paths: &[String],
    backup: Option<&Path>,
    batch: &mut Option<Removals>,
    work: &Work,
) -> Result<()> {
    let _guard = app.mutations.lock().unwrap();
    let device = app.transport(mode)?;
    if batch.is_none() {
        let mut entries = Vec::new();
        for path in paths {
            work.check()?;
            entries.extend(read_tree(device.as_ref(), path, work)?);
        }
        entries.sort_by(|a, b| {
            b.path
                .matches('/')
                .count()
                .cmp(&a.path.matches('/').count())
                .then_with(|| a.path.cmp(&b.path))
        });
        entries.dedup_by(|a, b| a.path == b.path);
        if let Some(destination) = backup {
            let base = tempfile::Builder::new()
                .prefix("Kindle-borrados-")
                .tempdir_in(destination)?;
            let pc = LocalBackup(base.path());
            let total = entries.len() as u64;
            for (index, item) in entries.iter().enumerate() {
                work.update(
                    format!("Guardando copia de {}", item.name),
                    index as u64,
                    total,
                )?;
                pc.copy(device.as_ref(), item, work)?;
            }
            let _backup_path = base.keep();
        }
        *batch = Some(Removals { entries, next: 0 });
    }
    let batch = batch.as_mut().unwrap();
    while let Some(item) = batch.entries.get(batch.next) {
        work.update(
            format!("Borrando {}", item.name),
            batch.next as u64,
            batch.entries.len() as u64,
        )?;
        if item.directory {
            device.remove_dir(&item.path)?;
        } else {
            device.remove_file(&item.path)?;
        }
        batch.next += 1;
    }
    Ok(())
}

struct LocalBackup<'a>(&'a Path);
impl LocalBackup<'_> {
    fn copy(&self, device: &dyn DeviceTransport, item: &Item, work: &Work) -> Result<()> {
        let mut output = self.0.to_path_buf();
        for part in item.path.split('/') {
            output.push(component(part)?);
        }
        if item.directory {
            return Ok(fs::create_dir_all(output)?);
        }
        fs::create_dir_all(output.parent().unwrap())?;
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(output)?;
        let size = device.read_into(&item.path, &mut file, &mut |_| work.check())?;
        if size != item.size {
            return Err(fail(
                "Cambió el tamaño del archivo durante la copia de seguridad.",
            ));
        }
        file.sync_all()?;
        Ok(())
    }
}

struct Uploads {
    files: Vec<(PathBuf, String, u64)>,
    next: usize,
}

fn upload_paths(paths: &[PathBuf], folder: &str) -> Result<Uploads> {
    let mut files = Vec::new();
    let mut pending = paths
        .iter()
        .map(|path| {
            Ok((
                path.clone(),
                format!(
                    "{folder}/{}",
                    component(path.file_name().and_then(|s| s.to_str()).unwrap_or(""))?
                ),
                false,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    pending.reverse();
    while let Some((source, destination, images_only)) = pending.pop() {
        if files.len() > 10_000 {
            return Err(fail("Selecciona menos de 10 000 archivos por lote."));
        }
        writable(&destination)?;
        let metadata = fs::symlink_metadata(&source)?;
        if link(&metadata) {
            return Err(fail(
                "Los enlaces y accesos directos no se pueden copiar al Kindle.",
            ));
        }
        if metadata.is_dir() {
            for child in fs::read_dir(source)? {
                let child = child?;
                let name = child.file_name().to_string_lossy().into_owned();
                if child.file_type()?.is_dir() || image(&name) {
                    pending.push((
                        child.path(),
                        format!("{destination}/{}", component(&name)?),
                        true,
                    ));
                }
            }
        } else if metadata.is_file()
            && (image(&destination)
                || (!images_only && BOOKS.contains(&ext(&destination).as_str())))
        {
            files.push((source, destination, metadata.len()));
        } else {
            return Err(fail(
                "Selecciona libros compatibles o carpetas de imágenes.",
            ));
        }
    }
    if files.is_empty() {
        return Err(fail("La selección no contiene archivos compatibles."));
    }
    Ok(Uploads { files, next: 0 })
}

fn run_upload(app: &crate::App, mode: Mode, uploads: &Mutex<Uploads>, work: &Work) -> Result<()> {
    let mut batch = uploads
        .try_lock()
        .map_err(|_| fail("Este lote ya se está copiando."))?;
    let total = batch.files.iter().map(|(_, _, size)| *size).sum();
    let mut transferred = batch.files[..batch.next]
        .iter()
        .map(|(_, _, size)| *size)
        .sum::<u64>();
    while batch.next < batch.files.len() {
        work.check()?;
        let (source, path, size) = &batch.files[batch.next];
        let name = file_name(path);
        let mut last_error = None;
        for _ in 0..2 {
            work.check()?;
            let device = app.transport(mode)?;
            let result: Result<()> = (|| {
                device.mkdir(path.rsplit_once('/').unwrap().0)?;
                let mut input = fs::File::open(source)?;
                let size_text = |n| format!("{name} · {} / {} KB", n / 1024, size / 1024);
                device.write_from(path, &mut input, *size, false, &mut |n| {
                    work.update(size_text(n), transferred + n, total)
                })?;
                Ok(())
            })();
            match result {
                Ok(()) => {
                    last_error = None;
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }
        if let Some(error) = last_error {
            return Err(fail(format!("{name}: {error}")));
        }
        transferred += size;
        batch.next += 1;
    }
    Ok(())
}

#[tauri::command]
pub async fn upload_files(
    app: Shared<'_>,
    mode: Mode,
    paths: Vec<PathBuf>,
    folder: String,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        let folder = writable(documents(&folder, true)?)?;
        let uploads = Mutex::new(upload_paths(&paths, folder)?);
        let weak = Arc::downgrade(&app);
        app.jobs.start(
            mode,
            format!("Subida a {}", file_name(folder)),
            move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                run_upload(&app, mode, &uploads, work)
            },
        )
    })
    .await
}

pub fn natural(a: &str, b: &str) -> Ordering {
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    static CHUNKS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let chunks = CHUNKS.get_or_init(|| regex::Regex::new(r"[0-9]+|[^0-9]+").unwrap());
    let mut left = chunks.find_iter(&a);
    let mut right = chunks.find_iter(&b);
    loop {
        match (left.next(), right.next()) {
            (Some(l), Some(r)) => {
                let l = l.as_str();
                let r = r.as_str();
                let order = if l.as_bytes()[0].is_ascii_digit() && r.as_bytes()[0].is_ascii_digit()
                {
                    let ln = l.trim_start_matches('0');
                    let rn = r.trim_start_matches('0');
                    ln.len().cmp(&rn.len()).then_with(|| ln.cmp(rn))
                } else {
                    l.cmp(r)
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            (None, None) => return a.cmp(&b),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
        }
    }
}

pub fn cover(device: &dyn DeviceTransport, path: &str) -> Result<Option<String>> {
    if protected(path) {
        return Ok(None);
    }
    let format = ext(path);
    if image(path) {
        return Ok(picture(&device.read(path, 12 * 1024 * 1024)?, 100, 140).ok());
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
                    .read(&item.path, 4 * 1024 * 1024)
                    .and_then(|data| picture(&data, 140, 180))
                {
                    return Ok(Some(cover));
                }
            }
        }
    }
    if !matches!(format.as_str(), "epub" | "cbz") {
        return Ok(None);
    }
    let bytes = device.read(path, 28 * 1024 * 1024)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes))?;
    let mut names = zip
        .file_names()
        .filter(|name| {
            image(name) && !name.contains("__MACOSX") && !file_name(name).starts_with("._")
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if format == "epub" {
        names.retain(|name| file_name(name).to_ascii_lowercase().contains("cover"));
    }
    names.sort_by(|a, b| natural(a, b));
    if let Some(name) = names.first() {
        let mut data = Vec::new();
        zip.by_name(name)?
            .take(6 * 1024 * 1024 + 1)
            .read_to_end(&mut data)?;
        if data.len() <= 6 * 1024 * 1024 {
            return Ok(picture(&data, 140, 180).ok());
        }
    }
    Ok(None)
}

#[tauri::command]
pub async fn book_cover(
    app: Shared<'_>,
    mode: Mode,
    path: String,
) -> std::result::Result<Option<String>, String> {
    background(app, move |app| {
        documents(&path, false)?;
        let device = app.transport(mode)?;
        Ok(cover(device.as_ref(), &path).unwrap_or_default())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletion_keeps_originals_until_the_backup_is_complete() {
        let sandbox = tempfile::tempdir().unwrap();
        let app = crate::App::new(sandbox.path().join("app")).unwrap();
        let folder = "documents/Notas";
        let file = "documents/Notas/Ideas.txt";
        let paths = [folder.into(), file.into()];
        let original = app.sim.read(file, 1000).unwrap();
        let work = Work::test_work();
        let mut batch = None;
        let missing = sandbox.path().join("missing");

        assert!(run_remove(
            &app,
            Mode::Simulator,
            &paths,
            Some(&missing),
            &mut batch,
            &work
        )
        .is_err());
        assert_eq!(app.sim.read(file, 1000).unwrap(), original);

        run_remove(
            &app,
            Mode::Simulator,
            &paths,
            Some(sandbox.path()),
            &mut batch,
            &work,
        )
        .unwrap();
        assert!(app.sim.size(folder).is_err());
        let saved = fs::read_dir(sandbox.path())
            .unwrap()
            .filter_map(std::result::Result::ok)
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("Kindle-borrados-")
            })
            .unwrap()
            .path()
            .join(file);
        assert_eq!(fs::read(saved).unwrap(), original);
    }
}
