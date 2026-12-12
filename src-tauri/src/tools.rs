use crate::{
    background,
    device::{clean, quote, remote, DeviceTransport, Item, Mode, Ssh},
    fail,
    jobs::Work,
    library::{component, ext, protected, walk},
    lua,
    settings::{offline_transaction, stamp},
    write_local, App, Result, Shared,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const MARKER: &str = "NO_KOREADER_AUTOSTART";
const BEGIN: &str = "# BEGIN amazon-block";
const END: &str = "# END amazon-block";
const SAVED_BLOCK: &str = ".kindle-manager/amazon-hosts.block";

fn split_hosts(input: &str) -> Result<(String, Option<String>)> {
    let mut outside = String::new();
    let mut block = String::new();
    let mut state = 0;
    for line in input.lines() {
        match (state, line.trim()) {
            (0, BEGIN) => {
                state = 1;
                block.push_str(BEGIN);
                block.push('\n');
            }
            (1, END) => {
                state = 2;
                block.push_str(END);
                block.push('\n');
            }
            (_, BEGIN | END) => return Err(fail(
                "El bloque de Amazon de /etc/hosts tiene marcadores repetidos o fuera de orden.",
            )),
            (1, _) => {
                block.push_str(line);
                block.push('\n');
            }
            _ => {
                outside.push_str(line);
                outside.push('\n');
            }
        }
    }
    if state == 1 {
        return Err(fail("El bloque de Amazon no tiene un marcador de cierre."));
    }
    Ok((outside, (state == 2).then_some(block)))
}

fn count_hosts(block: &str) -> usize {
    block
        .lines()
        .flat_map(|line| {
            line.split('#')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .skip(1)
        })
        .collect::<BTreeSet<_>>()
        .len()
}

// All writes on the Kindle's root filesystem go through this transaction.
fn root_hosts(ssh: &Ssh, original: &[u8], replacement: &[u8]) -> Result<()> {
    let dir = format!(".kindle-manager/hosts-{}", stamp());
    ssh.mkdir(&dir)?;
    ssh.write(&format!("{dir}/observed"), original, false)?;
    ssh.write(&format!("{dir}/new"), replacement, false)?;
    let path = format!("/mnt/us/{dir}");
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let tmp = quote(&format!("/etc/.km-hosts-{suffix}"));
    let script = format!(
        r#"#!/bin/sh
set -e
stage={path}
tmp={tmp}
changed=0
finish() {{
  rc=$?
  trap - EXIT
  if [ "$rc" -ne 0 ] && [ "$changed" = 1 ]; then
    cp -p "$stage/backup" "$tmp" && mv "$tmp" /etc/hosts || rc=91
  fi
  if [ -e "$tmp" ]; then rm -f "$tmp" || rc=92; fi
  sync || rc=93
  ro=0
  for try in 1 2 3; do
    if mntroot ro; then ro=1; break; fi
    sync; sleep 1
  done
  [ "$ro" = 1 ] || rc=94
  awk '$2=="/" {{opts=$4}} END{{if (("," opts ",") !~ /,ro,/) exit 1}}' /proc/mounts || rc=95
  exit "$rc"
}}
cmp -s "$stage/observed" /etc/hosts
cp -p /etc/hosts "$stage/backup"
cmp -s "$stage/backup" /etc/hosts
trap finish EXIT
trap 'exit 130' HUP INT TERM
mntroot rw
cmp -s "$stage/backup" /etc/hosts
cp -p /etc/hosts "$tmp"
cat "$stage/new" > "$tmp"
cmp -s "$stage/new" "$tmp"
changed=1
mv "$tmp" /etc/hosts
cmp -s /etc/hosts "$stage/new"
"#,
        path = quote(&path)
    );
    let runner = format!("{dir}/apply.sh");
    ssh.write(&runner, script.replace('\r', "").as_bytes(), false)?;
    if ssh.exec(&format!("sh -n {0} && sh {0}", remote(&runner)?), 1024, 25).is_err() {
        let still_rw = ssh
            .exec(r#"awk '$2=="/" {print $4}' /proc/mounts"#, 256, 5)
            .map(|out| !String::from_utf8_lossy(&out).split(',').any(|o| o.trim() == "ro"))
            .unwrap_or(true);
        return Err(fail(if still_rw {
            "No se pudo completar el cambio en /etc/hosts y el sistema del Kindle sigue en modo escritura. Reinicia el Kindle (Ajustes → Reiniciar) para que vuelva a solo lectura. La copia previa está en .kindle-manager del Kindle."
        } else {
            "No se pudo verificar el cambio en /etc/hosts. El sistema del Kindle está de nuevo en solo lectura y la copia previa está en .kindle-manager del Kindle."
        }));
    }
    let reread = ssh.exec("cat /etc/hosts", 512 * 1024, 5)?;
    if reread != replacement {
        return Err(fail(
            "El contenido de /etc/hosts no coincide con lo solicitado.",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn set_amazon(
    app: Shared<'_>,
    mode: Mode,
    enabled: bool,
    confirmed: bool,
) -> std::result::Result<usize, String> {
    background(app, move |app| {
        if !confirmed { return Err(fail("Confirma el cambio de bloqueo de Amazon.")); }
        let _guard = app.mutations.lock().unwrap();
        if mode == Mode::Simulator {
            let count = if enabled { 12 } else { 0 };
            app.sim.write(".km-sim-amazon", count.to_string().as_bytes(), true)?;
            return Ok(count);
        }
        let ssh = app.wifi()?;
        let current = ssh.exec("cat /etc/hosts", 512 * 1024, 5)?;
        let (mut outside, block) = split_hosts(std::str::from_utf8(&current)?)?;
        if enabled {
            if let Some(block) = block { return Ok(count_hosts(&block)); }
            let saved = ssh.read(SAVED_BLOCK, 512 * 1024).map_err(|_| fail("El Kindle no conserva un bloque de Amazon previo. Kindle Manager puede volver a activar el bloque después de haberlo desactivado desde esta app."))?;
            let (other, block) = split_hosts(std::str::from_utf8(&saved)?)?;
            let block = block.filter(|s| other.trim().is_empty() && count_hosts(s) > 0 && safe_block(s)).ok_or_else(|| fail("La copia del bloqueo de Amazon no es válida."))?;
            outside.push_str(&block);
            root_hosts(&ssh, &current, outside.as_bytes())?;
            Ok(count_hosts(&block))
        } else {
            let Some(block) = block else { return Ok(0); };
            ssh.mkdir(".kindle-manager")?;
            ssh.write(SAVED_BLOCK, block.as_bytes(), true)?;
            root_hosts(&ssh, &current, outside.as_bytes())?;
            Ok(0)
        }
    }).await
}

#[tauri::command]
pub async fn set_autostart(
    app: Shared<'_>,
    mode: Mode,
    enabled: bool,
    confirmed: bool,
) -> std::result::Result<(), String> {
    background(app, move |app| {
        if !confirmed {
            return Err(fail("Confirma el cambio de autoarranque."));
        }
        let _guard = app.mutations.lock().unwrap();
        if mode == Mode::Device && enabled {
            app.wifi()?
                .exec("test -f /etc/upstart/koreader_autostart.conf", 100, 4)
                .map_err(|_| {
                    fail("No se encontró el autoarranque de KOReader instalado en el Kindle.")
                })?;
        }
        let device = app.transport(mode)?;
        let exists = device.list("")?.iter().any(|entry| entry.name == MARKER);
        if enabled && exists {
            device.remove_file(MARKER)?;
        }
        if !enabled && !exists {
            device.write(MARKER, b"", false)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn restart_device(
    app: Shared<'_>,
    mode: Mode,
    whole: bool,
    confirmed: bool,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        if !confirmed {
            return Err(fail("Confirma el reinicio."));
        }
        let weak = Arc::downgrade(&app);
        app.jobs.start(
            mode,
            if whole {
                "Reiniciar Kindle".into()
            } else {
                "Reiniciar KOReader".into()
            },
            move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                let _guard = app.mutations.lock().unwrap();
                work.check()?;
                if mode == Mode::Simulator {
                    return Ok(());
                }
                let ssh = app.wifi()?;
                if whole {
                    ssh.exec(
                        "sync && { nohup sh -c 'sleep 2; reboot' </dev/null >/dev/null 2>&1 & }",
                        1024,
                        10,
                    )?;
                } else {
                    offline_transaction(&app, &ssh, "sync\n", &[], work)?;
                }
                Ok(())
            },
        )
    })
    .await
}

fn backup_path(path: &str) -> bool {
    if clean(path).is_err()
        || protected(path)
        || path
            .split('/')
            .any(|part| part.starts_with(".km-") || part.starts_with("._"))
    {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    lower == "koreader/settings.reader.lua"
        || (lower.starts_with("koreader/settings/")
            && !lower.starts_with("koreader/settings/ssh/")
            && lower != "koreader/settings/ssh")
        || lower.starts_with("koreader/patches/")
        || (lower.starts_with("documents/") && lower.split('/').any(|part| part.ends_with(".sdr")))
}

fn backup_files(device: &dyn DeviceTransport, work: &Work) -> Result<Vec<Item>> {
    let mut files = device
        .list("koreader")?
        .into_iter()
        .filter(|item| item.path == "koreader/settings.reader.lua")
        .collect::<Vec<_>>();
    for folder in ["koreader/settings", "koreader/patches", "documents"] {
        if !device
            .list(folder.rsplit_once('/').map_or("", |(parent, _)| parent))?
            .iter()
            .any(|item| item.path == folder && item.directory)
        {
            continue;
        }
        files.extend(
            walk(device, folder, &mut || work.check())?
                .into_iter()
                .filter(|item| !item.directory && backup_path(&item.path)),
        );
    }
    files.retain(|item| !item.directory && backup_path(&item.path));
    Ok(files)
}

fn archive(app: &App, mode: Mode, destination: &Path, work: &Work) -> Result<()> {
    let device = app.transport(mode)?;
    let files = backup_files(device.as_ref(), work)?;
    if files.is_empty() {
        return Err(fail("No se encontraron archivos de KOReader para copiar."));
    }
    let total = files.iter().map(|item| item.size).sum();
    let parent = destination
        .parent()
        .ok_or_else(|| fail("Elige una carpeta del PC."))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let mut zip = ZipWriter::new(temp.as_file_mut());
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(true);
    let mut transferred = 0;
    for item in files {
        work.check()?;
        zip.start_file(&item.path, opts)?;
        let actual = device.read_into(&item.path, &mut zip, &mut |count| {
            work.update(item.name.clone(), transferred + count, total)
        })?;
        if actual != item.size {
            return Err(fail("KOReader modificó un archivo durante la copia. Reintenta con KOReader cerrado y el Kindle conectado por USB."));
        }
        transferred += actual;
    }
    zip.finish()?;
    temp.as_file().sync_all()?;
    work.check()?;
    temp.persist(destination).map_err(|e| e.error)?;
    Ok(())
}

struct Restore {
    path: String,
    data: PathBuf,
    old: Option<PathBuf>,
    size: u64,
}

fn validate_lua(path: &str, data: &Path, size: u64) -> Result<()> {
    if path == "koreader/settings.reader.lua" || path == "koreader/settings/gestures.lua" {
        if size > 8 * 1024 * 1024 {
            return Err(fail(
                "Uno de los ajustes de la copia supera el límite de tamaño.",
            ));
        }
        lua::eval(&fs::read(data)?)?;
    } else if path.ends_with(".lua") || path.ends_with(".lua.disabled") {
        if size > 32 * 1024 * 1024 {
            return Err(fail("La copia contiene un archivo Lua demasiado grande."));
        }
        let lua = lua::state()?;
        lua.load(fs::read(data)?)
            .set_mode(mlua::ChunkMode::Text)
            .into_function()
            .map_err(|_| fail(format!("El archivo {path} no contiene Lua válido.")))?;
    }
    Ok(())
}

fn restore(app: &App, mode: Mode, source: &Path, work: &Work) -> Result<()> {
    let device = if mode == Mode::Simulator {
        app.transport(mode)?
    } else {
        let usb = crate::device::find_usb().ok_or_else(|| {
            fail("Sal de KOReader y conecta el Kindle por USB para restaurar la copia.")
        })?;
        Arc::new(crate::device::Local { root: usb.root })
    };
    let _guard = app.mutations.lock().unwrap();
    let mut zip = ZipArchive::new(File::open(source)?)?;
    let staged = tempfile::tempdir_in(&app.data)?;
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut total = 0_u64;
    let length = zip.len();
    if length > 20_000 {
        return Err(fail("El ZIP contiene demasiados archivos."));
    }
    for index in 0..length {
        work.check()?;
        let mut item = zip.by_index(index)?;
        if item.is_dir() {
            continue;
        }
        let path = item.name().to_owned();
        if item.is_symlink()
            || item.enclosed_name().is_none()
            || !backup_path(&path)
            || !seen.insert(path.to_ascii_lowercase())
        {
            return Err(fail(
                "El ZIP contiene archivos duplicados o ajenos a la copia de KOReader.",
            ));
        }
        for segment in path.split('/') {
            component(segment)?;
        }
        let size = item.size();
        total = total.saturating_add(size);
        if size > 2 * 1024 * 1024 * 1024 || total > 5 * 1024 * 1024 * 1024 {
            return Err(fail(
                "Los archivos del ZIP superan el límite de restauración.",
            ));
        }
        work.update(format!("Validando {path}"), index as u64, length as u64)?;
        let data = staged.path().join(format!("new-{index}"));
        let mut file = File::create(&data)?;
        let actual = std::io::copy(&mut item.by_ref().take(size + 1), &mut file)?;
        if actual != size {
            return Err(fail("Uno de los archivos del ZIP está incompleto."));
        }
        drop(file);
        validate_lua(&path, &data, size)?;
        let old = if device.size(&path).is_ok() {
            let old = staged.path().join(format!("old-{index}"));
            let mut original = File::create(&old)?;
            device.read_into(&path, &mut original, &mut |_| work.check())?;
            Some(old)
        } else {
            None
        };
        entries.push(Restore {
            path,
            data,
            old,
            size,
        });
    }
    if entries.is_empty() {
        return Err(fail("La copia no contiene archivos de KOReader."));
    }
    for (index, current) in entries.iter().enumerate() {
        let result = (|| {
            work.update(
                format!("Restaurando {}", current.path),
                index as u64,
                entries.len() as u64,
            )?;
            device.mkdir(current.path.rsplit_once('/').unwrap().0)?;
            device.write_from(
                &current.path,
                &mut File::open(&current.data)?,
                current.size,
                current.old.is_some(),
                &mut |_| work.check(),
            )
        })();
        if let Err(error) = result {
            let mut rollback_failed = false;
            for entry in entries[..index].iter().rev() {
                let result = if let Some(old) = &entry.old {
                    File::open(old).map_err(Into::into).and_then(|mut file| {
                        let size = file.metadata()?.len();
                        device.write_from(&entry.path, &mut file, size, true, &mut |_| Ok(()))
                    })
                } else {
                    device.remove_file(&entry.path)
                };
                rollback_failed |= result.is_err();
            }
            if rollback_failed {
                let recovery = staged.keep();
                let map = entries
                    .iter()
                    .filter_map(|entry| {
                        Some(format!(
                            "{}\t{}",
                            entry.old.as_ref()?.file_name()?.to_str()?,
                            entry.path
                        ))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let _ = fs::write(recovery.join("recuperacion.txt"), map);
                return Err(fail(format!(
                    "Se interrumpió la restauración. Se conservaron los originales del PC en {}.",
                    recovery.display()
                )));
            }
            return Err(error);
        }
    }
    keep_originals(app, staged, &entries);
    Ok(())
}

/// Tras restaurar bien, guarda en el PC los archivos que se sobrescribieron
/// (copias-previas/<fecha>/, con un mapa nombre → ruta) por si el ZIP era el equivocado.
/// Conserva las 5 más recientes.
fn keep_originals(app: &App, staged: tempfile::TempDir, entries: &[Restore]) {
    if entries.iter().all(|entry| entry.old.is_none()) {
        return;
    }
    let root = app.data.join("copias-previas");
    let target = root.join(crate::settings::stamp());
    let map = entries
        .iter()
        .filter_map(|entry| Some(format!("{}\t{}", entry.old.as_ref()?.file_name()?.to_str()?, entry.path)))
        .collect::<Vec<_>>()
        .join("\n");
    let kept = staged.keep();
    for entry in fs::read_dir(&kept).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with("new-") {
            let _ = fs::remove_file(entry.path());
        }
    }
    if fs::create_dir_all(&root).is_err() || fs::rename(&kept, &target).is_err() {
        let _ = fs::remove_dir_all(&kept);
        return;
    }
    let _ = fs::write(target.join("recuperacion.txt"), map);
    let mut old: Vec<_> = fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).collect();
    old.sort();
    while old.len() > 5 {
        let _ = fs::remove_dir_all(old.remove(0));
    }
}

#[tauri::command]
pub async fn archive_koreader(
    app: Shared<'_>,
    mode: Mode,
    file: PathBuf,
    restoring: bool,
    confirmed: bool,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        if file.to_str().is_none_or(|name| ext(name) != "zip") {
            return Err(fail("Selecciona un archivo ZIP."));
        }
        if restoring && !confirmed {
            return Err(fail("Confirma la restauración de la copia."));
        }
        let weak = Arc::downgrade(&app);
        app.jobs.start(
            mode,
            if restoring {
                "Restaurar copia ZIP".into()
            } else {
                "Copia de seguridad de KOReader".into()
            },
            move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                if restoring {
                    restore(&app, mode, &file, work)
                } else {
                    archive(&app, mode, &file, work)
                }
            },
        )
    })
    .await
}

fn collect_annotations(value: &serde_json::Value, out: &mut Vec<String>, depth: usize) {
    if depth > 16 {
        return;
    }
    match value {
        serde_json::Value::Object(item) => {
            let text = item
                .get("text")
                .or_else(|| item.get("highlight"))
                .and_then(|value| value.as_str())
                .filter(|s| !s.trim().is_empty());
            let note = item
                .get("note")
                .and_then(|value| value.as_str())
                .filter(|s| !s.trim().is_empty());
            if text.is_some() || note.is_some() {
                let page = item
                    .get("pageno")
                    .or_else(|| item.get("page"))
                    .and_then(|v| {
                        v.as_u64()
                            .map(|n| n.to_string())
                            .or_else(|| v.as_str().map(str::to_owned))
                    })
                    .filter(|page| page.chars().count() < 25);
                let mut lines = Vec::new();
                if let Some(page) = page {
                    lines.push(format!("Página {}", page.replace('\n', " ")));
                }
                if let Some(text) = text {
                    lines.push(
                        text.lines()
                            .map(|line| format!("> {line}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
                if let Some(note) = note {
                    lines.push(format!("Nota de lectura\n\n{note}"));
                }
                out.push(lines.join("\n\n"));
            } else {
                for value in item.values() {
                    collect_annotations(value, out, depth + 1);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_annotations(item, out, depth + 1);
            }
        }
        _ => {}
    }
}

fn markdown_name(title: &str) -> String {
    let name = title
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .take(100)
        .collect::<String>();
    let name = name.trim().trim_end_matches(['.', ' ']);
    if component(name).is_err() {
        "Libro".into()
    } else {
        name.into()
    }
}

fn notes(app: &App, mode: Mode, destination: &Path, work: &Work) -> Result<()> {
    let device = app.transport(mode)?;
    let files = walk(device.as_ref(), "documents", &mut || work.check())?;
    let mut books: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let candidates = files
        .into_iter()
        .filter(|item| {
            !item.directory
                && item.name.starts_with("metadata.")
                && item.name.ends_with(".lua")
                && item.path.contains(".sdr/")
                && !protected(&item.path)
        })
        .collect::<Vec<_>>();
    for (index, file) in candidates.iter().enumerate() {
        work.update(
            format!("Leyendo {}", file.name),
            index as u64,
            candidates.len() as u64 + 1,
        )?;
        let metadata = lua::eval(&device.read(&file.path, 10 * 1024 * 1024)?)?;
        let mut snippets = Vec::new();
        for key in ["annotations", "highlight", "bookmarks"] {
            if let Some(data) = metadata.get(key) {
                collect_annotations(data, &mut snippets, 0);
            }
        }
        if snippets.is_empty() {
            continue;
        }
        let title = metadata
            .get("doc_props")
            .or_else(|| metadata.get("docprops"))
            .and_then(|props| props.get("title"))
            .and_then(|title| title.as_str())
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| {
                file.path
                    .rsplit_once(".sdr/")
                    .map_or("Libro", |(path, _)| crate::device::file_name(path))
            });
        books.entry(title.into()).or_default().extend(snippets);
    }
    if let Ok(data) = device.read("documents/My Clippings.txt", 24 * 1024 * 1024) {
        let text = String::from_utf8_lossy(&data);
        for chunk in text.trim_start_matches('\u{feff}').split("==========") {
            let mut lines = chunk.trim().lines();
            let Some(title) = lines.next().filter(|title| !title.trim().is_empty()) else {
                continue;
            };
            let entry = lines.collect::<Vec<_>>().join("\n");
            if !entry.trim().is_empty() {
                let simple_title = title
                    .rsplit_once(" (")
                    .filter(|(_, suffix)| suffix.ends_with(')'))
                    .map_or(title, |(title, _)| title);
                let key = if books.contains_key(simple_title) {
                    simple_title
                } else {
                    title
                };
                books.entry(key.trim().into()).or_default().push(format!(
                    "Amazon\n\n{}",
                    entry
                        .lines()
                        .map(|line| format!("> {line}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                ));
            }
        }
    }
    if books.is_empty() {
        return Err(fail("No se encontraron subrayados ni notas para exportar."));
    }
    let temp = tempfile::Builder::new()
        .prefix("Subrayados-Kindle-")
        .tempdir_in(destination)?;
    for (title, snippets) in books {
        work.check()?;
        let name = markdown_name(&title);
        let mut path = temp.path().join(format!("{name}.md"));
        let mut sequence = 2;
        while path.exists() {
            path = temp.path().join(format!("{name} ({sequence}).md"));
            sequence += 1;
        }
        let title = title.replace(['\r', '\n'], " ");
        let mut unique = BTreeSet::new();
        let content = snippets
            .into_iter()
            .filter(|snippet| unique.insert(snippet.clone()))
            .collect::<Vec<_>>()
            .join("\n\n---\n\n");
        write_local(&path, format!("# {title}\n\n{content}\n").as_bytes(), false)?;
    }
    let _export_folder = temp.keep();
    Ok(())
}

#[tauri::command]
pub async fn export_notes(
    app: Shared<'_>,
    mode: Mode,
    destination: PathBuf,
) -> std::result::Result<String, String> {
    background(app, move |app| {
        let weak = Arc::downgrade(&app);
        app.jobs
            .start(mode, "Exportar subrayados y notas".into(), move |work| {
                let app = weak
                    .upgrade()
                    .ok_or_else(|| fail("La aplicación se cerró."))?;
                notes(&app, mode, &destination, work)
            })
    })
    .await
}

#[derive(Serialize)]
pub struct Day {
    date: String,
    pages: u64,
    seconds: u64,
}
#[derive(Serialize)]
pub struct Book {
    title: String,
    seconds: u64,
}
#[derive(Serialize)]
pub struct Stats {
    days: Vec<Day>,
    books: Vec<Book>,
    streak: u32,
    longest: u32,
}

fn statistics(app: &App, mode: Mode) -> Result<Stats> {
    let folder = tempfile::tempdir_in(&app.data)?;
    let db_path = folder.path().join("statistics.sqlite3");
    let today = chrono::Local::now().date_naive();
    if mode == Mode::Simulator
        && app
            .sim
            .size("koreader/settings/statistics.sqlite3")
            .is_err()
    {
        let db = rusqlite::Connection::open(&db_path)?;
        db.execute_batch("CREATE TABLE book (id INTEGER PRIMARY KEY, title TEXT); CREATE TABLE page_stat_data (id_book INTEGER, page INTEGER, start_time INTEGER, duration INTEGER); INSERT INTO book VALUES (1,'Cuaderno de viaje'), (2,'Manual de botánica');")?;
        for (day, length) in [24, 16, 0, 29, 11, 34, 20].iter().enumerate() {
            let date = (today - chrono::Days::new(6 - day as u64))
                .and_hms_opt(12, 0, 0)
                .unwrap();
            let timestamp = date
                .and_local_timezone(chrono::Local)
                .single()
                .unwrap()
                .timestamp();
            for page in 0..*length {
                db.execute(
                    "INSERT INTO page_stat_data VALUES (?1, ?2, ?3, ?4)",
                    (
                        1 + day % 2,
                        page,
                        timestamp + page * 60,
                        42 + (page % 7) * 9,
                    ),
                )?;
            }
        }
    } else {
        let device = app.transport(mode)?;
        for suffix in ["", "-wal"] {
            let source = format!("koreader/settings/statistics.sqlite3{suffix}");
            let length = match device.size(&source) {
                Ok(length) => length,
                Err(_) if !suffix.is_empty() => continue,
                Err(_) => return Err(fail("KOReader todavía no tiene estadísticas de lectura. Activa su complemento de estadísticas y vuelve a intentarlo.")),
            };
            if length > 128 * 1024 * 1024 {
                return Err(fail("La base de datos de estadísticas supera 128 MB."));
            }
            let mut destination =
                File::create(folder.path().join(format!("statistics.sqlite3{suffix}")))?;
            if device.read_into(&source, &mut destination, &mut |_| Ok(()))? != length {
                return Err(fail(
                    "Las estadísticas cambiaron durante la lectura. Vuelve a intentarlo.",
                ));
            }
        }
    }
    let db =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute_batch("PRAGMA trusted_schema = OFF;")?;
    let mut series = db.prepare("SELECT date(start_time,'unixepoch','localtime'),count(*),sum(max(duration,0)) FROM page_stat_data WHERE duration > 0 AND date(start_time,'unixepoch','localtime') IS NOT NULL GROUP BY 1 ORDER BY 1")?;
    let days = series
        .query_map([], |row| {
            Ok(Day {
                date: row.get(0)?,
                pages: row.get(1)?,
                seconds: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut titles = db.prepare("SELECT coalesce(b.title,'Libro sin título'),sum(p.duration) FROM page_stat_data p JOIN book b ON b.id = p.id_book WHERE p.duration > 0 GROUP BY b.id ORDER BY 2 DESC LIMIT 100")?;
    let books = titles
        .query_map([], |row| {
            Ok(Book {
                title: row.get(0)?,
                seconds: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let (mut chain, mut longest, mut streak, mut previous) = (0, 0, 0, None);
    for day in &days {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(&day.date, "%Y-%m-%d") {
            chain = if date.pred_opt() == previous {
                chain + 1
            } else {
                1
            };
            previous = Some(date);
            longest = longest.max(chain);
            if date == today || Some(date) == today.pred_opt() {
                streak = chain;
            }
        }
    }
    Ok(Stats {
        days,
        books,
        streak,
        longest,
    })
}

#[tauri::command]
pub async fn reading_stats(app: Shared<'_>, mode: Mode) -> std::result::Result<Stats, String> {
    background(app, move |app| statistics(&app, mode)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulator_zip_notes_and_statistics() {
        let sandbox = tempfile::tempdir().unwrap();
        let app = App::new(sandbox.path().join("app")).unwrap();
        let work = Work::test_work();
        let archive_path = sandbox.path().join("copia.zip");
        let secret = "koreader/settings/SSH/secret";
        app.sim.mkdir("koreader/settings/SSH").unwrap();
        app.sim.write(secret, b"example", false).unwrap();
        archive(&app, Mode::Simulator, &archive_path, &work).unwrap();
        let mut zip = ZipArchive::new(File::open(&archive_path).unwrap()).unwrap();
        assert!(zip.by_name(secret).is_err());
        assert!(zip
            .by_name("documents/Cuaderno de viaje.sdr/metadata.txt.lua")
            .is_ok());

        let target = "koreader/settings.reader.lua";
        let original = app.sim.read(target, 1000).unwrap();
        app.sim
            .write(target, b"return { night_mode = true }", true)
            .unwrap();
        restore(&app, Mode::Simulator, &archive_path, &work).unwrap();
        assert_eq!(app.sim.read(target, 1000).unwrap(), original);

        notes(&app, Mode::Simulator, sandbox.path(), &work).unwrap();
        let export = fs::read_dir(sandbox.path())
            .unwrap()
            .filter_map(std::result::Result::ok)
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("Subrayados-Kindle-")
            })
            .unwrap();
        let markdown = fs::read_to_string(export.path().join("Cuaderno de viaje.md")).unwrap();
        assert!(markdown.contains("Primera visita al valle"));

        let stats = statistics(&app, Mode::Simulator).unwrap();
        assert_eq!(stats.books.len(), 2);
        assert_eq!(stats.streak, 4);
        assert_eq!(stats.longest, 4);
    }

    #[test]
    fn hosts_block_roundtrip_and_rejects_malformed_input() {
        let input = "127.0.0.1 localhost\n# BEGIN amazon-block\n0.0.0.0 endpoint.example update.example # note\n# END amazon-block\n::1 localhost\n";
        let (outside, block) = split_hosts(input).unwrap();
        assert_eq!(outside, "127.0.0.1 localhost\n::1 localhost\n");
        assert_eq!(count_hosts(&block.unwrap()), 2);
        assert!(split_hosts("# BEGIN amazon-block\n0.0.0.0 example").is_err());
    }
}

/// El bloque guardado vive en /mnt/us (escribible por USB): antes de copiarlo a /etc/hosts
/// como root, solo se aceptan comentarios y líneas "0.0.0.0|127.0.0.1 host [host…]".
fn safe_block(block: &str) -> bool {
    block.lines().map(str::trim).all(|line| {
        if line.is_empty() || line.starts_with('#') {
            return true;
        }
        let mut parts = line.split_whitespace();
        matches!(parts.next(), Some("0.0.0.0" | "127.0.0.1"))
            && parts.clone().next().is_some()
            && parts.all(|host| {
                host.len() <= 253
                    && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            })
    })
}

#[cfg(test)]
mod safe_block_tests {
    use super::safe_block;
    #[test]
    fn accepts_hosts_and_comments() {
        assert!(safe_block("# BEGIN amazon-block\n0.0.0.0 a.amazon.com b.amazon.com\n# END amazon-block\n"));
    }
    #[test]
    fn rejects_other_lines() {
        assert!(!safe_block("0.0.0.0 a.amazon.com\n192.168.1.5 github.com\n"));
        assert!(!safe_block("0.0.0.0 a.amazon.com; rm -rf /\n"));
        assert!(!safe_block("0.0.0.0\n"));
    }
}
