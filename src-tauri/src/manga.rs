use crate::jobs::{JobLabel, Progress};
use crate::messages::{Code, Failure};
use crate::{
    background,
    device::{file_name, link, system_command, Mode},
    fail,
    jobs::Work,
    library::{component, ext, image, natural, protected},
    picture, App, Result, Shared,
};
use image::{
    codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, GrayImage, ImageReader,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const PAGE_LIMIT: u64 = 32 * 1024 * 1024;
const MAX_PAGES: usize = 8_000;
const METADATA: &str = "return { inverse_reading_order = true, kopt_trim_page = 1, zoom_mode = \"content\", kopt_page_scroll = 0 }\n";

#[derive(Clone, Copy, Deserialize)]
pub struct Options {
    split: bool,
    trim: bool,
}

#[derive(Serialize)]
pub struct Sample {
    before: String,
    after: Vec<String>,
}

enum Source {
    Directory(Vec<PathBuf>),
    Cbz(ZipArchive<File>, Vec<usize>),
    Mobi(File, Vec<(u64, u64)>),
    Cbr(PathBuf, PathBuf, Vec<String>),
}

fn names(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut pending = vec![folder.to_path_buf()];
    let mut files = Vec::new();
    while let Some(folder) = pending.pop() {
        for item in fs::read_dir(folder)? {
            let item = item?;
            let path = item.path();
            let meta = fs::symlink_metadata(&path)?;
            if link(&meta) {
                continue;
            }
            if meta.is_dir() {
                pending.push(path);
            } else if path
                .to_str()
                .is_some_and(|s| image(s) && !file_name(&s.replace('\\', "/")).starts_with('.'))
            {
                files.push(path);
            }
            if files.len() > MAX_PAGES {
                return Err(fail(Code::MangaTooManyPages));
            }
        }
    }
    files.sort_by(|a, b| natural(&a.to_string_lossy(), &b.to_string_lossy()));
    Ok(files)
}

fn u16be(data: &[u8], offset: usize) -> Option<usize> {
    Some(u16::from_be_bytes(data.get(offset..offset.checked_add(2)?)?.try_into().ok()?) as usize)
}
fn u32be(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(data.get(offset..offset.checked_add(4)?)?.try_into().ok()?) as usize)
}

struct MobiIndex {
    offsets: Vec<usize>,
    first: usize,
    thumbnail: Option<usize>,
    cover: Option<usize>,
}

fn mobi_index<S: Read + Seek>(source: &mut S) -> Result<MobiIndex> {
    let invalid = || fail(Code::MobiImageIndexInvalid);
    let length = usize::try_from(source.seek(SeekFrom::End(0))?)?;
    source.seek(SeekFrom::Start(0))?;
    let mut pdb = [0; 78];
    source.read_exact(&mut pdb).map_err(|_| invalid())?;
    let n = u16be(&pdb, 76).filter(|n| *n > 1).ok_or_else(invalid)?;
    let mut index = vec![0; n * 8];
    source.read_exact(&mut index).map_err(|_| invalid())?;
    let mut offsets = (0..n)
        .filter_map(|i| u32be(&index, i * 8))
        .collect::<Vec<_>>();
    if offsets.len() != n
        || offsets[0] < 78 + index.len()
        || offsets[n - 1] >= length
        || offsets.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(invalid());
    }
    offsets.push(length);
    let mut header = vec![0; (offsets[1] - offsets[0]).min(1024 * 1024)];
    source.seek(SeekFrom::Start(offsets[0] as u64))?;
    source.read_exact(&mut header)?;
    if header.get(16..20) != Some(b"MOBI") {
        return Err(invalid());
    }
    if u16be(&header, 12) != Some(0) {
        return Err(fail(Code::MobiProtected));
    }
    let first = u32be(&header, 108)
        .filter(|first| (1..n).contains(first))
        .ok_or_else(invalid)?;
    let mut thumbnail = None;
    let mut cover = None;
    if u32be(&header, 128).unwrap_or(0) & 0x40 != 0 {
        let exth = u32be(&header, 20)
            .and_then(|n| n.checked_add(16))
            .filter(|n| *n <= header.len().saturating_sub(12))
            .ok_or_else(invalid)?;
        if header.get(exth..exth + 4) == Some(b"EXTH") {
            let end = u32be(&header, exth + 4)
                .and_then(|n| n.checked_add(exth))
                .filter(|n| *n <= header.len() && *n >= exth + 12)
                .ok_or_else(invalid)?;
            let count = u32be(&header, exth + 8).ok_or_else(invalid)?;
            let mut cursor = exth + 12;
            for _ in 0..count {
                if cursor > end.saturating_sub(8) {
                    return Err(invalid());
                }
                let entry_size = u32be(&header, cursor + 4)
                    .filter(|n| *n >= 8 && *n <= end - cursor)
                    .ok_or_else(invalid)?;
                if entry_size >= 12 {
                    let record = u32be(&header, cursor + 8)
                        .and_then(|offset| first.checked_add(offset))
                        .filter(|record| *record < n);
                    match u32be(&header, cursor) {
                        Some(201) => cover = record,
                        Some(202) => thumbnail = record,
                        _ => {}
                    }
                }
                cursor += entry_size;
            }
        }
    }
    Ok(MobiIndex {
        offsets,
        first,
        thumbnail,
        cover,
    })
}

