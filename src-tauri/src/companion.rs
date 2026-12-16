use crate::{
    background,
    device::{DeviceTransport, Mode},
    messages::{fail, Code, Failure},
    App, Result, Shared,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Mutex;

const DIR: &str = "koreader/settings";
const SESSION: &str = "koreader/settings/kapps-remote.session";
const FRAME: &str = "koreader/settings/kapps-screen.png";
static REMOTE: Mutex<Option<String>> = Mutex::new(None);
static SHARING: Mutex<bool> = Mutex::new(false);

pub fn shutdown(app: &App) {
    let _ = remote(app, "stop", true);
    if *SHARING.lock().unwrap() {
        if let Ok(ssh) = app.wifi() {
            let _ = ssh.remove_file(FRAME);
        }
    }
}

fn invalid() -> Box<dyn std::error::Error + Send + Sync> {
    fail(Code::DeviceOperationFailed)
}
fn write(d: &dyn DeviceTransport, name: &str, bytes: &[u8]) -> Result<Value> {
    d.mkdir(DIR)?;
    d.write(&format!("{DIR}/{name}"), bytes, true)?;
    Ok(Value::Null)
}

fn metrics(interval: u32, status: &str) -> Result<Value> {
    #[cfg(target_os = "linux")]
    let mut m = crate::linux::metrics()?;
    #[cfg(not(target_os = "linux"))]
    let mut m = windows_metrics()?;
    m["interval"] = interval.clamp(10, 3600).into();
    m["status"] = status.chars().take(100).collect::<String>().into();
    Ok(m)
}

#[cfg(not(target_os = "linux"))]
fn windows_metrics() -> Result<Value> {
    let out = crate::device::system_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
        $ErrorActionPreference='Stop'
        $os=Get-CimInstance Win32_OperatingSystem
        $cpu=Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'"
        $disk=Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$env:SystemDrive'"
        @{at=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds(); cpu=[int]$cpu.PercentProcessorTime;
          ram=[int](100*(1-$os.FreePhysicalMemory/$os.TotalVisibleMemorySize));
          disk=[int](100*(1-$disk.FreeSpace/$disk.Size));processes=[int]$os.NumberOfProcesses;
          uptime=[int]((Get-Date)-$os.LastBootUpTime).TotalMinutes} | ConvertTo-Json -Compress
    "#,
        ])
        .output()?;
    if !out.status.success() {
        return Err(invalid());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn shortcut(action: &str) -> Option<&'static [u8]> {
    Some(match action {
        "play" => &[179],
        "prev" => &[177],
        "next" => &[176],
        "down" => &[174],
        "up" => &[175],
        "mute" => &[173],
        "start" => &[116],
        "back" => &[33],
        "forward" => &[34],
        "blank" => &[66],
        "endshow" => &[27],
        "switch" => &[18, 9],
        "left" => &[91, 37],
        "right" => &[91, 39],
        "desktop" => &[91, 68],
        _ => return None,
    })
}

#[cfg(windows)]
fn press(keys: &[u8]) {
    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
    }
    // Only the fixed table above can supply virtual keys.
    unsafe {
        for &key in keys {
            keybd_event(key, 0, 0, 0)
        }
        for &key in keys.iter().rev() {
            keybd_event(key, 0, 2, 0)
        }
    }
}

fn dispatch(
    batch: &str,
    mut deliver: impl FnMut(&[u8]) -> Result<()>,
    mut acknowledge: impl FnMut(&str) -> Result<()>,
) -> Result<Value> {
    let mut delivered = Vec::new();
    let mut pending = Vec::new();
    for line in batch.lines().take(8) {
        let (id, action) = line.split_once(' ').ok_or_else(invalid)?;
        if id.len() != 12 || !id.bytes().all(|c| c.is_ascii_digit()) {
            return Err(invalid());
        }
        if let Some(keys) = shortcut(action) {
            if !pending.is_empty() || deliver(keys).is_err() {
                pending.push(action);
                continue;
            }
            delivered.push(action);
        }
        acknowledge(id)?;
    }
    if !pending.is_empty() {
        // Never replay shortcuts into a different focused window or session.
        return Err(Code::RemoteBatchFailed.message()
            .with("done", delivered.join(", "))
            .with("pending", pending.join(", "))
            .into());
    }
    Ok(json!(delivered.last()))
}

