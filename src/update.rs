//! Updates MechaBob itself from the project's own releases.
//!
//! Everything comes from one fixed address over HTTPS and must match the SHA-256
//! that the release publishes. The new programs are unpacked beside the running
//! ones and started once before any file is replaced. Windows lets a running
//! program be renamed, so the old files step aside, and return if a step fails.
use crate::setup::{RELEASES, newer, parts};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[cfg(windows)]
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
};

pub const PROGRAMS: [&str; 2] = ["mechabob.exe", "mechabob-overlay.exe"];
/// New files wait here, beside the programs.
const STAGE: &str = "MechaBob-update";
/// Replaced files stay here until the new version has started.
const ASIDE: &str = "MechaBob-previous";
const LIMIT: usize = 200_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Percent of the download.
    Download(u8),
    Check,
}

/// The folder of the running program, which must hold both programs.
pub fn home() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let folder = exe.parent().context("Missing program folder")?;
    ensure!(
        PROGRAMS.iter().all(|p| folder.join(p).is_file()),
        "{} doesn't hold both MechaBob programs",
        folder.display()
    );
    Ok(folder.into())
}

/// A new version that was checked and is ready to replace the running one.
#[derive(Debug)]
pub struct Staged {
    home: PathBuf,
    stage: PathBuf,
    files: Vec<String>,
}

/// Download, check and unpack a release beside the running programs.
pub fn fetch(home: &Path, tag: &str, say: &mut dyn FnMut(Step)) -> Result<Staged> {
    // The tag becomes part of the address and of a file name.
    ensure!(
        tag.starts_with('v') && parts(tag).is_some_and(|p| tag == format!("v{}", dotted(p))),
        "Unknown version {tag}"
    );
    let zip = archive(tag);
    let from = format!("{RELEASES}/download/{tag}");
    let sums = download(&format!("{from}/SHA256SUMS.txt"), 10_000, &mut |_| ())?;
    let bytes = download(&format!("{from}/{zip}"), LIMIT, &mut |p| {
        say(Step::Download(p))
    })?;
    say(Step::Check);
    let staged = stage(home, &zip, &String::from_utf8_lossy(&sums), &bytes)?;
    if let Err(e) = PROGRAMS
        .iter()
        .try_for_each(|p| answers(&staged.stage.join(p), &tag[1..]))
    {
        let _ = fs::remove_dir_all(&staged.stage);
        return Err(e);
    }
    Ok(staged)
}
fn dotted([a, b, c]: [u32; 3]) -> String {
    format!("{a}.{b}.{c}")
}
fn archive(tag: &str) -> String {
    format!("MechaBob-{tag}-windows-x64.zip")
}

fn download(url: &str, limit: usize, say: &mut dyn FnMut(u8)) -> Result<Vec<u8>> {
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build();
    let answer = match agent.get(url).call() {
        Ok(a) => a,
        Err(ureq::Error::Status(404, _)) => bail!("This version can't be downloaded yet"),
        Err(e) => return Err(e).context("Could not reach GitHub"),
    };
    let size = answer
        .header("Content-Length")
        .and_then(|n| n.parse::<usize>().ok());
    ensure!(size.unwrap_or(0) <= limit, "The download is too large");
    let mut from = answer.into_reader().take(limit as u64 + 1);
    let mut bytes = Vec::with_capacity(size.unwrap_or(0));
    let mut part = vec![0; 128 * 1024];
    let mut last = None;
    loop {
        let n = from.read(&mut part).context("The download stopped")?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&part[..n]);
        ensure!(bytes.len() <= limit, "The download is too large");
        let percent = size.map_or(0, |s| (bytes.len() * 100 / s.max(1)).min(100) as u8);
        if last != Some(percent) {
            last = Some(percent);
            say(percent);
        }
    }
    ensure!(
        size.is_none_or(|s| s == bytes.len()),
        "The download stopped"
    );
    Ok(bytes)
}

