use crate::{
    device::{Local, Usb},
    messages::{fail, Code},
    Result,
};
use serde::Deserialize;
use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

pub fn binary(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| {
            p.is_absolute()
                && p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

#[derive(Deserialize)]
struct Block {
    name: String,
    label: Option<String>,
    fstype: Option<String>,
    mountpoint: Option<PathBuf>,
    serial: Option<String>,
    #[serde(default)]
    children: Vec<Block>,
}

fn volumes(data: &[u8]) -> Vec<Block> {
    #[derive(Deserialize)]
    struct List {
        blockdevices: Vec<Block>,
    }
    let Ok(list) = serde_json::from_slice::<List>(data) else {
        return vec![];
    };
    let mut pending = list.blockdevices;
    let mut result = vec![];
    while let Some(mut b) = pending.pop() {
        for mut child in b.children.drain(..) {
            if child.serial.as_deref().unwrap_or_default().is_empty() {
                child.serial = b.serial.clone();
            }
            pending.push(child);
        }
        if b.fstype.as_deref() == Some("vfat")
            && b.label
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("Kindle"))
            && !b.name.is_empty()
            && b.name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            b.serial = b.serial.as_deref().and_then(valid_serial);
            result.push(b);
        }
    }
    result
}
// Inspect the USB ancestor of the partition, not a different device on the bus.
fn kindle_device(block: &mut Block) -> bool {
    if block.name.starts_with("loop") {
        return cfg!(test);
    }
    let Ok(node) = PathBuf::from("/sys/class/block")
        .join(&block.name)
        .canonicalize()
    else {
        return false;
    };
    for parent in node.ancestors() {
        let read = |key| fs::read_to_string(parent.join(key)).unwrap_or_default();
        let vendor = read("idVendor");
        if vendor.is_empty() {
            continue;
        }
        if vendor.trim() != "1949" || read("idProduct").trim() != "0004" {
            return false;
        }
        if block.serial.is_none() {
            block.serial = valid_serial(&read("serial"));
        }
        return true;
    }
    false
}

fn valid_serial(value: &str) -> Option<String> {
    let prefix = value.trim().get(..16)?;
    prefix
        .bytes()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        .then(|| prefix.to_owned())
}

fn scan() -> Vec<Block> {
    let mut devices = Command::new("lsblk")
        .args(["-J", "-b", "-o", "NAME,LABEL,FSTYPE,MOUNTPOINT,SIZE,SERIAL"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| volumes(&o.stdout))
        .unwrap_or_default();
    devices.retain_mut(kindle_device);
    devices
}
fn space(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut info = MaybeUninit::uninit();
    // statvfs initializes the output on success and the C string lives through the call.
    let s = unsafe {
        if libc::statvfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
            return None;
        }
        info.assume_init()
    };
    Some((
        s.f_blocks as u64 * s.f_frsize as u64,
        s.f_bavail as u64 * s.f_frsize as u64,
    ))
}
fn mount_id(file: &fs::File) -> Option<String> {
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd())).ok()?;
    let id = info
        .lines()
        .find_map(|line| line.strip_prefix("mnt_id:"))?
        .trim();
    let meta = file.metadata().ok()?;
    Some(format!("{}-{}-{}", id, meta.dev(), meta.ino()))
}

// Keep the verified filesystem pinned for this operation only. Never resolve
// subsequent writes through a mountpoint that may expose the host directory.
pub fn open_mount(usb: &Usb) -> Option<Local> {
    let file = fs::File::open(&usb.root).ok()?;
    if mount_id(&file)? != usb.mount_id {
        return None;
    }
    Some(Local {
        root: format!("/proc/self/fd/{}", file.as_raw_fd()).into(),
        _mount: Some(file),
    })
}

pub fn selected(id: Option<&str>) -> Result<Usb> {
    scan()
        .into_iter()
        .filter_map(mounted)
        .find(|usb| Some(usb.mount_id.as_str()) == id)
        .ok_or_else(|| fail(Code::UsbNotFound))
}

fn mounted(b: Block) -> Option<Usb> {
    let root = b
        .mountpoint
        .filter(|p| p.is_absolute() && p.is_dir() && p.parent().is_some())?;
    let file = fs::File::open(&root).ok()?;
    if file.metadata().ok()?.dev() != fs::metadata(format!("/dev/{}", b.name)).ok()?.rdev() {
        return None;
    }
    let mount_id = mount_id(&file)?;
    let (size, free) = space(&root)?;
    Some(Usb {
        mount_id,
        root,
        size: Some(size),
        free: Some(free),
        serial: b.serial,
    })
}
pub fn find_usb() -> Option<Usb> {
    scan().into_iter().find_map(mounted)
}
pub fn pending() -> bool {
    scan().iter().any(|b| b.mountpoint.is_none())
}
pub fn mount() -> Result<Usb> {
    let error = || fail(Code::MountFailed);
    let b = scan()
        .into_iter()
        .find(|b| b.mountpoint.is_none())
        .ok_or_else(error)?;
    let out = Command::new("udisksctl")
        .args(["mount", "-b", &format!("/dev/{}", b.name)])
        .output()
        .map_err(|_| error())?;
    if !out.status.success() {
        return Err(error());
    }
    scan()
        .into_iter()
        .find(|v| v.name == b.name && v.serial == b.serial)
        .and_then(mounted)
        .ok_or_else(error)
}