fn remote(app: &App, op: &str, dry: bool) -> Result<Value> {
    let mut state = REMOTE.lock().unwrap();
    if op == "stop" {
        if let Some(token) = state.take() {
            app.wifi()?.exec(&format!(r#"cd /mnt/us/koreader/settings && if [ "$(cat kapps-remote.session)" = "{token}" ]; then rm -f kapps-remote.session; fi"#),128,4)?;
        }
        return Ok(Value::Null);
    }
    let ssh = app.wifi()?;
    if op == "start" {
        let token = uuid::Uuid::new_v4().simple().to_string();
        ssh.write(SESSION, token.as_bytes(), true)?;
        *state = Some(token);
        return Ok(Value::Null);
    }
    let token = state.as_ref().ok_or_else(invalid)?;
    let raw=ssh.exec(&format!(r#"cd /mnt/us/koreader/settings || exit 1
        [ "$(cat kapps-remote.session)" = "{token}" ] || exit 1
        now=$(date +%s)
        if [ $((now - $(stat -c %Y kapps-remote.session))) -ge 6 ]; then touch kapps-remote.session; fi
        count=0
        for f in kapps-remote-{token}-*; do
            [ -f "$f" ] && [ ! -L "$f" ] || break
            id=${{f##*-}}
            case "$id" in *[!0-9]*) continue;; esac
            [ "${{#id}}" = 12 ] || continue
            if [ $((now - $(stat -c %Y "$f"))) -ge 4 ]; then rm -f "$f"; continue; fi
            action=$(head -c 16 "$f")
            case "$action" in *[!a-z]*) action=invalid;; esac
            printf '%s %s\n' "$id" "$action"
            count=$((count + 1))
            if [ "$count" = 8 ]; then break; fi
        done"#), 512, 4)?;
    dispatch(std::str::from_utf8(&raw)?, |keys| {
        if !dry {
            #[cfg(windows)]
            press(keys);
            #[cfg(target_os = "linux")]
            crate::linux::press(keys)?;
        }
        Ok(())
    }, |id| ssh.remove_file(&format!("{DIR}/kapps-remote-{token}-{id}")))
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Dashboard {
        interval: u32,
        status: String,
    },
    Frame {
        png: String,
    },
    ClearFrame,
    Start,
    Stop,
    Poll {
        dry: bool,
    },
    Send {
        text: String,
    },
    Receive,
    Configure {
        language: String,
        sort: String,
        columns: u8,
        versions: bool,
    },
}

fn execute(app: &App, mode: Mode, req: Request) -> Result<Value> {
    let sim = mode == Mode::Simulator;
    match req {
        Request::Start | Request::Stop | Request::Poll { .. } if sim => Ok(Value::Null),
        Request::Start => remote(app, "start", true),
        Request::Stop => remote(app, "stop", true),
        Request::Poll { dry } => remote(app, "poll", dry),
        Request::Configure {
            language,
            sort,
            columns,
            versions,
        } => {
            if !matches!(language.as_str(), "en" | "es" | "auto")
                || !matches!(sort.as_str(), "name" | "recent" | "default")
                || !matches!(columns, 3 | 4)
            {
                return Err(invalid());
            }
            let _guard = app.mutations.lock().unwrap();
            let config =
                json!({ "language":language,"sort":sort,"columns":columns,"versions":versions });
            write(
                app.transport(mode)?.as_ref(),
                "kapps-manager.json",
                &serde_json::to_vec(&config)?,
            )
        }
        other => {
            let dev: std::sync::Arc<dyn DeviceTransport> =
                if sim { app.sim.clone() } else { app.wifi()? };
            let d = dev.as_ref();
            match other {
                Request::Dashboard { interval, status } => {
                    let m = if sim {
                        json!({"cpu":23,"disk":42,"ram":68,"processes":140,"uptime":213,"at":chrono::Utc::now().timestamp(),"interval":interval,"status":status})
                    } else {
                        metrics(interval, &status)?
                    };
                    write(d, "kapps-dashboard.json", &serde_json::to_vec(&m)?)?;
                    Ok(m)
                }
                Request::Frame { png } => {
                    if png.len() > 3000000 {
                        return Err(invalid());
                    }
                    let data = STANDARD.decode(png)?;
                    if !data.starts_with(b"\x89PNG\r\n\x1a\n")
                        || data.get(16..24) != Some(&[0, 0, 2, 88, 0, 0, 3, 32])
                    {
                        return Err(invalid());
                    }
                    let mut frame = std::io::Cursor::new(Vec::new());
                    let image =
                        image::load_from_memory_with_format(&data, image::ImageFormat::Png)?;
                    image
                        .to_luma8()
                        .write_to(&mut frame, image::ImageFormat::Png)?;
                    let mut active = SHARING.lock().unwrap();
                    write(d, "kapps-screen.png", frame.get_ref())?;
                    if !sim {
                        *active = true
                    }
                    Ok(Value::Null)
                }
                Request::ClearFrame => {
                    let mut active = SHARING.lock().unwrap();
                    if d.size(FRAME).is_ok() {
                        d.remove_file(FRAME)?
                    }
                    if !sim {
                        *active = false
                    }
                    Ok(Value::Null)
                }
                Request::Send { text } => {
                    if text.is_empty() || text.len() > 32768 || text.contains('\0') {
                        return Err(invalid());
                    }
                    write(d, "kapps-in.txt", text.as_bytes())
                }
                Request::Receive => {
                    let path = if sim {
                        "koreader/settings/kapps-in.txt"
                    } else {
                        "koreader/settings/kapps-out.txt"
                    };
                    let bytes = d.read(path, 32768)?;
                    Ok(Value::String(String::from_utf8(bytes)?))
                }
                _ => unreachable!(),
            }
        }
    }
}
#[tauri::command]
pub async fn companion(
    app: Shared<'_>,
    mode: Mode,
    request: Request,
) -> std::result::Result<Value, Failure> {
    background(app, move |app| execute(&app, mode, request)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a paired PC and Kindle with no active remote session"]
    fn paired_reader() -> Result<()> {
        let profile = dirs::data_local_dir().ok_or_else(invalid)?
            .join("es.kindlemanager.desktop");
        let folder = tempfile::tempdir()?;
        let app = App::new(folder.path().join("test"))?;
        let ip = std::fs::read_to_string(profile.join("kindle-ip"))?;
        let pin = profile.join("kindle-host-key");
        assert!(pin.is_file());
        let connection = crate::device::Ssh::connect(
            ip.trim().parse()?,
            &crate::device::key_path()?,
            &pin,
            app.runtime.clone(),
        )?;
        *app.ssh.lock().unwrap() = Some(std::sync::Arc::new(connection));
        let ssh = app.wifi()?;
        let sample = metrics(30, "test")?;
        assert!(sample["cpu"].is_number() && sample["ram"].is_number());
        let scratch = format!("koreader/settings/km-test-{}.json", uuid::Uuid::new_v4());
        ssh.write(&scratch, &serde_json::to_vec(&sample)?, false)?;
        let response = ssh.read(&scratch, 4096)?;
        ssh.remove_file(&scratch)?;
        assert_eq!(sample, serde_json::from_slice::<Value>(&response)?);
        assert!(ssh.size(SESSION).is_err());
        remote(&app, "start", true)?;
        let token = String::from_utf8(ssh.read(SESSION, 64)?)?;
        let file = format!("koreader/settings/kapps-remote-{token}-000000000001");
        ssh.write(&file, b"next\n", false)?;
        let result = remote(&app, "poll", true);
        remote(&app, "stop", true)?;
        assert_eq!(result?, "next");
        Ok(())
    }

    #[test]
    fn remote_acknowledges_only_delivered_shortcuts() {
        let mut ack = Vec::new();
        let mut attempts = 0;
        let result = dispatch(
            "000000000001 play\n000000000002 left\n000000000003 next\n",
            |_| {
                attempts += 1;
                if attempts == 1 { Ok(()) } else { Err(invalid()) }
            },
            |id| { ack.push(id.to_owned()); Ok(()) },
        );
        let error = Failure::from_error(result.unwrap_err());
        let data = serde_json::to_value(error).unwrap();
        assert_eq!(data["params"]["done"], "play");
        assert_eq!(data["params"]["pending"], "left, next");
        assert_eq!(attempts, 2);
        assert_eq!(ack, ["000000000001"]);
    }

    #[test]
    fn simulation() {
        let folder = tempfile::tempdir().unwrap();
        let app = App::new(folder.path().join("app")).unwrap();
        let run = |r| execute(&app, Mode::Simulator, r);
        run(Request::Send {
            text: "¡Hola!".into(),
        })
        .unwrap();
        assert_eq!(run(Request::Receive).unwrap(), "¡Hola!");
        assert!(run(Request::Send {
            text: "x".repeat(32769)
        })
        .is_err());
        assert!(run(Request::Frame {
            png: "invalid".into()
        })
        .is_err());
        let mut frame = std::io::Cursor::new(Vec::new());
        image::GrayImage::new(600, 800)
            .write_to(&mut frame, image::ImageFormat::Png)
            .unwrap();
        run(Request::Frame {
            png: STANDARD.encode(frame.get_ref()),
        })
        .unwrap();
        assert!(app.sim.size(FRAME).unwrap() < 524288);
        run(Request::ClearFrame).unwrap();
        assert!(app.sim.size(FRAME).is_err());
        assert!(run(Request::Dashboard {
            interval: 20,
            status: "test".into()
        })
        .unwrap()["ram"]
            .is_number());
        assert_eq!(shortcut("play"), Some(&[179u8][..]));
        assert!(shortcut("unknown").is_none());
    }
}
