#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod covers;
mod companion;
mod device;
#[cfg(target_os = "linux")]
mod linux;
mod jobs;
mod library;
mod lua;
mod manga;
mod messages;
mod screen;
mod settings;
mod status;
mod store;
mod tools;

use base64::{engine::general_purpose::STANDARD, Engine};
use device::{DeviceTransport, Local, Mode, Ssh, Usb};
use messages::{fail, Code, Failure};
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

pub fn write_local(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| fail(Code::InvalidLocalPath))?;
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

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Language {
    #[default]
    En,
    Es,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    mode: Mode,
    name: Option<String>,
    #[serde(default)]
    language: Language,
    hide_serial: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::Device,
            name: None,
            language: Language::default(),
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
        let mut local = Local::default();
        local.root = data.join("simulador");
        let sim = Arc::new(local);
        if sim.size(".km-sim-ready").is_err() {
            for folder in [
                "documents/Comics",
                "documents/Notes",
                "documents/Terra Nova.sdr",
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
                    "documents/Terra Nova.txt",
                    "Terra Nova\n\n47° 18′ N · 11° 23′ E",
                ),
                ("documents/Notes/Index.txt", "ISBN 978-0-00-000000-2\n"),
                (
                    "documents/._Terra Nova.txt",
                    "demo",
                ),
                (
                    "documents/Terra Nova.sdr/metadata.txt.lua",
                    r#"return { percent_finished = 0.64, doc_props = { title = "Terra Nova", authors = "Alex Vidal" }, annotations = {{ text = "47° 18′ N", note = "Checkpoint A", page = 18 }} }"#,
                ),
                (
                    "koreader/settings.reader.lua",
                    r#"return { lastfile = "/mnt/us/documents/Terra Nova.txt", night_mode = false, page_turns_tap_zones = "left_right", full_refresh_count = 6, night_full_refresh_count = 3, screensaver_type = "cover", footer = { battery = true, time = true, percentage = true } }"#,
                ),
                (
                    "koreader/settings/gestures.lua",
                    r#"return { gesture_reader = { one_finger_swipe_right_edge_up = { increase_font = 1 } } }"#,
                ),
                (
                    "koreader/patches/2-manga-light-mode.lua",
                    "-- Simulator sample patch.\n",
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
            .filter(|usb| usb.root.is_dir() && usb.local().is_ok())
    }

    fn wifi(&self) -> Result<Arc<Ssh>> {
        self.ssh
            .lock()
            .unwrap()
            .as_ref()
            .filter(|ssh| ssh.connected())
            .cloned()
            .ok_or_else(|| fail(Code::SshRequired))
    }

    fn transport(&self, mode: Mode) -> Result<Arc<dyn DeviceTransport>> {
        if mode == Mode::Simulator {
            return Ok(self.sim.clone());
        }
        if let Some(usb) = self.usb() {
            return Ok(Arc::new(usb.local()?));
        }
        if let Ok(ssh) = self.wifi() {
            return Ok(ssh);
        }
        Err(fail(Code::DeviceConnectionRequired))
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
                return Err(fail(Code::SshKeyMissing));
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
                return Err(fail(Code::WifiKindleNotFound));
            }
        }
        Ok(())
    }
}

type Shared<'a> = State<'a, Arc<App>>;

async fn background<T: Send + 'static>(
    app: Shared<'_>,
    operation: impl FnOnce(Arc<App>) -> Result<T> + Send + 'static,
) -> std::result::Result<T, Failure> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || operation(app))
        .await
        .map_err(|e| Code::OperationInterrupted.message().with("detail", e.to_string()))?
        .map_err(Failure::from_error)
}

#[tauri::command]
fn get_preferences(app: Shared<'_>) -> Option<Preferences> {
    fs::read(app.data.join("preferencias.json"))
        .ok()
        .and_then(|bytes| parse_preferences(&bytes))
}

