use crate::device::Mode;
use crate::jobs::{JobLabel, Progress, Work};
use crate::messages::{Code, Failure};
use crate::{background, device::DeviceTransport, fail, App, Result, Shared};
use serde::Serialize;
use std::sync::Arc;

const PLUGINS: &str = "koreader/plugins";
const FINAL: &str = "kapps.koplugin";
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{Cursor, Read};

#[derive(Clone, serde::Deserialize, Serialize)]
pub struct Package {
    id: String,
    name_en: String,
    description: String,
    description_en: String,
    version: String,
    #[serde(skip)]
    files: Vec<(String, Vec<u8>)>,
    preview: Option<String>,
    installed: Option<String>,
}

static ONLINE: std::sync::Mutex<Vec<Package>> = std::sync::Mutex::new(Vec::new());
fn invalid() -> Box<dyn std::error::Error + Send + Sync> {
    fail(Code::ZipEntriesInvalid)
}
fn version_parts(v: &str) -> Vec<u32> {
    v.split('.').filter_map(|s| s.parse().ok()).collect()
}

fn unpack(data: &[u8], prefix: &str) -> Result<Vec<Package>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    let read =
        |zip: &mut zip::ZipArchive<Cursor<&[u8]>>, path: String, limit: u64| -> Result<Vec<u8>> {
            let mut bytes = Vec::new();
            let file = zip.by_name(&format!("{prefix}{path}"))?;
            if file.size() > limit {
                return Err(invalid());
            }
            file.take(limit + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > limit {
                return Err(invalid());
            }
            Ok(bytes)
        };
    let index: serde_json::Value =
        serde_json::from_slice(&read(&mut zip, "apps.json".into(), 1048576)?)?;
    let mut all = Vec::new();
    let mut budget = 32 * 1024 * 1024usize;
    let id = regex::Regex::new(r"^kapp[a-z0-9_]{1,48}$")?;
    let valid_path = regex::Regex::new(r"^([a-zA-Z0-9_-]+/)*[a-zA-Z0-9_-]+\.(lua|png|svg)$")?;
    for (i, meta) in std::iter::once(&index["launcher"])
        .chain(index["apps"].as_array().ok_or_else(invalid)?)
        .enumerate()
    {
        let mut pkg: Package = serde_json::from_value(meta.clone())?;
        if !id.is_match(&pkg.id)
            || (i == 0) != (pkg.id == "kapps")
            || i > 200
            || pkg.version.split('.').any(|s| s.parse::<u32>().is_err())
        {
            return Err(invalid());
        }
        pkg.installed = None;
        pkg.preview = None;
        for entry in meta["files"].as_array().ok_or_else(invalid)? {
            let path = entry["path"].as_str().ok_or_else(invalid)?;
            if !valid_path.is_match(path) {
                return Err(invalid());
            }
            let bytes = read(
                &mut zip,
                format!("{}.koplugin/{path}", pkg.id),
                4 * 1024 * 1024,
            )?;
            if bytes.len() as u64 != entry["size"].as_u64().ok_or_else(invalid)? {
                return Err(invalid());
            }
            budget = budget.checked_sub(bytes.len()).ok_or_else(invalid)?;
            pkg.files.push((path.to_owned(), bytes));
        }
        if !pkg
            .files
            .iter()
            .any(|(path, b)| path == "_meta.lua" && version(b).as_ref() == Some(&pkg.version))
            || !pkg.files.iter().any(|(path, _)| path == "main.lua")
        {
            return Err(invalid());
        }
        if let Ok(bytes) = read(
            &mut zip,
            format!("kapps.koplugin/previews/{}.png", pkg.id),
            512 * 1024,
        ) {
            budget = budget.checked_sub(bytes.len()).ok_or_else(invalid)?;
            pkg.preview = Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
        }
        all.push(pkg);
    }
    Ok(all)
}

fn packages() -> Result<Vec<Package>> {
    let mut all = unpack(include_bytes!("../resources/catalog.zip"), "")?;
    for pkg in ONLINE.lock().unwrap().iter() {
        if let Some(old) = all.iter_mut().find(|p| p.id == pkg.id) {
            if version_parts(&old.version) < version_parts(&pkg.version) {
                *old = pkg.clone()
            }
        } else {
            all.push(pkg.clone())
        }
    }
    Ok(all)
}

fn download() -> Result<Vec<Package>> {
    let out = crate::device::required_command("curl", Code::CurlMissing)?
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "30",
            "--max-filesize",
            "12582912",
            "https://codeload.github.com/kindle-kapps/koreader-apps/zip/refs/heads/main",
        ])
        .output()?;
    if !out.status.success() {
        return Err(fail(Code::DeviceOperationFailed));
    }
    unpack(&out.stdout, "koreader-apps-main/")
}