fn mobi_records<S: Read + Seek>(source: &mut S) -> Result<Vec<(u64, u64)>> {
    let index = mobi_index(source)?;
    let offsets = index.offsets;
    let mut images = Vec::new();
    for i in index.first..offsets.len() - 1 {
        if index.thumbnail == Some(i) {
            continue;
        }
        let size = offsets[i + 1] - offsets[i];
        if size < 12 {
            continue;
        }
        let mut signature = [0; 12];
        source.seek(SeekFrom::Start(offsets[i] as u64))?;
        source.read_exact(&mut signature)?;
        if image::guess_format(&signature).is_ok() {
            images.push((offsets[i] as u64, size as u64));
        }
        if images.len() > MAX_PAGES {
            return Err(fail(Code::MangaTooManyPages));
        }
    }
    Ok(images)
}

pub fn mobi_cover<S: Read + Seek>(source: &mut S, limit: u64) -> Result<Option<Vec<u8>>> {
    let index = mobi_index(source)?;
    let records = index.cover.into_iter().chain(index.thumbnail);
    for record in records {
        let start = index.offsets[record];
        let size = (index.offsets[record + 1] - start) as u64;
        if size < 12 || size > limit {
            continue;
        }
        source.seek(SeekFrom::Start(start as u64))?;
        let mut bytes = vec![0; size as usize];
        source.read_exact(&mut bytes)?;
        if image::guess_format(&bytes).is_ok() {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

#[cfg(target_os = "linux")]
fn unrar() -> Result<PathBuf> {
    for name in ["unrar", "unrar-free", "7z", "7zz", "bsdtar"] {
        if let Some(path) = crate::linux::binary(name) {
            // Debian's unrar alternative can point to unrar-free.
            if name == "unrar" && path.canonicalize()?.ends_with("unrar-free") {
                return Ok(path.canonicalize()?);
            }
            return Ok(path);
        }
    }
    Err(fail(Code::LinuxReaderMissing))
}

fn reader_name(path: &Path) -> &str {
    path.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}

fn member_arg(reader: &str, name: &str) -> String {
    if reader != "bsdtar" {
        return name.to_owned();
    }
    let mut literal = String::new();
    for ch in name.chars() {
        if matches!(ch, '\\' | '[' | ']' | '*' | '?') {
            literal.push('\\');
        }
        literal.push(ch);
    }
    literal
}

#[cfg(target_os = "linux")]
fn limit_output(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // Only the extractor inherits this hard limit. setrlimit is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            let limit = libc::rlimit { rlim_cur: PAGE_LIMIT as _, rlim_max: PAGE_LIMIT as _ };
            if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

fn entry_name<'a>(reader: &str, line: &'a str) -> Option<&'a str> {
    match reader {
        "7z" | "7zz" => line.strip_prefix("Path = "),
        "unrar-free" => line.strip_prefix(' '),
        _ => Some(line),
    }
}

#[cfg(not(target_os = "linux"))]
fn unrar() -> Result<PathBuf> {
    let mut folders = [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramFiles(x86)"),
    ]
    .into_iter()
    .flatten()
    .map(|dir| PathBuf::from(dir).join("WinRAR"))
    .collect::<Vec<_>>();
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path));
    }
    folders.into_iter().filter(|dir| dir.is_absolute()).map(|dir| dir.join("UnRAR.exe")).find(|path| path.is_file())
        .ok_or_else(|| fail(Code::CbrReaderMissing))
}