/// The published SHA-256 of a file, from lines of `hash  name`.
fn published<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        let right = file.trim_start().trim_start_matches('*') == name;
        (right && hash.len() == 64).then_some(hash)
    })
}
fn sha256(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn stage(home: &Path, zip: &str, sums: &str, bytes: &[u8]) -> Result<Staged> {
    let want = published(sums, zip).context("The release has no checksum for its download")?;
    ensure!(
        sha256(bytes).eq_ignore_ascii_case(want),
        "The download doesn't match its published checksum. Nothing was changed"
    );
    let files = unpack(bytes).context("The download can't be opened")?;
    for p in PROGRAMS {
        ensure!(
            files.iter().any(|(n, b)| n == p && b.starts_with(b"MZ")),
            "The download doesn't hold {p}"
        );
    }
    let stage = home.join(STAGE);
    let _ = fs::remove_dir_all(&stage);
    let write = || -> std::io::Result<()> {
        fs::create_dir(&stage)?;
        for (name, bytes) in &files {
            let mut file = fs::File::create(stage.join(name))?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        Ok(())
    };
    if let Err(e) = write() {
        let _ = fs::remove_dir_all(&stage);
        return Err(e).with_context(|| format!("MechaBob can't write to {}", home.display()));
    }
    Ok(Staged {
        home: home.into(),
        stage,
        files: files.into_iter().map(|(n, _)| n).collect(),
    })
}

/// The files of a ZIP that lie at its top level. Releases hold nothing else.
fn unpack(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let short = |at: usize| -> Result<usize> {
        let b = zip.get(at..at + 2).context("Cut short")?;
        Ok(u16::from_le_bytes([b[0], b[1]]).into())
    };
    let long = |at: usize| Ok::<_, anyhow::Error>(short(at)? | (short(at + 2)? << 16));
    // The list of files is found from the end, which may hold a comment.
    let end = (zip.len().saturating_sub(65_557)..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..].starts_with(b"PK\x05\x06"))
        .context("Not a ZIP")?;
    let (count, mut at) = (short(end + 10)?, long(end + 16)?);
    ensure!(count <= 50, "Too many files");
    let mut out: Vec<(String, Vec<u8>)> = vec![];
    let mut total = 0;
    for _ in 0..count {
        ensure!(long(at)? == 0x0201_4b50, "Damaged list");
        let (method, sum) = (short(at + 10)?, long(at + 16)?);
        let (packed, size) = (long(at + 20)?, long(at + 24)?);
        let (name, more) = (short(at + 28)?, short(at + 30)? + short(at + 32)?);
        let head = long(at + 42)?;
        let title = zip.get(at + 46..at + 46 + name).context("Cut short")?;
        let title = std::str::from_utf8(title).context("Unknown file name")?;
        at += 46 + name + more;
        ensure!(plain(title), "Unexpected file {title}");
        ensure!(out.iter().all(|(n, _)| n != title), "{title} appears twice");
        total += size;
        ensure!(total <= 2 * LIMIT, "Too large");
        ensure!(long(head)? == 0x0403_4b50, "Damaged file {title}");
        let from = head + 30 + short(head + 26)? + short(head + 28)?;
        let data = zip.get(from..from + packed).context("Cut short")?;
        let mut bytes = Vec::with_capacity(size);
        match method {
            0 => bytes.extend_from_slice(data),
            8 => {
                flate2::read::DeflateDecoder::new(data)
                    .take(size as u64 + 1)
                    .read_to_end(&mut bytes)?;
            }
            _ => bail!("Unknown packing of {title}"),
        }
        let mut crc = flate2::Crc::new();
        crc.update(&bytes);
        ensure!(
            bytes.len() == size && crc.sum() as usize == sum,
            "Damaged file {title}"
        );
        out.push((title.into(), bytes));
    }
    Ok(out)
}
/// A file name that can't leave its folder and that Windows takes as it is.
fn plain(name: &str) -> bool {
    (1..=80).contains(&name.len())
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// Start a program once and ask for its version. This catches a build that
/// can't run here before it replaces one that can.
fn answers(program: &Path, version: &str) -> Result<()> {
    let mut start = Command::new(program);
    start
        .arg("version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut start, 0x0800_0000);
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let failed = format!("The new {name} doesn't start on this computer. Nothing was changed");
    // Without this, Windows shows its own message about a broken program. The
    // started program inherits it, so a crash stays quiet as well.
    #[cfg(windows)]
    let before = unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    let child = start.spawn();
    #[cfg(windows)]
    unsafe {
        SetErrorMode(before)
    };
    let mut child = child.with_context(|| failed.clone())?;
    let began = Instant::now();
    let good = loop {
        match child.try_wait()? {
            Some(code) => break code.success(),
            None if began.elapsed() > Duration::from_secs(30) => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    let mut said = String::new();
    if let Some(mut out) = child.stdout.take() {
        out.read_to_string(&mut said)?;
    }
    ensure!(good && said.trim() == version, failed);
    Ok(())
}

impl Staged {
    /// Put the new files in place. After an error all old files are back.
    pub fn install(self) -> Result<()> {
        clean_aside(&self.home);
        // A rehearsal or a check may still run from the last update's folder.
        let aside = (1..10)
            .map(|i| self.home.join(format!("{ASIDE}-{i}")))
            .find(|p| !p.exists())
            .context("Earlier versions are still running. Restart Windows and try again")?;
        fs::create_dir(&aside)?;
        let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
        let mut shift = |from: PathBuf, to: PathBuf| -> std::io::Result<()> {
            rename(&from, &to)?;
            moved.push((from, to));
            Ok(())
        };
        let result = self.files.iter().try_for_each(|name| {
            let place = self.home.join(name);
            if place.exists() {
                shift(place.clone(), aside.join(name))?;
            }
            shift(self.stage.join(name), place)
        });
        if let Err(e) = result {
            for (from, to) in moved.into_iter().rev() {
                rename(&to, &from).with_context(|| {
                    format!(
                        "The update failed. Your old files are in {}",
                        aside.display()
                    )
                })?;
            }
            let _ = fs::remove_dir_all(&aside);
            let _ = fs::remove_dir_all(&self.stage);
            return Err(e).context("Could not replace the programs. Nothing was changed");
        }
        let _ = fs::remove_dir_all(&self.stage);
        Ok(())
    }
}
/// A virus scanner can hold a new file for a moment.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 25 => {
                tries += 1;
                thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { 200 }));
            }
            done => return done,
        }
    }
}
fn clean_aside(home: &Path) {
    for i in 1..10 {
        let _ = fs::remove_dir_all(home.join(format!("{ASIDE}-{i}")));
    }
}
/// Remove what an update left behind, once the new version runs.
pub fn clean(home: &Path) {
    let _ = fs::remove_dir_all(home.join(STAGE));
    clean_aside(home);
}

