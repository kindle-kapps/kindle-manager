use crate::{
    device::{DeviceTransport, Model, Ssh, Usb},
    lua,
};
use serde::Serialize;

#[derive(Clone, Default, Serialize)]
pub struct Status {
    usb: bool,
    ssh: bool,
    model: Option<&'static str>,
    code: Option<String>,
    serial: Option<String>,
    firmware: Option<String>,
    jailbreak: Option<bool>,
    koreader: Option<String>,
    running: Option<bool>,
    autostart: Option<bool>,
    amazon_blocks: Option<usize>,
    battery: Option<u8>,
    total: Option<u64>,
    free: Option<u64>,
    wifi: Option<String>,
    ip: Option<String>,
    uptime: Option<String>,
    temperature: Option<String>,
    reading: Option<Reading>,
}

#[derive(Clone, Serialize)]
struct Reading {
    title: String,
    author: Option<String>,
    progress: Option<u8>,
    cover: Option<String>,
}

fn value(source: &str) -> Option<String> {
    let source = source.trim();
    (!source.is_empty() && source != "?").then(|| source.to_owned())
}

fn firmware(text: &str) -> Option<String> {
    regex::Regex::new(r"\b\d+\.\d+(?:\.\d+){1,4}\b")
        .ok()?
        .find(text)
        .map(|m| m.as_str().into())
}

fn serial(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .find(|part| Model::from_serial(part).is_some() && part.starts_with(['G', 'B', '9']))
        .map(str::to_owned)
}

fn parse_uptime(input: &str) -> Option<String> {
    let seconds = input.split_whitespace().next()?.parse::<f64>().ok()? as u64;
    let minutes = seconds / 60;
    Some(if minutes < 60 {
        format!("{minutes} min")
    } else if minutes < 1440 {
        format!("{} h {} min", minutes / 60, minutes % 60)
    } else {
        format!("{} d {} h", minutes / 1440, minutes / 60 % 24)
    })
}

pub fn metadata_paths(book: &str) -> Vec<String> {
    if let Some((stem, ext)) = book.rsplit_once('.') {
        vec![
            format!("{stem}.sdr/metadata.{ext}.lua"),
            format!("{book}.sdr/metadata.{ext}.lua"),
            format!("koreader/docsettings/{stem}.sdr/metadata.{ext}.lua"),
        ]
    } else {
        Vec::new()
    }
}

