use crate::messages::Code;
use crate::{fail, Result};
use russh::{
    client,
    keys::{load_secret_key, HashAlg, PrivateKeyWithHashAlg, PublicKey},
    ChannelMsg,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

pub const USER: &str = "/mnt/us";
const PORT: u16 = 2222;
const MAX_FILE: u64 = 512 * 1024 * 1024;
const KEY: &str = "kindle_ed25519";

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Device,
    Simulator,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub directory: bool,
}

pub fn clean(path: &str) -> Result<&str> {
    if path.len() > 4096
        || path.starts_with('/')
        || path.contains('\\')
        || path.chars().any(char::is_control)
        || (!path.is_empty()
            && path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == ".." || p.contains(':')))
    {
        return Err(fail(Code::InvalidPathComponent));
    }
    Ok(path)
}

pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn remote(path: &str) -> Result<String> {
    Ok(quote(&format!("{USER}/{}", clean(path)?)))
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn copy_stream(
    input: &mut dyn Read,
    output: &mut dyn Write,
    tick: &mut dyn FnMut(u64) -> Result<()>,
) -> Result<u64> {
    let mut buf = vec![0; 128 * 1024];
    let mut total = 0;
    loop {
        tick(total)?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(total);
        }
        output.write_all(&buf[..n])?;
        total += n as u64;
    }
}