fn bounded(source: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    source.take(PAGE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > PAGE_LIMIT {
        return Err(fail(Code::MangaPageTooLarge));
    }
    Ok(bytes)
}

impl Source {
    fn open(path: &Path) -> Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        if link(&metadata) {
            return Err(fail(Code::OriginalFileRequired));
        }
        if metadata.is_dir() {
            return Ok(Self::Directory(names(path)?));
        }
        let path_text = path
            .to_str()
            .ok_or_else(|| fail(Code::InvalidFilename))?;
        if protected(&path_text.replace('\\', "/")) {
            return Err(fail(Code::MangaDrmUnsupported));
        }
        match ext(path_text).as_str() {
            "cbz" => {
                let mut zip = ZipArchive::new(File::open(path)?)?;
                let mut pages = Vec::new();
                for index in 0..zip.len() {
                    let entry = zip.by_index_raw(index)?;
                    if !entry.is_dir()
                        && !entry.is_symlink()
                        && entry.enclosed_name().is_some()
                        && image(entry.name())
                        && !entry.name().contains("__MACOSX")
                        && !file_name(entry.name()).starts_with('.')
                    {
                        pages.push((entry.name().to_owned(), index));
                    }
                    if pages.len() > MAX_PAGES {
                        return Err(fail(Code::MangaTooManyPages));
                    }
                }
                pages.sort_by(|a, b| natural(&a.0, &b.0));
                Ok(Self::Cbz(
                    zip,
                    pages.into_iter().map(|(_, index)| index).collect(),
                ))
            }
            "mobi" => {
                let mut file = File::open(path)?;
                let records = mobi_records(&mut file)?;
                Ok(Self::Mobi(file, records))
            }
            "cbr" => {
                let executable = unrar()?;
                let output = system_command(executable.to_string_lossy().as_ref())
                    .args(match reader_name(&executable) {
                        "7z" | "7zz" => &["l", "-slt", "-ba", "--"][..],
                        "bsdtar" => &["-tf"],
                        "unrar-free" => &["--list", "--"],
                        "unrar" => &["lb", "-p-", "--"],
                        _ => &["lb", "-p-", "-scul", "--"],
                    })
                    .stdin(Stdio::null())
                    .arg(path)
                    .output()?;
                if !output.status.success() {
                    return Err(fail(Code::CbrOpenFailed));
                }
                let text = if output.stdout.starts_with(&[0xff, 0xfe]) {
                    let words = output.stdout[2..]
                        .chunks_exact(2)
                        .map(|p| u16::from_le_bytes([p[0], p[1]]))
                        .collect::<Vec<_>>();
                    String::from_utf16(&words)?
                } else {
                    String::from_utf8_lossy(&output.stdout).into_owned()
                };
                let mut entries = text
                    .lines()
                    .filter_map(|line| entry_name(reader_name(&executable), line))
                    .filter(|name| {
                        image(name)
                            && !name.contains(['*', '?'])
                            && !name.starts_with(['-', '@'])
                            && !file_name(&name.replace('\\', "/")).starts_with('.')
                    })
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                if entries.len() > MAX_PAGES {
                    return Err(fail(Code::MangaTooManyPages));
                }
                entries.sort_by(|a, b| natural(a, b));
                Ok(Self::Cbr(executable, path.into(), entries))
            }
            _ => Err(fail(Code::MangaTypeUnsupported)),
        }
    }
    fn len(&self) -> usize {
        match self {
            Self::Directory(p) => p.len(),
            Self::Cbz(_, p) => p.len(),
            Self::Mobi(_, p) => p.len(),
            Self::Cbr(_, _, p) => p.len(),
        }
    }
    fn page(&mut self, index: usize) -> Result<Vec<u8>> {
        match self {
            Self::Directory(p) => bounded(File::open(&p[index])?),
            Self::Cbz(zip, p) => bounded(zip.by_index(p[index])?),
            Self::Mobi(file, p) => {
                let (offset, length) = p[index];
                file.seek(SeekFrom::Start(offset))?;
                bounded(file.take(length))
            }
            Self::Cbr(executable, archive, p) => {
                let reader = reader_name(executable);
                #[cfg(target_os = "linux")]
                if reader == "unrar-free" {
                    // This reader has no stdout mode. Extract one flat file in isolation.
                    let dir = tempfile::tempdir()?;
                    let mut command = std::process::Command::new(executable);
                    limit_output(&mut command);
                    let status = command
                        .current_dir(dir.path())
                        .args(["--extract", "--extract-no-paths", "--"])
                        .arg(archive.canonicalize()?)
                        .arg(&p[index])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .status()?;
                    let name = Path::new(&p[index]).file_name().ok_or_else(|| fail(Code::CbrExtractFailed))?;
                    let page = dir.path().join(name);
                    if !status.success() || !page.symlink_metadata()?.is_file() {
                        return Err(fail(Code::CbrExtractFailed));
                    }
                    return bounded(File::open(page)?);
                }
                let mut child = system_command(executable.to_string_lossy().as_ref())
                    .args(match reader {
                        "7z" | "7zz" => &["x", "-so", "-spd", "--"][..],
                        "bsdtar" => &["-xOf"],
                        _ => &["p", "-inul", "-p-", "-idq", "--"],
                    })
                    .arg(archive)
                    .arg(member_arg(reader, &p[index]))
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()?;
                let output = bounded(child.stdout.take().unwrap());
                if output.is_err() {
                    let _ = child.kill();
                }
                let success = child.wait()?.success();
                if !success && output.is_ok() {
                    return Err(fail(Code::CbrExtractFailed));
                }
                output
            }
        }
    }
}