fn current(book_data: &dyn DeviceTransport, with_cover: bool) -> Option<Reading> {
    let prefs = lua::eval(
        &book_data
            .read("koreader/settings.reader.lua", 4 * 1024 * 1024)
            .ok()?,
    )
    .ok()?;
    let book = prefs.get("lastfile")?.as_str()?.strip_prefix("/mnt/us/")?;
    crate::device::clean(book).ok()?;
    let filename = crate::device::file_name(book);
    let metadata = metadata_paths(book)
        .iter()
        .find_map(|path| {
            let data = book_data.read(path, 8 * 1024 * 1024).ok()?;
            lua::eval(&data).ok()
        })
        .unwrap_or_default();
    let props = metadata
        .get("doc_props")
        .or_else(|| metadata.get("docprops"));
    let progress = metadata
        .get("percent_finished")
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite())
        .map(|value| (value.clamp(0.0, 1.0) * 100.0).round() as u8);
    let title = props
        .and_then(|m| m.get("title"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| filename.rsplit_once('.').map_or(filename, |(stem, _)| stem))
        .into();
    let author = props
        .and_then(|m| m.get("authors"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let cover = if with_cover {
        metadata_paths(book)
            .iter()
            .filter_map(|path| path.rsplit_once('/').map(|(folder, _)| folder))
            .find_map(|folder| {
                ["jpg", "png", "jpeg"].iter().find_map(|ext| {
                    let data = book_data
                        .read(&format!("{folder}/cover.{ext}"), 4 * 1024 * 1024)
                        .ok()?;
                    crate::picture(&data, 140, 180).ok()
                })
            })
    } else {
        None
    };
    Some(Reading {
        title,
        author,
        progress,
        cover,
    })
}

pub fn collect(
    usb: Option<&Usb>,
    wifi: Option<&Ssh>,
    transport: Option<&dyn DeviceTransport>,
    simulator: bool,
) -> Status {
    let mut status = Status {
        usb: usb.is_some(),
        ..Default::default()
    };
    if let Some(usb) = usb {
        status.total = usb.size;
        status.free = usb.free;
        status.serial = usb.serial.clone();
    }
    if let Some(device) = transport {
        let version = device
            .read("system/version.txt", 64 * 1024)
            .ok()
            .map(|data| String::from_utf8_lossy(&data).into_owned());
        if let Some(version) = version {
            status.firmware = firmware(&version);
            if status.serial.is_none() {
                status.serial = serial(&version);
            }
        }
        status.koreader = device
            .read("koreader/git-rev", 1024)
            .ok()
            .and_then(|data| value(&String::from_utf8_lossy(&data)));
        // JAILBROKEN.txt lo crean algunos métodos, no todos (WinterBreak puede no dejarlo).
        // KOReader o sus scriptlets en la partición de usuario solo funcionan con jailbreak.
        // Sin indicios queda en None (desconocido); SSH lo confirma abajo.
        if ["JAILBROKEN.txt", "koreader/reader.lua", "documents/KOReader.sh"]
            .iter()
            .any(|p| device.size(p).is_ok())
        {
            status.jailbreak = Some(true);
        }
        status.reading = current(device, true);
    }
    if simulator {
        status.ssh = true;
        status.serial = Some("G000K9DEMO000000".into());
        status.battery = Some(78);
        status.total = Some(3_435_973_836);
        status.free = Some(2_201_170_739);
        status.wifi = Some("Conectado".into());
        status.ip = Some("192.168.1.42".into());
        status.uptime = Some("6 h 24 min".into());
        status.running = Some(true);
        status.autostart = transport.map(|d| d.size("NO_KOREADER_AUTOSTART").is_err());
        status.amazon_blocks = transport
            .and_then(|d| d.read(".km-sim-amazon", 30).ok())
            .and_then(|data| String::from_utf8_lossy(&data).parse().ok())
            .or(Some(12));
    }
    if let Some(ssh) = wifi {
        let command = r#"field() { printf '%s\t' "$1"; shift; "$@" 2>/dev/null | head -n 1; printf '\n'; }
            field serial cat /proc/usid
            field firmware cat /etc/prettyversion.txt
            field koreader cat /mnt/us/koreader/git-rev
            field process pidof luajit
            field uptime cat /proc/uptime
            field battery sh -c 'v=$(gasgauge-info -c 2>/dev/null); case "$v" in *[0-9]*) echo "$v";; *) lipc-get-prop com.lab126.powerd battLevel;; esac'
            field wifi lipc-get-prop com.lab126.wifid cmState
            field temp lipc-get-prop com.lab126.powerd battTemperature
            field disk sh -c 'df -k /mnt/us | tail -n 1'
            field amazon awk '/^# BEGIN amazon-block/{f=1; next} /^# END amazon-block/{f=0} f && NF>1 && $1 !~ /^#/{for(i=2;i<=NF && $i !~ /^#/;i++) a[$i]=1} END{for(i in a) n++; print n+0}' /etc/hosts
            field jailbreak sh -c 'if [ -f /etc/uks/pubdevkey01.pem ] || [ -d /var/local/kmc ] || [ -d /var/local/mkk ]; then echo yes; else echo no; fi'
            field autostart sh -c 'if [ -f /etc/upstart/koreader_autostart.conf ] && [ ! -e /mnt/us/NO_KOREADER_AUTOSTART ]; then echo yes; else echo no; fi'
        "#;
        if let Ok(bytes) = ssh.exec(command, 16 * 1024, 5) {
            status.ssh = true;
            status.ip = Some(ssh.ip.to_string());
            for line in String::from_utf8_lossy(&bytes).lines() {
                let Some((key, raw)) = line.split_once('\t') else {
                    continue;
                };
                let val = raw.trim();
                match key {
                    "serial" => status.serial = serial(val).or(status.serial),
                    "firmware" => status.firmware = firmware(val).or(status.firmware),
                    "koreader" => status.koreader = value(val).or(status.koreader),
                    "process" => {
                        status.running = Some(
                            val.split_whitespace()
                                .any(|part| part.parse::<u32>().is_ok()),
                        )
                    }
                    "uptime" => status.uptime = parse_uptime(val),
                    "battery" => {
                        status.battery = val
                            .split(|c: char| !c.is_ascii_digit())
                            .find_map(|part| part.parse::<u8>().ok().filter(|n| *n <= 100))
                    }
                    "wifi" => {
                        status.wifi = value(val).map(|s| match s.to_lowercase().as_str() {
                            "connected" | "ready" | "online" => "Conectado".into(),
                            "disconnected" | "offline" => "Desconectado".into(),
                            _ => s,
                        })
                    }
                    "temp" => {
                        status.temperature = val
                            .parse::<f32>()
                            .ok()
                            .filter(|value| value.abs() < 100.0)
                            .map(|v| format!("{v} °C").replace('.', ","))
                    }
                    "disk" => {
                        let columns: Vec<_> = val.split_whitespace().collect();
                        status.total = columns
                            .get(1)
                            .and_then(|x| x.parse::<u64>().ok())
                            .map(|n| n * 1024)
                            .or(status.total);
                        status.free = columns
                            .get(3)
                            .and_then(|x| x.parse::<u64>().ok())
                            .map(|n| n * 1024)
                            .or(status.free);
                    }
                    "amazon" => status.amazon_blocks = val.parse().ok(),
                    "autostart" => status.autostart = Some(val == "yes"),
                    "jailbreak" => status.jailbreak = Some(val == "yes"),
                    _ => {}
                }
            }
        }
    }
    if let Some(model) = status.serial.as_deref().and_then(Model::from_serial) {
        status.model = Some(model.name);
        status.code = Some(model.code);
    }
    status
}