/// Preferences saved before the language field existed come from Spanish-only builds:
/// open them in Spanish and turn the old default name into the localized one.
fn parse_preferences(bytes: &[u8]) -> Option<Preferences> {
    let raw: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let legacy = raw.get("language").is_none();
    let mut preferences: Preferences = serde_json::from_value(raw).ok()?;
    if legacy {
        preferences.language = Language::Es;
        if preferences.name.as_deref() == Some("Mi Kindle") {
            preferences.name = None;
        }
    }
    Some(preferences)
}

#[tauri::command]
async fn save_preferences(
    app: Shared<'_>,
    mut preferences: Preferences,
) -> std::result::Result<(), Failure> {
    background(app, move |app| {
        if let Some(name) = &mut preferences.name {
            *name = name.trim().chars().filter(|c| !c.is_control()).take(50).collect();
            if name.is_empty() {
                return Err(fail(Code::KindleNameRequired));
            }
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
) -> std::result::Result<status::Status, Failure> {
    background(app, move |app| {
        if mode == Mode::Simulator {
            return Ok(status::collect(None, None, Some(app.sim.as_ref()), true));
        }
        let ip = address
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().parse::<Ipv4Addr>())
            .transpose()
            .map_err(|_| fail(Code::Ipv4Invalid))?;
        if ip.is_some_and(|ip| !ip.is_private() && !ip.is_link_local()) {
            return Err(fail(Code::IpNotLocal));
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
async fn mount_usb(app: Shared<'_>) -> std::result::Result<String, Failure> {
    background(app, |app| {
        let _guard = app.discovery.lock().unwrap();
        #[cfg(target_os = "linux")]
        {
            let usb = linux::mount()?;
            let id = usb.mount_id.clone();
            *app.usb.lock().unwrap() = Some(usb);
            Ok(id)
        }
        #[cfg(not(target_os = "linux"))]
        Err(fail(Code::MountFailed))
    }).await
}

#[tauri::command]
async fn setup_key(app: Shared<'_>, mode: Mode, relink: bool, mount_id: Option<String>) -> std::result::Result<(), Failure> {
    background(app, move |app| {
        if mode == Mode::Simulator {
            return Ok(());
        }
        let _guard = app.discovery.lock().unwrap();
        #[cfg(target_os = "linux")]
        let usb = linux::selected(mount_id.as_deref())?;
        #[cfg(not(target_os = "linux"))]
        let usb = {
            let _ = mount_id;
            device::find_usb().ok_or_else(|| fail(Code::UsbNotFound))?
        };
        let local = usb.local()?;
        device::install_key(&local, &device::key_path()?)?;
        #[cfg(target_os = "linux")]
        linux::selected(mount_id.as_deref())?;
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
        .on_window_event(|window,event| {
            if matches!(event,tauri::WindowEvent::CloseRequested{..}) {
                companion::shutdown(window.state::<Arc<App>>().inner());
            }
        })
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
            mount_usb,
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
            tools::reading_stats,
            store::store_status,
            store::install_store,
            store::catalog,
            store::refresh_catalog,
            store::manage_package,
            companion::companion
        ])
        .run(tauri::generate_context!())
        .expect("Could not start Kindle Manager");
}

#[cfg(test)]
mod preference_tests {
    use super::*;

    #[test]
    fn legacy_default_name_becomes_localized() {
        let saved = r#"{"mode":"device","name":"Mi Kindle","hide_serial":true}"#;
        assert!(parse_preferences(saved.as_bytes()).unwrap().name.is_none());
        let current = r#"{"mode":"device","name":"Mi Kindle","language":"en","hide_serial":true}"#;
        let preferences = parse_preferences(current.as_bytes()).unwrap();
        assert!(matches!(preferences.language, Language::En));
        assert_eq!(preferences.name.as_deref(), Some("Mi Kindle"));
    }

    #[test]
    fn legacy_preferences_keep_existing_values_and_open_in_spanish() {
        let saved = r#"{"mode":"simulator","name":"Travel Kindle","hide_serial":false}"#;
        let preferences = parse_preferences(saved.as_bytes()).unwrap();
        assert!(matches!(preferences.language, Language::Es));
        assert!(preferences.mode == Mode::Simulator);
        assert_eq!(preferences.name.as_deref(), Some("Travel Kindle"));
        assert!(!preferences.hide_serial);
    }
}