pub trait DeviceTransport: Send + Sync {
    fn list(&self, path: &str) -> Result<Vec<Item>>;
    fn size(&self, path: &str) -> Result<u64>;
    fn mkdir(&self, path: &str) -> Result<()>;
    fn rename(&self, from: &str, to: &str) -> Result<()>;
    fn remove_file(&self, path: &str) -> Result<()>;
    fn remove_dir(&self, path: &str) -> Result<()>;
    fn read_at(&self, path: &str, offset: u64, buffer: &mut [u8]) -> Result<usize>;
    fn read_into(
        &self,
        path: &str,
        out: &mut dyn Write,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<u64>;
    fn write_from(
        &self,
        path: &str,
        source: &mut dyn Read,
        size: u64,
        replace: bool,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<()>;

    fn read(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let size = self.size(path)?;
        if size > limit || size > MAX_FILE {
            return Err(fail(Code::FileTooLarge));
        }
        let mut bytes = Vec::new();
        self.read_into(path, &mut bytes, &mut |n| {
            if n > limit {
                Err(fail(Code::FileGrewDuringRead))
            } else {
                Ok(())
            }
        })?;
        Ok(bytes)
    }

    fn write(&self, path: &str, bytes: &[u8], replace: bool) -> Result<()> {
        self.write_from(
            path,
            &mut &bytes[..],
            bytes.len() as u64,
            replace,
            &mut |_| Ok(()),
        )
    }
}

#[derive(Default)]
pub struct Local {
    pub root: PathBuf,
    #[cfg(target_os = "linux")]
    pub _mount: Option<fs::File>,
}

impl Local {
    pub fn path(&self, rel: &str) -> Result<PathBuf> {
        let mut path = self.root.clone();
        for component in clean(rel)?.split('/').filter(|s| !s.is_empty()) {
            path.push(component);
            if let Ok(metadata) = fs::symlink_metadata(&path) {
                if link(&metadata) {
                    return Err(fail(Code::DeviceLinkUnsupported));
                }
            }
        }
        Ok(path)
    }
}

pub fn link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.is_symlink()
}

impl DeviceTransport for Local {
    fn list(&self, path: &str) -> Result<Vec<Item>> {
        let mut items = Vec::new();
        for entry in fs::read_dir(self.path(path)?)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            };
            if clean(&path).is_err() {
                continue;
            }
            let m = fs::symlink_metadata(entry.path())?;
            if !link(&m) {
                items.push(Item {
                    path,
                    name,
                    size: m.len(),
                    directory: m.is_dir(),
                });
            }
        }
        Ok(items)
    }

    fn size(&self, path: &str) -> Result<u64> {
        Ok(fs::metadata(self.path(path)?)?.len())
    }
    fn mkdir(&self, path: &str) -> Result<()> {
        Ok(fs::create_dir_all(self.path(path)?)?)
    }
    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let to = self.path(to)?;
        if to.exists() {
            return Err(fail(Code::ItemAlreadyExists));
        }
        Ok(fs::rename(self.path(from)?, to)?)
    }
    fn remove_file(&self, path: &str) -> Result<()> {
        Ok(fs::remove_file(self.path(path)?)?)
    }
    fn remove_dir(&self, path: &str) -> Result<()> {
        Ok(fs::remove_dir(self.path(path)?)?)
    }
    fn read_at(&self, path: &str, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        let mut file = fs::File::open(self.path(path)?)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut filled = 0;
        while filled < buffer.len() {
            let count = file.read(&mut buffer[filled..])?;
            if count == 0 {
                break;
            }
            filled += count;
        }
        Ok(filled)
    }
    fn read_into(
        &self,
        path: &str,
        out: &mut dyn Write,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<u64> {
        copy_stream(&mut fs::File::open(self.path(path)?)?, out, tick)
    }
    fn write_from(
        &self,
        path: &str,
        source: &mut dyn Read,
        size: u64,
        replace: bool,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<()> {
        let to = self.path(path)?;
        let parent = to
            .parent()
            .ok_or_else(|| fail(Code::InvalidDestinationFolder))?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        if copy_stream(source, &mut file, tick)? != size {
            return Err(fail(Code::FileSizeChanged));
        }
        file.as_file().sync_all()?;
        tick(size)?;
        if replace {
            file.persist(&to).map_err(|e| e.error)?;
        } else {
            file.persist_noclobber(&to).map_err(|e| e.error)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Usb {
    pub root: PathBuf,
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    pub mount_id: String,
    pub size: Option<u64>,
    pub free: Option<u64>,
    pub serial: Option<String>,
}

impl Usb {
    pub fn local(&self) -> Result<Local> {
        #[cfg(target_os = "linux")]
        {
            crate::linux::open_mount(self).ok_or_else(|| fail(Code::UsbNotFound))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Local { root: self.root.clone() })
        }
    }
}

pub fn required_command(name: &str, missing: Code) -> Result<Command> {
    #[cfg(target_os = "linux")]
    return crate::linux::binary(name).map(Command::new).ok_or_else(|| fail(missing));
    #[cfg(not(target_os = "linux"))]
    {
        let _ = missing;
        Ok(system_command(name))
    }
}

pub fn system_command(name: &str) -> Command {
    #[cfg(windows)]
    let name = match name {
        "powershell.exe" => system32("WindowsPowerShell/v1.0/powershell.exe"),
        "curl" => system32("curl.exe"),
        "ssh-keygen" => system32("OpenSSH/ssh-keygen.exe"),
        other => PathBuf::from(other),
    };
    let mut command = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
}

#[cfg(windows)]
fn system32(relative: &str) -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows"))
        .join("System32")
        .join(relative)
}

#[cfg(target_os = "linux")]
pub use crate::linux::find_usb;

#[cfg(not(target_os = "linux"))]
pub fn find_usb() -> Option<Usb> {
    let script = r#"
        $ErrorActionPreference = 'Stop'
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $vendor = @(Get-CimInstance Win32_PnPEntity -Filter "PNPDeviceID LIKE 'USB%VID_1949%PID_0004%'")
        if (!$vendor.Count) { exit }
        foreach ($disk in Get-CimInstance Win32_DiskDrive -Filter "InterfaceType='USB'") {
          if ($disk.PNPDeviceID -notmatch 'VEN_KINDLE|VEN_AMAZON|VID_1949') { continue }
          foreach ($partition in Get-CimAssociatedInstance -InputObject $disk -ResultClassName Win32_DiskPartition) {
            foreach ($volume in Get-CimAssociatedInstance -InputObject $partition -ResultClassName Win32_LogicalDisk) {
              if ($volume.VolumeName -ne 'Kindle' -or $volume.FileSystem -ne 'FAT32') { continue }
              $serial = @($disk.SerialNumber; ($disk.PNPDeviceID -split '\\')[-1]; ($vendor | ForEach-Object { ($_.PNPDeviceID -split '\\')[-1] })) |
                Where-Object { $_ -and $_.Trim() -match '^[A-Z0-9]{16}(&\d+)?$' } | Select-Object -First 1
              if ($serial) { $serial = ($serial.Trim() -split '&')[0] }
              @{root=($volume.DeviceID + '\'); size=$volume.Size; free=$volume.FreeSpace; serial=$serial} | ConvertTo-Json -Compress
              exit
            }
          }
        }
    "#;
    let output = system_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .ok()?;
    let mut value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    for key in ["size", "free"] {
        if let Some(number) = value[key].as_str().and_then(|s| s.parse::<u64>().ok()) {
            value[key] = number.into();
        }
    }
    serde_json::from_value(value).ok()
}

pub fn key_path() -> Result<PathBuf> {
    Ok(std::env::home_dir()
        .ok_or_else(|| fail(Code::HomeMissing))?
        .join(".ssh")
        .join(KEY))
}

pub fn install_key(device: &dyn DeviceTransport, key: &Path) -> Result<()> {
    let folder = key.parent().ok_or_else(|| fail(Code::InvalidKeyFolder))?;
    fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if key.is_symlink() || folder.is_symlink() {
            return Err(fail(Code::InvalidKeyFolder));
        }
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        if key.is_file() {
            fs::set_permissions(key, fs::Permissions::from_mode(0o600))?;
        }
    }
    if !key.is_file() {
        let output = required_command("ssh-keygen", Code::KeygenMissing)?
            .args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                "Kindle Manager",
                "-f",
            ])
            .arg(key)
            .output()?;
        if !output.status.success() {
            return Err(fail(Code::SshKeyCreationFailed));
        }
    }
    let mut command = required_command("ssh-keygen", Code::KeygenMissing)?;
    let output = command.args(["-y", "-P", "", "-f"]).arg(key).output()?;
    if !output.status.success() {
        return Err(fail(Code::SshExistingKeyUnreadable));
    }
    let public = std::str::from_utf8(&output.stdout)?.trim();
    let mut fields = public.split_whitespace();
    if fields.next() != Some("ssh-ed25519") {
        return Err(fail(Code::SshKeyTypeInvalid));
    }
    let fingerprint = fields
        .next()
        .ok_or_else(|| fail(Code::SshPublicKeyInvalid))?;
    let folder = "koreader/settings/SSH";
    let path = format!("{folder}/authorized_keys");
    device.mkdir(folder)?;
    let files = device.list(folder)?;
    let mut keys = if files.iter().any(|entry| entry.path == path) {
        String::from_utf8(device.read(&path, 1024 * 1024)?)?.replace('\r', "")
    } else {
        String::new()
    };
    if !keys
        .lines()
        .any(|line| line.split_whitespace().any(|word| word == fingerprint))
    {
        if !keys.is_empty() && !keys.ends_with('\n') {
            keys.push('\n');
        }
        keys.push_str(public);
        keys.push('\n');
        device.write(&path, keys.as_bytes(), true)?;
    }
    Ok(())
}

struct Pin {
    expected: Option<String>,
    observed: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Pin {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        public: &PublicKey,
    ) -> std::result::Result<bool, Self::Error> {
        let found = public.fingerprint(HashAlg::Sha256).to_string();
        let accepted = self.expected.as_ref().is_none_or(|value| value == &found);
        *self.observed.lock().unwrap() = Some(found);
        Ok(accepted)
    }
}

type Session = client::Handle<Pin>;

pub struct Ssh {
    pub ip: Ipv4Addr,
    handle: Session,
    runtime: Arc<tokio::runtime::Runtime>,
}

impl Ssh {
    pub fn connect(
        ip: Ipv4Addr,
        key: &Path,
        pin: &Path,
        runtime: Arc<tokio::runtime::Runtime>,
    ) -> Result<Self> {
        let expected = fs::read_to_string(pin)
            .ok()
            .map(|value| value.trim().to_owned());
        let observed = Arc::new(Mutex::new(None));
        let handler = Pin {
            expected: expected.clone(),
            observed: observed.clone(),
        };
        let private = Arc::new(load_secret_key(key, None).map_err(|_| {
            fail(Code::SshPrivateKeyUnreadable)
        })?);
        let handle = runtime
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(3), async {
                    let config = Arc::new(client::Config {
                        keepalive_interval: Some(Duration::from_secs(8)),
                        keepalive_max: 2,
                        ..Default::default()
                    });
                    let mut handle = client::connect(config, (ip, PORT), handler)
                        .await
                        .map_err(|_| fail(Code::SshConnectionFailed))?;
                    if !handle
                        .authenticate_publickey("root", PrivateKeyWithHashAlg::new(private, None))
                        .await?
                        .success()
                    {
                        return Err(fail(Code::SshKeyRejected));
                    }
                    Ok::<_, Box<dyn std::error::Error + Send + Sync>>(handle)
                })
                .await
            })
            .map_err(|_| fail(Code::SshTimeout))??;
        let ssh = Self {
            ip,
            handle,
            runtime,
        };
        if expected.is_none() {
            let identity = ssh.exec("test -d /mnt/us/koreader && cat /proc/usid", 100, 3)?;
            let usid = String::from_utf8_lossy(&identity).trim().to_owned();
            if Model::from_serial(&usid).is_none() {
                return Err(fail(Code::SshServerUnrecognized));
            }
            // Primer emparejamiento: la serie que da el Kindle por SSH debe coincidir con la
            // que se leyó por USB al instalar la clave. Así otro equipo de la red no puede
            // hacerse pasar por el Kindle respondiendo con una serie inventada.
            if let Ok(paired) = fs::read_to_string(pin.with_file_name("kindle-serial")) {
                if normalize_serial(&paired) != normalize_serial(&usid) {
                    return Err(fail(Code::SshWrongDevice));
                }
            }
            let fingerprint = observed
                .lock()
                .unwrap()
                .take()
                .ok_or_else(|| fail(Code::SshIdentityMissing))?;
            let mut file = tempfile::NamedTempFile::new_in(pin.parent().unwrap())?;
            file.write_all(fingerprint.as_bytes())?;
            if file.persist_noclobber(pin).is_err()
                && fs::read_to_string(pin).ok().as_deref() != Some(fingerprint.as_str())
            {
                return Err(fail(Code::SshIdentityChanged));
            }
        }
        Ok(ssh)
    }

    pub fn connected(&self) -> bool {
        !self.handle.is_closed()
    }

    pub fn exec(&self, script: &str, limit: usize, timeout: u64) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.receive(
            script,
            &mut out,
            &mut |total| {
                if total > limit as u64 {
                    Err(fail(Code::DeviceResponseTooLarge))
                } else {
                    Ok(())
                }
            },
            timeout,
        )?;
        Ok(out)
    }

    fn receive(
        &self,
        command: &str,
        out: &mut dyn Write,
        tick: &mut dyn FnMut(u64) -> Result<()>,
        timeout: u64,
    ) -> Result<u64> {
        self.runtime.block_on(async {
            let delay = Duration::from_secs(timeout);
            let mut channel =
                tokio::time::timeout(delay, self.handle.channel_open_session()).await??;
            let result = async {
                channel.exec(true, command).await?;
                let mut total = 0;
                let mut status = None;
                while let Some(message) = tokio::time::timeout(delay, channel.wait()).await? {
                    match message {
                        ChannelMsg::Data { data } => {
                            total += data.len() as u64;
                            tick(total)?;
                            out.write_all(&data)?;
                        }
                        ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                        ChannelMsg::Failure => {
                            return Err(fail(Code::DeviceOperationRejected))
                        }
                        _ => {}
                    }
                }
                if status != Some(0) {
                    return Err(fail(Code::DeviceOperationFailed));
                }
                Ok(total)
            }
            .await;
            let _ = channel.close().await;
            result
        })
    }

    fn send(
        &self,
        command: &str,
        input: &mut dyn Read,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<u64> {
        self.runtime.block_on(async {
            let timeout = Duration::from_secs(15);
            let mut channel =
                tokio::time::timeout(timeout, self.handle.channel_open_session()).await??;
            let result = async {
                channel.exec(true, command).await?;
                let mut buf = vec![0; 32 * 1024];
                let mut total = 0;
                loop {
                    tick(total)?;
                    let n = input.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    tokio::time::timeout(timeout, channel.data_bytes(buf[..n].to_vec())).await??;
                    total += n as u64;
                }
                channel.eof().await?;
                let mut status = None;
                while let Some(message) = tokio::time::timeout(timeout, channel.wait()).await? {
                    if let ChannelMsg::ExitStatus { exit_status } = message {
                        status = Some(exit_status);
                    }
                }
                if status != Some(0) {
                    return Err(fail(Code::DeviceWriteFailed));
                }
                Ok(total)
            }
            .await;
            let _ = channel.close().await;
            result
        })
    }
}

