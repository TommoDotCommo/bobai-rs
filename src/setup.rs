//! First-run checks: Power logging and new MechaBob releases.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const WANTED: [(&str, &str); 5] = [
    ("LogLevel", "1"),
    ("FilePrinting", "True"),
    ("ConsolePrinting", "False"),
    ("ScreenPrinting", "False"),
    ("Verbose", "True"),
];
/// Only these settings stop MechaBob from reading a match.
const REQUIRED: [&str; 3] = ["LogLevel", "FilePrinting", "Verbose"];

pub fn log_config() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("Blizzard/Hearthstone/log.config"))
}
fn section(line: &str) -> Option<&str> {
    line.trim().strip_prefix('[')?.strip_suffix(']')
}
fn pair(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once('=')?;
    Some((k.trim(), v.trim()))
}
pub fn power_logging(text: &str) -> bool {
    let mut active = false;
    let mut good = std::collections::BTreeSet::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some(name) = section(line) {
            active = name.eq_ignore_ascii_case("Power");
        } else if active && let Some((k, v)) = pair(line) {
            for (key, want) in WANTED {
                if k.eq_ignore_ascii_case(key) {
                    if v.eq_ignore_ascii_case(want) {
                        good.insert(key);
                    } else {
                        good.remove(key);
                    }
                }
            }
        }
    }
    REQUIRED.iter().all(|k| good.contains(k))
}
/// Rewrite only the Power section. Other trackers keep their own settings.
pub fn with_power_logging(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let mut kept = vec![];
    let mut skipping = false;
    for line in text.lines() {
        if let Some(name) = section(line) {
            skipping = name.eq_ignore_ascii_case("Power");
        }
        if !skipping {
            kept.push(line);
        }
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out += "\n\n";
    }
    out += "[Power]\n";
    for (k, v) in WANTED {
        out += &format!("{k}={v}\n");
    }
    out
}
/// Turn on Power logging, keeping a copy of the previous file beside it.
pub fn enable(path: &Path) -> Result<()> {
    let folder = path.parent().context("Missing settings folder")?;
    anyhow::ensure!(
        folder.is_dir(),
        "Hearthstone settings folder not found. Start the game once, then retry."
    );
    let old = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if power_logging(&old) {
        return Ok(());
    }
    if !old.is_empty() {
        fs::write(path.with_extension("config.mechabob-backup"), &old)?;
    }
    let temp = path.with_extension("config.mechabob-tmp");
    fs::write(&temp, with_power_logging(&old))?;
    fs::rename(temp, path)?;
    Ok(())
}
/// Some(true) when ready, Some(false) when it needs fixing, None when unknown.
pub fn ready() -> Option<bool> {
    let path = log_config()?;
    if !path.parent()?.is_dir() {
        return None;
    }
    Some(fs::read_to_string(path).is_ok_and(|t| power_logging(&t)))
}

/// Starts the tray at sign-in. The folder keeps the name BobAI, from before the
/// app was called MechaBob, so that match history and settings stay in place.
pub const LAUNCHER: (&str, &str) = (
    "MechaBob.cmd",
    r#"@start "" "%LOCALAPPDATA%\BobAI\Rust\mechabob-overlay.exe" wait-game"#,
);
const OLD_LAUNCHER: (&str, &str) = (
    "BobAI Rust.cmd",
    r#"@start "" "%LOCALAPPDATA%\BobAI\Rust\bobai-overlay.exe" wait-game"#,
);
/// Point a sign-in launcher from before v0.49 at the renamed program. Leaves it
/// alone when someone edited it or when the new program is not in that folder.
pub fn renew_launcher(startup: &Path, local: &Path) -> std::io::Result<bool> {
    let old = startup.join(OLD_LAUNCHER.0);
    let ours = fs::read_to_string(&old).is_ok_and(|t| t == OLD_LAUNCHER.1);
    if !ours || !local.join("BobAI/Rust/mechabob-overlay.exe").is_file() {
        return Ok(false);
    }
    fs::write(startup.join(LAUNCHER.0), LAUNCHER.1)?;
    fs::remove_file(old)?;
    Ok(true)
}
pub fn startup_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs/Startup"))
}

