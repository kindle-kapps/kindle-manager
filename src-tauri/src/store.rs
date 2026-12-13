use crate::jobs::{JobLabel, Progress, Work};
use crate::messages::{Code, Failure};
use crate::{background, device::DeviceTransport, fail, App, Result, Shared};
use crate::device::Mode;
use serde::Serialize;
use std::sync::Arc;

const PLUGINS: &str = "koreader/plugins";
const FINAL: &str = "kapps.koplugin";
const NEW: &str = ".kapps.koplugin.new";
const OLD: &str = ".kapps.koplugin.old";

/// Files of `kapps.koplugin`; refresh them with `node scripts/sync-store.mjs`.
pub const FILES: &[(&str, &[u8])] = &[
    ("_meta.lua", include_bytes!("../resources/kapps.koplugin/_meta.lua")),
    ("main.lua", include_bytes!("../resources/kapps.koplugin/main.lua")),
    ("kapps_en.lua", include_bytes!("../resources/kapps.koplugin/kapps_en.lua")),
    ("kapps_store.lua", include_bytes!("../resources/kapps.koplugin/kapps_store.lua")),
    ("icons/app.svg", include_bytes!("../resources/kapps.koplugin/icons/app.svg")),
    ("icons/apps.svg", include_bytes!("../resources/kapps.koplugin/icons/apps.svg")),
];

#[derive(Serialize)]
pub struct StoreStatus {
    installed: Option<String>,
    bundled: String,
}

fn version(meta: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(meta).ok()?;
    let rest = text[text.find("kapp_version")? + "kapp_version".len()..].trim_start().strip_prefix('=')?;
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let rest = &rest[1..];
    Some(rest[..rest.find(quote)?].to_string())
}

fn bundled() -> String {
    FILES.iter().find(|(path, _)| *path == "_meta.lua").and_then(|(_, data)| version(data)).unwrap_or_default()
}

fn exists(device: &dyn DeviceTransport, name: &str) -> Result<bool> {
    Ok(device.list(PLUGINS)?.iter().any(|item| item.name == name))
}

fn remove_tree(device: &dyn DeviceTransport, path: &str) -> Result<()> {
    for item in device.list(path)? {
        if item.directory { remove_tree(device, &item.path)?; } else { device.remove_file(&item.path)?; }
    }
    device.remove_dir(path)
}

fn remove_if(device: &dyn DeviceTransport, name: &str) -> Result<()> {
    if exists(device, name)? { remove_tree(device, &format!("{PLUGINS}/{name}"))?; }
    Ok(())
}

fn install(app: &App, mode: Mode, work: &Work) -> Result<()> {
    for (path, data) in FILES.iter().filter(|(path, _)| path.ends_with(".lua")) {
        crate::lua::state()?
            .load(*data)
            .set_mode(mlua::ChunkMode::Text)
            .into_function()
            .map_err(|_| Code::BackupLuaInvalid.message().with("path", *path))?;
    }
    let _guard = app.mutations.lock().unwrap();
    work.check()?;
    let device = app.transport(mode)?;
    let device = device.as_ref();
    device.mkdir(PLUGINS)?;
    // Recover from an interrupted previous install.
    if exists(device, OLD)? && !exists(device, FINAL)? {
        device.rename(&format!("{PLUGINS}/{OLD}"), &format!("{PLUGINS}/{FINAL}"))?;
    }
    remove_if(device, NEW)?;
    remove_if(device, OLD)?;
    let staged = (|| -> Result<()> {
        for (i, (path, data)) in FILES.iter().enumerate() {
            work.update(Progress::File { name: (*path).into() }, i as u64, FILES.len() as u64)?;
            let target = format!("{PLUGINS}/{NEW}/{path}");
            if let Some((folder, _)) = target.rsplit_once('/') { device.mkdir(folder)?; }
            device.write(&target, data, false)?;
            if device.size(&target)? != data.len() as u64 { return Err(fail(Code::DeviceSizeMismatch)); }
        }
        Ok(())
    })();
    if let Err(error) = staged {
        let _ = remove_if(device, NEW);
        return Err(error);
    }
    let had_old = exists(device, FINAL)?;
    let swapped = (|| -> Result<()> {
        if had_old { device.rename(&format!("{PLUGINS}/{FINAL}"), &format!("{PLUGINS}/{OLD}"))?; }
        device.rename(&format!("{PLUGINS}/{NEW}"), &format!("{PLUGINS}/{FINAL}"))
    })();
    if let Err(error) = swapped {
        if had_old && !exists(device, FINAL).unwrap_or(true) {
            let _ = device.rename(&format!("{PLUGINS}/{OLD}"), &format!("{PLUGINS}/{FINAL}"));
        }
        let _ = remove_if(device, NEW);
        return Err(error);
    }
    let _ = remove_if(device, OLD);
    Ok(())
}

#[tauri::command]
pub async fn store_status(app: Shared<'_>, mode: Mode) -> std::result::Result<StoreStatus, Failure> {
    background(app, move |app| status(&app, mode)).await
}

fn status(app: &App, mode: Mode) -> Result<StoreStatus> {
    let device = app.transport(mode)?;
    let installed = device.read(&format!("{PLUGINS}/{FINAL}/_meta.lua"), 64 * 1024).ok().and_then(|meta| version(&meta));
    Ok(StoreStatus { installed, bundled: bundled() })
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
    fn parses_versions() {
        assert_eq!(version(b"x = 1\n    kapp_version = \"1.12\",\n").as_deref(), Some("1.12"));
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
        app.sim.write(&format!("{old}/_meta.lua"), b"kapp_version = \"0.1\"", false).unwrap();
        app.sim.write(&format!("{old}/stale.lua"), b"return 1", false).unwrap();
        assert_eq!(status(&app, Mode::Simulator).unwrap().installed.as_deref(), Some("0.1"));
        install(&app, Mode::Simulator, &work).unwrap();
        let state = status(&app, Mode::Simulator).unwrap();
        assert_eq!(state.installed.as_deref(), Some(state.bundled.as_str()));
        assert!(app.sim.size(&format!("{old}/stale.lua")).is_err());
        for (path, data) in FILES {
            assert_eq!(app.sim.read(&format!("{old}/{path}"), 1 << 20).unwrap(), *data);
        }
        let names: Vec<_> = app.sim.list(PLUGINS).unwrap().into_iter().map(|i| i.name).collect();
        assert!(!names.contains(&NEW.to_string()) && !names.contains(&OLD.to_string()));
    }
}