#[tauri::command]
pub async fn refresh_catalog(app: Shared<'_>) -> std::result::Result<(), Failure> {
    background(app, move |_| {
        let packages = download()?;
        *ONLINE.lock().unwrap() = packages;
        Ok(())
    })
    .await
}

fn installed(device: &dyn DeviceTransport, id: &str) -> Option<String> {
    device
        .read(&format!("{PLUGINS}/{id}.koplugin/_meta.lua"), 65536)
        .ok()
        .and_then(|b| version(&b))
}

#[tauri::command]
pub async fn catalog(
    app: Shared<'_>,
    mode: Mode,
    connected: bool,
) -> std::result::Result<Vec<Package>, Failure> {
    background(app, move |app| {
        let mut all = packages()?;
        if connected {
            let device = app.transport(mode)?;
            let found = device.list(PLUGINS).unwrap_or_default();
            for pkg in &mut all {
                if found
                    .iter()
                    .any(|f| f.name == format!("{}.koplugin", pkg.id))
                {
                    pkg.installed = installed(device.as_ref(), &pkg.id);
                }
            }
        }
        Ok(all)
    })
    .await
}

#[tauri::command]
pub async fn manage_package(
    app: Shared<'_>,
    mode: Mode,
    id: String,
    remove: bool,
) -> std::result::Result<(), Failure> {
    background(app, move |app| {
        let pkg = packages()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| fail(Code::InvalidPathComponent))?;
        let _lock = app.mutations.lock().unwrap();
        let device = app.transport(mode)?;
        if remove {
            if id == "kapps" || installed(device.as_ref(), &id).is_none() {
                return Err(fail(Code::InvalidPathComponent));
            }
            device.mkdir("koreader/km-removed")?;
            return device.rename(
                &format!("{PLUGINS}/{id}.koplugin"),
                &format!("koreader/km-removed/{id}-{}", uuid::Uuid::new_v4()),
            );
        }
        deploy(device.as_ref(), &pkg, None)
    })
    .await
}
#[derive(Serialize)]
pub struct StoreStatus {
    installed: Option<String>,
    bundled: String,
}

fn version(meta: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(meta).ok()?;
    let rest = text[text.find("kapp_version")? + "kapp_version".len()..]
        .trim_start()
        .strip_prefix('=')?;
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let rest = &rest[1..];
    Some(rest[..rest.find(quote)?].to_string())
}

fn bundled() -> String {
    packages().expect("bundled catalog").remove(0).version
}

fn exists(device: &dyn DeviceTransport, name: &str) -> Result<bool> {
    Ok(device.list(PLUGINS)?.iter().any(|item| item.name == name))
}

fn remove_tree(device: &dyn DeviceTransport, path: &str) -> Result<()> {
    for item in device.list(path)? {
        if item.directory {
            remove_tree(device, &item.path)?;
        } else {
            device.remove_file(&item.path)?;
        }
    }
    device.remove_dir(path)
}

fn remove_if(device: &dyn DeviceTransport, name: &str) -> Result<()> {
    if exists(device, name)? {
        remove_tree(device, &format!("{PLUGINS}/{name}"))?;
    }
    Ok(())
}

fn install(app: &App, mode: Mode, work: &Work) -> Result<()> {
    let _lock = app.mutations.lock().unwrap();
    deploy(
        app.transport(mode)?.as_ref(),
        &packages()?.remove(0),
        Some(work),
    )
}

fn deploy(device: &dyn DeviceTransport, pkg: &Package, work: Option<&Work>) -> Result<()> {
    let dest = &format!("{}.koplugin", pkg.id);
    let new = &format!(".{dest}.new");
    let old = &format!(".{dest}.old");
    for (path, data) in pkg.files.iter().filter(|(path, _)| path.ends_with(".lua")) {
        crate::lua::state()?
            .load(data.as_slice())
            .set_mode(mlua::ChunkMode::Text)
            .into_function()
            .map_err(|_| Code::BackupLuaInvalid.message().with("path", path.clone()))?;
    }
    if let Some(w) = work {
        w.check()?;
    }
    device.mkdir(PLUGINS)?;
    // Recover from an interrupted previous install.
    if exists(device, old)? && !exists(device, dest)? {
        device.rename(&format!("{PLUGINS}/{old}"), &format!("{PLUGINS}/{dest}"))?;
    }
    if exists(device, dest)? {
        let v = installed(device, &pkg.id).ok_or_else(invalid)?;
        if version_parts(&v) > version_parts(&pkg.version) {
            return Err(invalid());
        }
    }
    remove_if(device, new)?;
    remove_if(device, old)?;
    let staged = (|| -> Result<()> {
        for (i, (path, data)) in pkg.files.iter().enumerate() {
            if let Some(w) = work {
                w.update(
                    Progress::File { name: path.clone() },
                    i as u64,
                    pkg.files.len() as u64,
                )?;
            }
            let target = format!("{PLUGINS}/{new}/{path}");
            if let Some((folder, _)) = target.rsplit_once('/') {
                device.mkdir(folder)?;
            }
            device.write(&target, data, false)?;
            if device.size(&target)? != data.len() as u64 {
                return Err(fail(Code::DeviceSizeMismatch));
            }
        }
        Ok(())
    })();
    if let Err(error) = staged {
        let _ = remove_if(device, new);
        return Err(error);
    }
    let had_old = exists(device, dest)?;
    let swapped = (|| -> Result<()> {
        if had_old {
            device.rename(&format!("{PLUGINS}/{dest}"), &format!("{PLUGINS}/{old}"))?;
        }
        device.rename(&format!("{PLUGINS}/{new}"), &format!("{PLUGINS}/{dest}"))
    })();
    if let Err(error) = swapped {
        if had_old && !exists(device, dest).unwrap_or(true) {
            let _ = device.rename(&format!("{PLUGINS}/{old}"), &format!("{PLUGINS}/{dest}"));
        }
        let _ = remove_if(device, new);
        return Err(error);
    }
    let _ = remove_if(device, old);
    Ok(())
}