pub const RELEASES: &str = "https://github.com/TommoDotCommo/mechabob/releases";
const FEED: &str = "https://api.github.com/repos/TommoDotCommo/mechabob/releases?per_page=20";
const FILE: &str = "app-update.json";
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
}
pub(crate) fn parts(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim().trim_start_matches(['v', 'V']).splitn(3, '.');
    let mut next = || n.next().map_or(Some(0), |x| x.parse().ok());
    Some([next()?, next()?, next()?])
}
pub fn newer(tag: &str, current: &str) -> bool {
    parts(tag).zip(parts(current)).is_some_and(|(a, b)| a > b)
}
/// Every MechaBob release so far is a pre-release, which GitHub's "latest" address
/// leaves out, so compare the whole list by version number.
fn newest(list: Vec<Release>) -> Option<Release> {
    list.into_iter()
        .filter(|r| parts(&r.tag).is_some())
        .max_by_key(|r| parts(&r.tag))
}
/// Save the newest public version. Never downloads or runs anything.
pub fn check_release(root: &Path) -> Result<Release> {
    let r = newest(serde_json::from_slice(&crate::data::download(FEED)?)?)
        .context("No recognized release version")?;
    fs::write(root.join(FILE), serde_json::to_vec(&r)?)?;
    Ok(r)
}
pub fn available(root: &Path) -> Option<String> {
    let r: Release = serde_json::from_slice(&fs::read(root.join(FILE)).ok()?).ok()?;
    newer(&r.tag, env!("CARGO_PKG_VERSION")).then_some(r.tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_and_repairs_power_logging() {
        assert!(!power_logging(""));
        let other = "[Arena]\nLogLevel=1\nFilePrinting=True\nVerbose=True\n";
        assert!(!power_logging(other));
        let fixed = with_power_logging(other);
        assert!(power_logging(&fixed));
        assert!(fixed.starts_with(other));
        assert_eq!(with_power_logging(&fixed), fixed);
    }
    #[test]
    fn moves_an_old_sign_in_launcher_to_the_new_program() {
        let dir = std::env::temp_dir().join(format!("mechabob-launcher-{}", std::process::id()));
        let (startup, program) = (dir.join("startup"), dir.join("BobAI/Rust"));
        fs::create_dir_all(&startup).unwrap();
        fs::create_dir_all(&program).unwrap();
        let (old, new) = (startup.join(OLD_LAUNCHER.0), startup.join(LAUNCHER.0));
        // Nothing to do without a launcher.
        assert!(!renew_launcher(&startup, &dir).unwrap());
        fs::write(&old, OLD_LAUNCHER.1).unwrap();
        // The new program runs from another folder, so the old one must keep starting.
        assert!(!renew_launcher(&startup, &dir).unwrap());
        assert!(old.exists() && !new.exists());
        fs::write(program.join("mechabob-overlay.exe"), []).unwrap();
        assert!(renew_launcher(&startup, &dir).unwrap());
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(&new).unwrap(), LAUNCHER.1);
        // A launcher that someone changed is theirs.
        fs::write(&old, "@rem mine").unwrap();
        assert!(!renew_launcher(&startup, &dir).unwrap());
        assert!(old.exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn replaces_a_disabled_section_without_touching_neighbors() {
        let old = "\u{feff}[Power]\r\nLogLevel=1\r\nFilePrinting=False\r\nVerbose=true\r\n\r\n[Net]\r\nLogLevel=1\r\n";
        assert!(!power_logging(old));
        let fixed = with_power_logging(old);
        assert!(power_logging(&fixed));
        assert_eq!(fixed.matches("[Power]").count(), 1);
        assert!(fixed.contains("[Net]\nLogLevel=1"));
    }
    #[test]
    fn enable_backs_up_the_previous_file() {
        let dir = std::env::temp_dir().join(format!("mechabob-setup-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log.config");
        fs::write(&path, "[Net]\nLogLevel=1\n").unwrap();
        enable(&path).unwrap();
        assert!(power_logging(&fs::read_to_string(&path).unwrap()));
        assert_eq!(
            fs::read_to_string(dir.join("log.config.mechabob-backup")).unwrap(),
            "[Net]\nLogLevel=1\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn finds_the_newest_release_among_prereleases() {
        let list = r#"[{"tag_name":"nightly"},{"tag_name":"v0.9.0","prerelease":true},
            {"tag_name":"v0.41.0","prerelease":true},{"tag_name":"v0.38.0"}]"#;
        let r = newest(serde_json::from_str(list).unwrap()).unwrap();
        assert_eq!(r.tag, "v0.41.0");
        assert!(newest(vec![]).is_none());
    }
    #[test]
    fn compares_versions_numerically() {
        assert!(newer("v0.100.0", "0.43.0"));
        assert!(!newer("v0.43.0", "0.43.0"));
        assert!(!newer("v0.9.9", "0.43.0"));
        assert!(!newer("nightly", "0.43.0"));
    }
}