impl DeviceTransport for Ssh {
    fn list(&self, path: &str) -> Result<Vec<Item>> {
        let command = format!(
            r#"d={}; test -d "$d" || exit 1
          for p in "$d"/* "$d"/.[!.]* "$d"/..?*; do
            [ -L "$p" ] && continue
            if [ -d "$p" ]; then type=d; size=0
            elif [ -f "$p" ]; then type=f; size=$(stat -c %s "$p") || exit 1
            else continue; fi
            printf '%s\0%s\0%s\0' "$type" "$size" "$p"
          done
          exit 0"#,
            remote(path)?
        );
        let data = self.exec(&command, 12 * 1024 * 1024, 12)?;
        let prefix = format!("{USER}/");
        let fields = data.split(|byte| *byte == 0).collect::<Vec<_>>();
        let mut items = Vec::new();
        for chunk in fields.chunks_exact(3) {
            let Ok(path) = std::str::from_utf8(chunk[2]) else {
                continue;
            };
            let Some(path) = path.strip_prefix(&prefix) else {
                continue;
            };
            if clean(path).is_err() {
                continue;
            }
            items.push(Item {
                path: path.into(),
                name: file_name(path).into(),
                size: String::from_utf8_lossy(chunk[1]).parse().unwrap_or(0),
                directory: chunk[0] == b"d",
            });
        }
        Ok(items)
    }
    fn size(&self, path: &str) -> Result<u64> {
        let data = self.exec(
            &format!("p={}; test ! -L \"$p\" && stat -c %s \"$p\"", remote(path)?),
            80,
            5,
        )?;
        Ok(std::str::from_utf8(&data)?.trim().parse()?)
    }
    fn mkdir(&self, path: &str) -> Result<()> {
        self.exec(&format!("mkdir -p {}", remote(path)?), 100, 5)
            .map(|_| ())
    }
    fn rename(&self, from: &str, to: &str) -> Result<()> {
        self.exec(
            &format!(
                "p={}; test ! -e \"$p\" && test ! -L \"$p\" && mv {} \"$p\"",
                remote(to)?,
                remote(from)?
            ),
            100,
            5,
        )
        .map(|_| ())
    }
    fn remove_file(&self, path: &str) -> Result<()> {
        self.exec(&format!("rm {}", remote(path)?), 100, 5)
            .map(|_| ())
    }
    fn remove_dir(&self, path: &str) -> Result<()> {
        self.exec(&format!("rmdir {}", remote(path)?), 100, 5)
            .map(|_| ())
    }
    fn read_at(&self, path: &str, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        const BLOCK: usize = 4096;
        if buffer.is_empty() {
            return Ok(0);
        }
        let skip = offset / BLOCK as u64;
        let prefix = (offset % BLOCK as u64) as usize;
        let count = (prefix + buffer.len()).div_ceil(BLOCK);
        let bytes = self.exec(
            &format!(
                "p={}; test ! -L \"$p\" && dd if=\"$p\" bs={BLOCK} skip={skip} count={count} 2>/dev/null",
                remote(path)?
            ),
            count * BLOCK,
            8,
        )?;
        let available = bytes.get(prefix..).unwrap_or_default();
        let length = available.len().min(buffer.len());
        buffer[..length].copy_from_slice(&available[..length]);
        Ok(length)
    }
    fn read_into(
        &self,
        path: &str,
        out: &mut dyn Write,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<u64> {
        self.receive(
            &format!("p={}; test ! -L \"$p\" && cat \"$p\"", remote(path)?),
            out,
            tick,
            15,
        )
    }
    fn write_from(
        &self,
        path: &str,
        source: &mut dyn Read,
        size: u64,
        replace: bool,
        tick: &mut dyn FnMut(u64) -> Result<()>,
    ) -> Result<()> {
        let name = file_name(path);
        let temp = format!(
            "{}.km-{}.part",
            &path[..path.len() - name.len()],
            uuid::Uuid::new_v4().simple()
        );
        let command = format!("p={}; (set -C; cat > \"$p\")", remote(&temp)?);
        let result = (|| {
            if self.send(&command, source, tick)? != size || self.size(&temp)? != size {
                return Err(fail(Code::DeviceSizeMismatch));
            }
            tick(size)?;
            let destination = remote(path)?;
            if replace {
                self.exec(
                    &format!(
                        "test ! -L {destination} && mv {} {destination}",
                        remote(&temp)?
                    ),
                    100,
                    5,
                )?;
            } else {
                self.rename(&temp, path)?;
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = self.remove_file(&temp);
        }
        result
    }
}

pub fn candidates() -> Vec<Ipv4Addr> {
    let Some(local) = UdpSocket::bind("0.0.0.0:0").ok().and_then(|s| {
        s.connect("1.1.1.1:53").ok()?;
        match s.local_addr().ok()? {
            SocketAddr::V4(addr) => Some(*addr.ip()),
            _ => None,
        }
    }) else {
        return Vec::new();
    };
    let [a, b, c, _] = local.octets();
    if !local.is_private() && !local.is_link_local() {
        return Vec::new();
    }
    let ips = (1..=254)
        .map(|d| Ipv4Addr::new(a, b, c, d))
        .filter(|ip| *ip != local)
        .collect::<Vec<_>>();
    std::thread::scope(|scope| {
        ips.chunks(8)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .copied()
                        .filter(|ip| {
                            TcpStream::connect_timeout(
                                &SocketAddr::from((*ip, PORT)),
                                Duration::from_millis(125),
                            )
                            .is_ok()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|thread| thread.join().ok())
            .flatten()
            .collect()
    })
}

pub struct Model {
    pub name: &'static str,
    pub code: String,
}

impl Model {
    pub fn from_serial(serial: &str) -> Option<Self> {
        let serial = serial.to_ascii_uppercase();
        if serial.len() != 16 || !serial.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let code = if serial.starts_with(['B', '9']) {
            serial.get(2..4)?
        } else {
            serial.get(3..6)?
        };
        let name = match code {
            "0DU" | "0K9" | "0KA" => "kindle_basic_8",
            "0G1" | "0G2" | "0G4" | "0G5" | "0G6" | "0G7" | "0KB" | "0KC" | "0KD" | "0KE"
            | "0KF" | "0KG" | "0LK" | "0LL" => "kindle_paperwhite_7",
            "0GC" | "0GD" | "0GR" | "0GS" | "0GT" | "0GU" => "kindle_oasis_8",
            "0LM" | "0LN" | "0LP" | "0LQ" | "0P1" | "0P2" | "0P6" | "0P7" | "0P8" | "0S1"
            | "0S2" | "0S3" | "0S4" | "0S7" | "0SA" => "kindle_oasis_9",
            "0PP" | "0T1" | "0T2" | "0T3" | "0T4" | "0T5" | "0T6" | "0TJ" | "0TK" | "0TL"
            | "0TM" | "0TN" | "102" | "103" | "16Q" | "16R" | "16S" | "16T" | "16U" | "16V" => {
                "kindle_paperwhite_10"
            }
            "10L" | "0WF" | "0WG" | "0WH" | "0WJ" | "0VB" => "kindle_basic_10",
            "11L" | "0WQ" | "0WP" | "0WN" | "0WM" | "0WL" => "kindle_oasis_10",
            "1Q0" | "1PX" | "1VD" | "21A" | "2BJ" | "2DK" => "kindle_paperwhite_11",
            "1LG" | "219" | "2BH" => "kindle_paperwhite_signature_11",
            "22D" | "25T" | "23A" | "2AQ" | "2AP" | "1XH" | "22C" => {
                "kindle_basic_11"
            }
            "27J" | "2BL" | "263" | "227" | "2BM" | "23L" | "23M" | "270" => "Kindle Scribe",
            "33W" | "33X" | "346" | "349" | "3H3" | "3H5" | "3H8" | "3HA" | "3J5" | "3JS" => {
                "kindle_paperwhite_12"
            }
            "A89" | "3L2" | "3L3" | "3L4" | "3L5" | "3L6" | "3KM" => "Kindle Basic (2024)",
            "3H2" | "3H4" | "3H7" | "3H9" | "3JT" | "3J6" | "455" | "456" | "4EP" | "34X"
            | "3HB" | "5R6" | "5R7" | "5R8" | "5R9" | "5RA" | "5RB" | "65R" | "65S" | "65T" => {
                "Kindle Colorsoft"
            }
            "3V0" | "3V1" | "3X5" | "3UV" | "3X4" | "3X3" | "41E" | "410" | "4PG" | "4PE"
            | "4PL" | "4F8" | "4FA" | "454" => "Kindle Scribe",
            "4VX" | "4PF" | "4PH" | "4F9" | "4FB" | "46P" => "Kindle Scribe Colorsoft",
            "02" | "03" => "Kindle 2",
            "04" | "05" | "09" => "Kindle DX",
            "06" | "08" | "0A" => "Kindle Keyboard",
            "0E" | "23" => "kindle_4",
            "0F" | "10" | "11" | "12" => "Kindle Touch",
            "24" | "1B" | "1C" | "1D" | "1F" | "20" => "Kindle Paperwhite",
            "D4" | "5A" | "D5" | "D6" | "D7" | "D8" | "F2" | "17" | "60" | "F4" | "F9" | "62"
            | "61" | "5F" => "Kindle Paperwhite 2",
            "C6" | "DD" => "kindle_basic_7",
            "13" | "54" | "2A" | "4F" | "52" | "53" => "Kindle Voyage",
            _ => "kindle_unknown",
        };
        Some(Self {
            name,
            code: code.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn key_installation() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        assert!(key_path()?.ends_with(".ssh/kindle_ed25519"));
        assert!(required_command("km-no-such-command", Code::KeygenMissing).is_err());
        let home = tempfile::tempdir()?;
        let root = tempfile::tempdir()?;
        let device = crate::device::Local {
            root: root.path().to_owned(),
            ..Default::default()
        };
        let folder = home.path().join(".ssh");
        let key = folder.join("kindle_ed25519");
        crate::device::install_key(&device, &key)?;
        crate::device::install_key(&device, &key)?;
        assert_eq!(folder.metadata()?.permissions().mode() & 0o777, 0o700);
        assert_eq!(key.metadata()?.permissions().mode() & 0o777, 0o600);
        let auth = fs::read_to_string(root.path().join("koreader/settings/SSH/authorized_keys"))?;
        assert_eq!(auth.lines().count(), 1);
        assert!(auth.starts_with("ssh-ed25519 "));
        Ok(())
    }

    #[test]
    fn model_codes() {
        let kt3 = Model::from_serial("G000K9DEMO000000").unwrap();
        assert_eq!(kt3.code, "0K9");
        assert_eq!(kt3.name, "kindle_basic_8");
        assert_eq!(
            Model::from_serial("B006987654321ABC").unwrap().name,
            "Kindle Keyboard"
        );
        assert!(Model::from_serial("G000K9…").is_none());
    }
}

fn normalize_serial(value: &str) -> String {
    value.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_uppercase()
}
