// Private builds use a local inbox. No installation happens without a click.
// The replacement must match this app's Apple Developer ID designated requirement.
use anyhow::{Context, Result, ensure};
use semver::Version;
use std::{
    env,
    ffi::CString,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Candidate {
    pub version: Version,
    path: PathBuf,
}

fn bundle() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let app = exe.ancestors().nth(3)?;
    if app.extension()? != "app" {
        return None;
    }
    Some(app.to_owned())
}

fn verified_version(app: &Path, other: &Path) -> Option<Version> {
    let req = Command::new("/usr/bin/codesign")
        .arg("-dr-")
        .arg(app)
        .output()
        .ok()?;
    let output = String::from_utf8_lossy(&req.stdout);
    let rule = output
        .lines()
        .find_map(|l| l.strip_prefix("designated => "))?;
    if !rule.contains("anchor apple generic") || !rule.contains("subject.OU") {
        return None;
    }
    if !Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict", "-R", rule])
        .arg(other)
        .output()
        .ok()?
        .status
        .success()
    {
        return None;
    }
    let plist = other.join("Contents/Info.plist");
    let v = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(plist)
        .output()
        .ok()?;
    Version::parse(String::from_utf8_lossy(&v.stdout).trim()).ok()
}

pub fn available(storage: &Path) -> Option<Candidate> {
    let app = bundle()?;
    let here = Version::parse(env!("CARGO_PKG_VERSION")).ok()?;
    let dirs = [storage.join("Updates"), env::home_dir()?.join("Downloads")];
    dirs.into_iter()
        .filter_map(|dir| {
            let path = dir.join("Rustlings GUI.app");
            if path.is_symlink() || !path.is_dir() || path.canonicalize().ok()? == app {
                return None;
            }
            let version = verified_version(&app, &path)?;
            (version > here).then_some(Candidate { version, path })
        })
        .max_by_key(|c| c.version.clone())
}

fn swap(a: &Path, b: &Path) -> Result<()> {
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // Both strings live for the entire call. macOS performs a single atomic exchange.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
pub fn install(storage: &Path, offered: &str) -> Result<()> {
    let candidate = available(storage).context("No signed update found.")?;
    ensure!(
        candidate.version.to_string() == offered,
        "The update changed. Check for updates again."
    );
    let app = bundle().context("Open the Mac app before updating.")?;
    let stage = tempfile::tempdir_in(app.parent().unwrap())?;
    let replacement = stage.path().join("Rustlings GUI.app");
    ensure!(
        Command::new("/usr/bin/ditto")
            .arg(&candidate.path)
            .arg(&replacement)
            .status()?
            .success(),
        "Cannot copy update."
    );
    ensure!(
        verified_version(&app, &replacement).as_ref() == Some(&candidate.version),
        "The update signature did not match."
    );
    swap(&app, &replacement)?;
    if !Command::new("/usr/bin/open")
        .arg("-n")
        .arg(&app)
        .args(["--args", "--relaunch"])
        .status()
        .is_ok_and(|s| s.success())
    {
        swap(&app, &replacement)?;
        anyhow::bail!("The update could not launch. Kept your current version.");
    }
    Ok(())
}

pub fn storage(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Rustlings GUI")
}