fn load(bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(180 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader.decode()?)
}

fn process(source: DynamicImage, options: Options) -> Vec<GrayImage> {
    let gray = if source.color().has_alpha() {
        let rgba = source.into_rgba8();
        let mut gray = GrayImage::new(rgba.width(), rgba.height());
        for (x, y, pixel) in rgba.enumerate_pixels() {
            let [r, g, b, a] = pixel.0.map(u32::from);
            let lum = (2126 * r + 7152 * g + 722 * b + 5000) / 10_000;
            gray.put_pixel(
                x,
                y,
                image::Luma([((lum * a + 255 * (255 - a) + 127) / 255) as u8]),
            );
        }
        gray
    } else {
        source.into_luma8()
    };
    let (w, h) = gray.dimensions();
    let parts = if options.split && w > h && w > 1 {
        let half = w / 2;
        vec![
            image::imageops::crop_imm(&gray, half, 0, w - half, h).to_image(),
            image::imageops::crop_imm(&gray, 0, 0, half, h).to_image(),
        ]
    } else {
        vec![gray]
    };
    parts
        .into_iter()
        .map(|mut page| {
            if options.trim {
                let (mut l, mut t, mut r, mut b) = (page.width(), page.height(), 0, 0);
                for (x, y, value) in page.enumerate_pixels() {
                    if value.0[0] < 235 {
                        l = l.min(x);
                        t = t.min(y);
                        r = r.max(x);
                        b = b.max(y);
                    }
                }
                if r > l && b > t {
                    l = l.saturating_sub(2);
                    t = t.saturating_sub(2);
                    r = (r + 2).min(page.width() - 1);
                    b = (b + 2).min(page.height() - 1);
                    page = image::imageops::crop_imm(&page, l, t, r - l + 1, b - t + 1).to_image();
                }
            }
            let scale = (600.0 / page.width() as f64)
                .min(800.0 / page.height() as f64)
                .min(1.0);
            if scale == 1.0 {
                return page;
            }
            image::imageops::resize(
                &page,
                ((page.width() as f64 * scale).round() as u32).max(1),
                ((page.height() as f64 * scale).round() as u32).max(1),
                FilterType::Lanczos3,
            )
        })
        .collect()
}

fn jpeg(gray: &GrayImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 88).encode(
        gray.as_raw(),
        gray.width(),
        gray.height(),
        image::ExtendedColorType::L8,
    )?;
    Ok(out)
}