const NOTE: &str = "updated-from.txt";
/// Remember which version was replaced, so that the next start can say so.
pub fn note(root: &Path) {
    let _ = fs::write(root.join(NOTE), env!("CARGO_PKG_VERSION"));
}
/// True once, at the first start after an update.
pub fn arrived(root: &Path) -> bool {
    let note = root.join(NOTE);
    let old = fs::read_to_string(&note);
    let _ = fs::remove_file(note);
    old.is_ok_and(|old| newer(env!("CARGO_PKG_VERSION"), &old))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A ZIP as the release script makes it: packed files, then their list.
    fn zip(files: &[(&str, &[u8])], pack: bool) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, data) in files {
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let body = if pack {
                let mut z = flate2::write::DeflateEncoder::new(vec![], Default::default());
                z.write_all(data).unwrap();
                z.finish().unwrap()
            } else {
                data.to_vec()
            };
            let mut about = vec![20, 0, 0, 0, if pack { 8 } else { 0 }, 0, 0, 0, 0, 0];
            about.extend(crc.sum().to_le_bytes());
            about.extend((body.len() as u32).to_le_bytes());
            about.extend((data.len() as u32).to_le_bytes());
            about.extend((name.len() as u16).to_le_bytes());
            about.extend([0, 0]);
            let at = out.len() as u32;
            out.extend(b"PK\x03\x04");
            out.extend(&about);
            out.extend(name.as_bytes());
            out.extend(body);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&about);
            list.extend([0; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    const NEW: [(&str, &[u8]); 3] = [
        ("mechabob.exe", b"MZ new console"),
        ("mechabob-overlay.exe", b"MZ new overlay"),
        ("START-HERE.md", b"# New"),
    ];
    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mechabob-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("mechabob.exe"), "MZ old console").unwrap();
        fs::write(dir.join("mechabob-overlay.exe"), "MZ old overlay").unwrap();
        fs::write(dir.join("mine.txt"), "keep").unwrap();
        dir
    }
    fn sums(name: &str, bytes: &[u8]) -> String {
        format!("{}  {name}\n", sha256(bytes))
    }
    fn read(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn unpacks_both_kinds_of_zip_entries() {
        for pack in [false, true] {
            let files = unpack(&zip(&NEW, pack)).unwrap();
            assert_eq!(files.len(), 3);
            for ((name, bytes), (want, data)) in files.iter().zip(NEW) {
                assert_eq!((name.as_str(), &bytes[..]), (want, data));
            }
        }
    }
    #[test]
    fn refuses_a_zip_that_is_damaged_or_reaches_out_of_its_folder() {
        for bad in [
            "../mechabob.exe",
            "a/b.exe",
            r"a\b.exe",
            "C:x",
            ".hidden",
            "x.",
        ] {
            assert!(unpack(&zip(&[(bad, b"MZ")], true)).is_err(), "{bad}");
        }
        assert!(unpack(&zip(&[NEW[0], NEW[0]], true)).is_err());
        assert!(unpack(b"not a zip").is_err());
        let good = zip(&NEW, true);
        for cut in 0..good.len() {
            assert!(unpack(&good[..cut]).is_err());
        }
        // One wrong byte may be harmless in a field nobody reads, but it must
        // never pass as other content.
        for i in 0..good.len() {
            let mut bytes = good.clone();
            bytes[i] ^= 0x55;
            if let Ok(files) = unpack(&bytes) {
                for (_, data) in files {
                    assert!(NEW.iter().any(|(_, d)| *d == data));
                }
            }
        }
    }
    #[test]
    fn finds_the_checksum_of_the_right_file() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let list = format!("{a}  other.zip\r\n{b} *new.zip\n");
        assert_eq!(published(&list, "new.zip"), Some(b.as_str()));
        assert_eq!(published(&list, "zip"), None);
        assert_eq!(published("1234  new.zip", "new.zip"), None);
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    #[test]
    fn replaces_the_programs_and_keeps_everything_else() {
        let dir = folder("swap");
        let bytes = zip(&NEW, true);
        let staged = stage(&dir, "x.zip", &sums("x.zip", &bytes), &bytes).unwrap();
        // Nothing changes before the last step.
        assert_eq!(read(&dir, "mechabob.exe"), "MZ old console");
        staged.install().unwrap();
        for (name, data) in NEW {
            assert_eq!(read(&dir, name).as_bytes(), data);
        }
        assert_eq!(read(&dir, "mine.txt"), "keep");
        assert!(!dir.join(STAGE).exists());
        // The old programs may still run, so they go at the next start.
        let aside = dir.join(format!("{ASIDE}-1"));
        assert_eq!(read(&aside, "mechabob-overlay.exe"), "MZ old overlay");
        clean(&dir);
        assert!(!aside.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn refuses_other_content_before_touching_a_file() {
        let dir = folder("refuse");
        let bytes = zip(&NEW, true);
        let wrong = sums("x.zip", b"other");
        let e = stage(&dir, "x.zip", &wrong, &bytes).unwrap_err();
        assert!(e.to_string().contains("checksum"));
        assert!(stage(&dir, "x.zip", &sums("y.zip", &bytes), &bytes).is_err());
        // The right checksum, but one program is missing.
        let half = zip(&NEW[..1], true);
        assert!(stage(&dir, "x.zip", &sums("x.zip", &half), &half).is_err());
        assert!(!dir.join(STAGE).exists());
        // A folder that only an administrator may change.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let lock = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
            lock(0o555);
            let e = stage(&dir, "x.zip", &sums("x.zip", &bytes), &bytes).unwrap_err();
            lock(0o755);
            assert!(e.to_string().contains("can't write"));
        }
        assert_eq!(read(&dir, "mechabob.exe"), "MZ old console");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn brings_the_old_programs_back_when_a_step_fails() {
        let dir = folder("back");
        let bytes = zip(&NEW, true);
        let staged = stage(&dir, "x.zip", &sums("x.zip", &bytes), &bytes).unwrap();
        // The second program vanishes, as when a virus scanner takes it away.
        fs::remove_file(dir.join(STAGE).join("mechabob-overlay.exe")).unwrap();
        assert!(staged.install().is_err());
        assert_eq!(read(&dir, "mechabob.exe"), "MZ old console");
        assert_eq!(read(&dir, "mechabob-overlay.exe"), "MZ old overlay");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn accepts_plain_version_tags_only() {
        let nowhere = Path::new("/nowhere");
        for bad in ["0.52.0", "v1.2", "v1.2.3/../x", "v01.2.3", "vx", "v1.2.3 "] {
            let e = fetch(nowhere, bad, &mut |_| ()).unwrap_err();
            assert!(e.to_string().starts_with("Unknown version"), "{bad}: {e}");
        }
        assert_eq!(archive("v0.52.0"), "MechaBob-v0.52.0-windows-x64.zip");
    }
    #[test]
    fn says_once_that_an_update_arrived() {
        let dir = folder("note");
        assert!(!arrived(&dir));
        fs::write(dir.join(NOTE), "0.1.0").unwrap();
        assert!(arrived(&dir));
        assert!(!arrived(&dir));
        // The same version again: the update did not take place.
        note(&dir);
        assert!(!arrived(&dir));
        fs::remove_dir_all(dir).unwrap();
    }
}