#[tauri::command]
pub async fn store_status(
    app: Shared<'_>,
    mode: Mode,
) -> std::result::Result<StoreStatus, Failure> {
    background(app, move |app| status(&app, mode)).await
}

fn status(app: &App, mode: Mode) -> Result<StoreStatus> {
    let device = app.transport(mode)?;
    let installed = device
        .read(&format!("{PLUGINS}/{FINAL}/_meta.lua"), 64 * 1024)
        .ok()
        .and_then(|meta| version(&meta));
    Ok(StoreStatus {
        installed,
        bundled: bundled(),
    })
}

#[tauri::command]
pub async fn install_store(app: Shared<'_>, mode: Mode) -> std::result::Result<String, Failure> {
    background(app, move |app| {
        let weak = Arc::downgrade(&app);
        app.jobs.start(mode, JobLabel::InstallStore, move |work| {
            let app = weak.upgrade().ok_or_else(|| fail(Code::AppClosed))?;
            install(&app, mode, work)
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GitHub access"]
    fn public_catalog() {
        assert!(!download().unwrap().is_empty())
    }

    #[test]
    fn deploy_catalog() {
        let tmp = tempfile::tempdir().unwrap();
        let app = App::new(tmp.path().join("test")).unwrap();
        for pkg in packages().unwrap() {
            deploy(app.sim.as_ref(), &pkg, None).unwrap();
            assert_eq!(installed(app.sim.as_ref(), &pkg.id), Some(pkg.version));
        }
    }

    #[test]
    fn parses_versions() {
        assert_eq!(
            version(b"x = 1\n    kapp_version = \"1.12\",\n").as_deref(),
            Some("1.12")
        );
        assert_eq!(version(b"kapp_version='2'").as_deref(), Some("2"));
        assert_eq!(version(b"kapp_version = 3"), None);
        assert_eq!(version(b"nothing"), None);
        assert!(!bundled().is_empty());
    }

    #[test]
    fn simulator_install_replaces_old_version() {
        let sandbox = tempfile::tempdir().unwrap();
        let app = App::new(sandbox.path().join("app")).unwrap();
        let work = Work::test_work();
        assert_eq!(status(&app, Mode::Simulator).unwrap().installed, None);
        let old = format!("{PLUGINS}/{FINAL}");
        app.sim.mkdir(&old).unwrap();
        app.sim
            .write(
                &format!("{old}/_meta.lua"),
                b"kapp_version = \"0.1\"",
                false,
            )
            .unwrap();
        app.sim
            .write(&format!("{old}/stale.lua"), b"return 1", false)
            .unwrap();
        assert_eq!(
            status(&app, Mode::Simulator).unwrap().installed.as_deref(),
            Some("0.1")
        );
        install(&app, Mode::Simulator, &work).unwrap();
        let state = status(&app, Mode::Simulator).unwrap();
        assert_eq!(state.installed.as_deref(), Some(state.bundled.as_str()));
        assert!(app.sim.size(&format!("{old}/stale.lua")).is_err());
        for (path, data) in &packages().unwrap()[0].files {
            assert_eq!(
                app.sim.read(&format!("{old}/{path}"), 1 << 20).unwrap(),
                *data
            );
        }
        let names: Vec<_> = app
            .sim
            .list(PLUGINS)
            .unwrap()
            .into_iter()
            .map(|i| i.name)
            .collect();
        assert!(
            !names.contains(&format!(".{FINAL}.new")) && !names.contains(&format!(".{FINAL}.old"))
        );
    }
}