#[tauri::command]
pub async fn manga_preview(
    app: Shared<'_>,
    source: PathBuf,
    options: Options,
) -> std::result::Result<Vec<Sample>, Failure> {
    background(app, move |_| {
        let mut pages = Source::open(&source)?;
        let count = pages.len();
        if count == 0 {
            return Err(fail(Code::MangaNoImages));
        }
        let mut sample = vec![0, count / 2, count - 1];
        sample.dedup();
        sample
            .into_iter()
            .map(|index| {
                let page = pages.page(index)?;
                let before = picture(&page, 240, 280)?;
                let after = process(load(&page)?, options)
                    .iter()
                    .map(|image| picture(&jpeg(image)?, 200, 280))
                    .collect::<Result<Vec<_>>>()?;
                Ok(Sample { before, after })
            })
            .collect()
    })
    .await
}

fn convert(
    app: &App,
    mode: Mode,
    source: &Path,
    options: Options,
    series: &str,
    title: &str,
    destination: Option<&Path>,
    work: &Work,
) -> Result<()> {
    let mut source = Source::open(source)?;
    let count = source.len();
    if count == 0 {
        return Err(fail(Code::MangaNoPages));
    }
    let mut file =
        tempfile::NamedTempFile::new_in(destination.and_then(Path::parent).unwrap_or(&app.data))?;
    let mut zip = ZipWriter::new(file.as_file_mut());
    let entry = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut page_number = 1;
    for index in 0..count {
        work.update(
            Progress::OptimizingPage { page: index + 1, total: count },
            index as u64,
            count as u64,
        )?;
        for page in process(load(&source.page(index)?)?, options) {
            work.check()?;
            zip.start_file(format!("{page_number:04}.jpg"), entry)?;
            std::io::Write::write_all(&mut zip, &jpeg(&page)?)?;
            page_number += 1;
        }
    }
    zip.finish()?;
    file.as_file().sync_all()?;
    work.check()?;
    if let Some(destination) = destination {
        file.persist_noclobber(destination).map_err(|e| e.error)?;
        return Ok(());
    }
    let device = app.transport(mode)?;
    let _guard = app.mutations.lock().unwrap();
    work.check()?;
    let folder = format!("documents/Manga/{series}");
    let book = format!("{folder}/{title}.cbz");
    let sidecar = format!("{folder}/{title}.sdr");
    let metadata = format!("{sidecar}/metadata.cbz.lua");
    device.mkdir(&folder)?;
    let entries = device.list(&folder)?;
    if entries
        .iter()
        .any(|e| e.path.eq_ignore_ascii_case(&book) || e.path.eq_ignore_ascii_case(&sidecar))
    {
        return Err(fail(Code::VolumeAlreadyExists));
    }
    device.mkdir(&sidecar)?;
    let result = (|| {
        device.write(&metadata, METADATA.as_bytes(), false)?;
        let mut input = file.reopen()?;
        let size = input.metadata()?.len();
        device.write_from(&book, &mut input, size, false, &mut |n| {
            work.update(Progress::CopyingManga { title: title.into() }, n, size)
        })?;
        Ok(())
    })();
    if result.is_err() {
        let _ = device.remove_file(&metadata);
        let _ = device.remove_dir(&sidecar);
    }
    result
}