fn cpu(line: &str) -> Option<(u64, u64)> {
    let v = line
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .take(8)
        .map(str::parse::<u64>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    Some((v.iter().sum(), v.get(3)? + v.get(4)?))
}
fn usage(first: &str, second: &str, mem: &str, uptime: &str) -> Option<(u64, u64, u64)> {
    let (t, i) = cpu(first)?;
    let (total, idle) = cpu(second)?;
    let percent =
        |size: u64, free: u64| size.checked_sub(free)?.checked_mul(100)?.checked_div(size);
    let field = |key: &str| {
        mem.lines()
            .find_map(|s| s.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    Some((
        percent(total.checked_sub(t)?, idle.checked_sub(i)?)?,
        percent(field("MemTotal:")?, field("MemAvailable:")?)?,
        uptime.split('.').next()?.parse::<u64>().ok()? / 60,
    ))
}
pub fn metrics() -> Result<serde_json::Value> {
    let error = || fail(Code::DeviceOperationFailed);
    let mut first = fs::read_to_string("/proc/stat")?;
    let mut attempts = 0;
    let (cpu, ram, uptime) = loop {
        attempts += 1;
        std::thread::sleep(std::time::Duration::from_millis(250));
        let second = fs::read_to_string("/proc/stat")?;
        if let Some(sample) = usage(
            &first,
            &second,
            &fs::read_to_string("/proc/meminfo")?,
            &fs::read_to_string("/proc/uptime")?,
        ) {
            break sample;
        }
        // iowait can decrease across samples. Use the newer baseline.
        if attempts >= 3 {
            return Err(error());
        }
        first = second;
    };
    let (size, free) = space("/".as_ref()).ok_or_else(error)?;
    let disk = 100u128 * (size - free) as u128 / size.max(1) as u128;
    let processes = fs::read_dir("/proc")?
        .flatten()
        .filter(|p| p.file_name().to_string_lossy().parse::<u32>().is_ok())
        .count();
    Ok(
        serde_json::json!({"cpu":cpu,"ram":ram,"uptime":uptime,"disk":disk,"processes":processes,"at":chrono::Utc::now().timestamp()}),
    )
}
pub fn press(keys: &[u8]) -> Result<()> {
    let error = || fail(Code::RemoteUnavailable);
    let (modifier, key) = match keys {
        [179] => ("", "XF86AudioPlay"),
        [177] => ("", "XF86AudioPrev"),
        [176] => ("", "XF86AudioNext"),
        [174] => ("", "XF86AudioLowerVolume"),
        [175] => ("", "XF86AudioRaiseVolume"),
        [173] => ("", "XF86AudioMute"),
        [116] => ("", "F5"),
        [33] => ("", "Page_Up"),
        [34] => ("", "Page_Down"),
        [66] => ("", "b"),
        [27] => ("", "Escape"),
        [18, 9] => ("alt", "Tab"),
        [91, 37] => ("super", "Left"),
        [91, 39] => ("super", "Right"),
        [91, 68] => ("super", "d"),
        _ => return Err(error()),
    };
    let out = if std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
    {
        let mut cmd = Command::new("wtype");
        if !modifier.is_empty() {
            cmd.args([
                "-M",
                if modifier == "super" {
                    "logo"
                } else {
                    modifier
                },
            ]);
        }
        cmd.args(["-k", key]).output()
    } else {
        let chord = if modifier.is_empty() {
            key.to_string()
        } else {
            format!("{modifier}+{key}")
        };
        Command::new("xdotool").args(["key", &chord]).output()
    };
    if out.is_ok_and(|o| o.status.success()) {
        Ok(())
    } else {
        Err(error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an isolated X11 display"]
    fn virtual_display() {
        assert!(press(&[116]).is_ok());
        assert!(press(&[0]).is_err());
    }

    #[test]
    fn live_metrics() {
        let sample = metrics().unwrap();
        for field in ["cpu", "ram", "disk"] {
            assert!(sample[field].as_u64().unwrap() <= 100);
        }
    }

    #[test]
    #[ignore = "requires a mounted test volume"]
    fn mounted_volume() {
        let usb = find_usb().unwrap();
        assert_eq!(usb.root, PathBuf::from("/mnt/Kindle"));
        assert!(usb.size.unwrap() > usb.free.unwrap());
        assert!(selected(Some(&usb.mount_id)).is_ok());
        assert!(selected(Some("other")).is_err());
        assert!(usb.local().is_ok());
        let mut stale = usb;
        let host = tempfile::tempdir().unwrap();
        stale.root = host.path().into();
        assert!(stale.local().is_err());
    }

    #[test]
    fn usb_tree() {
        let v = volumes(include_bytes!("../fixtures/lsblk.json"));
        assert_eq!(v.len(), 2);
        assert!(v
            .iter()
            .any(|b| b.mountpoint.is_none() && b.serial.is_none()));
        assert!(v
            .iter()
            .any(|b| b.mountpoint.is_some() && b.serial.as_deref() == Some("ABCDEFGHIJKLMNOP")));
    }
    #[test]
    fn proc_samples() {
        let s = include_str!("../fixtures/proc.txt")
            .split("---")
            .map(str::trim)
            .collect::<Vec<_>>();
        assert_eq!(usage(s[0], s[1], s[2], s[3]), Some((25, 60, 2)));
        let lower = "cpu 120 0 0 101 18 0 0 0";
        assert!(usage("cpu 100 0 0 100 20 0 0 0", lower, s[2], s[3]).is_none());
        assert_eq!(
            usage(lower, "cpu 130 0 0 111 18 0 0 0", s[2], s[3]),
            Some((50, 60, 2))
        );
        assert!(usage("", s[1], s[2], s[3]).is_none());
    }
}