#[tauri::command]
pub async fn manga_convert(
    app: Shared<'_>,
    mode: Mode,
    sources: Vec<PathBuf>,
    options: Options,
    series: String,
    title: Option<String>,
    destination: Option<PathBuf>,
) -> std::result::Result<Vec<String>, Failure> {
    background(app, move |app| {
        if sources.is_empty() || sources.len() > 25 {
            return Err(fail(Code::MangaBatchSize));
        }
        let series = component(series.trim())?.to_owned();
        if let Some(local) = &destination {
            if sources.len() != 1 || local.to_str().is_none_or(|path| ext(path) != "cbz") {
                return Err(fail(Code::CbzSaveOneVolume));
            }
        } else {
            app.transport(mode)?;
        }
        let mut input = Vec::new();
        for source in sources {
            let title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if source.is_dir() {
                        source.file_name()?.to_str()
                    } else {
                        source.file_stem()?.to_str()
                    }
                })
                .ok_or_else(|| fail(Code::VolumeTitleRequired))?;
            let title = component(title.trim_end_matches(" - KCC"))?.to_owned();
            input.push((source, title));
        }
        input
            .into_iter()
            .map(|(source, title)| {
                let weak = Arc::downgrade(&app);
                let series = series.clone();
                let destination = destination.clone();
                app.jobs
                    .start(mode, JobLabel::Manga { title: title.clone() }, move |work| {
                        let app = weak
                            .upgrade()
                            .ok_or_else(|| fail(Code::AppClosed))?;
                        convert(
                            &app,
                            mode,
                            &source,
                            options,
                            &series,
                            &title,
                            destination.as_deref(),
                            work,
                        )
                    })
            })
            .collect()
    })
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn reader_listings() {
        assert_eq!(super::entry_name("7zz", "Path = art/1.jpg"), Some("art/1.jpg"));
        assert_eq!(super::entry_name("7z", "Size = 400"), None);
        let name = " page 1.png ";
        assert_eq!(entry_name("unrar-free", &format!(" {name}")), Some(name));
        assert_eq!(member_arg("bsdtar", "page[1].png"), r"page\[1\].png");
        assert_eq!(member_arg("7z", "page[1].png"), "page[1].png");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn extractor_file_limit() {
        let file = tempfile::tempfile().unwrap();
        let mut cmd = std::process::Command::new("head");
        cmd.args(["-c", &(PAGE_LIMIT + 1).to_string(), "/dev/zero"])
            .stdout(file.try_clone().unwrap());
        limit_output(&mut cmd);
        assert!(!cmd.status().unwrap().success());
        assert!(file.metadata().unwrap().len() <= PAGE_LIMIT);
    }

    use super::*;
    #[test]
    fn mobi_skips_exth_thumbnail_and_rejects_drm() {
        fn put(data: &mut [u8], pos: usize, n: u32) {
            data[pos..pos + 4].copy_from_slice(&n.to_be_bytes());
        }
        let r = 104;
        let mut data = vec![0; 370];
        data[77] = 3;
        put(&mut data, 78, r as u32);
        put(&mut data, 86, 312);
        put(&mut data, 94, 340);
        data[r + 16..r + 20].copy_from_slice(b"MOBI");
        put(&mut data, r + 20, 132);
        put(&mut data, r + 108, 1);
        put(&mut data, r + 128, 0x40);
        data[r + 148..r + 152].copy_from_slice(b"EXTH");
        put(&mut data, r + 152, 36);
        put(&mut data, r + 156, 2);
        put(&mut data, r + 160, 202);
        put(&mut data, r + 164, 12);
        put(&mut data, r + 168, 0);
        put(&mut data, r + 172, 201);
        put(&mut data, r + 176, 12);
        put(&mut data, r + 180, 1);
        let png = b"\x89PNG\r\n\x1a\n";
        data[312..320].copy_from_slice(png);
        data[340..348].copy_from_slice(png);
        assert_eq!(
            mobi_records(&mut Cursor::new(&data)).unwrap(),
            vec![(340, 30)]
        );
        assert_eq!(
            mobi_cover(&mut Cursor::new(&data), 1024)
                .unwrap()
                .as_deref(),
            Some(&data[340..370])
        );
        data[r + 13] = 2;
        assert!(mobi_records(&mut Cursor::new(&data)).is_err());
        assert!(mobi_cover(&mut Cursor::new(&data), 1024).is_err());
    }

    #[test]
    fn split_right_before_left_and_resize_without_distorting() {
        let mut image = GrayImage::new(1800, 1200);
        for (x, _, pixel) in image.enumerate_pixels_mut() {
            pixel.0[0] = if x < 900 { 70 } else { 190 };
        }
        let parts = process(
            DynamicImage::ImageLuma8(image),
            Options {
                split: true,
                trim: false,
            },
        );
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].dimensions(), (600, 800));
        assert_eq!(parts[0].get_pixel(10, 10).0[0], 190);
        assert_eq!(parts[1].get_pixel(10, 10).0[0], 70);
        let small = process(
            DynamicImage::ImageLuma8(GrayImage::new(1000, 500)),
            Options {
                split: false,
                trim: false,
            },
        );
        assert_eq!(small[0].dimensions(), (600, 300));
    }
}
