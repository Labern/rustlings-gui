// Local signed packages only. Never run an unverified executable to discover its version.
use anyhow::{Context, Result, ensure};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn storage(home: &Path) -> PathBuf {
    if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Local"))
            .join("Rustlings GUI")
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
            .join("rustlings-gui")
    }
}

pub struct Candidate {
    pub version: Version,
    bytes: Vec<u8>,
}

fn verified(dir: &Path, public: &[u8; 32]) -> Result<Candidate> {
    let version = Version::parse(fs::read_to_string(dir.join("version"))?.trim())?;
    ensure!(
        version > Version::parse(env!("CARGO_PKG_VERSION"))?,
        "Old version"
    );
    let package = dir.join(format!("rustlings-gui{}", env::consts::EXE_SUFFIX));
    let meta = package.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= 64 * 1024 * 1024,
        "Invalid update file"
    );
    let signature = Signature::from_slice(&fs::read(dir.join("signature"))?)?;
    let mut signed = format!(
        "rustlings-gui {} {} {}\n",
        version,
        env::consts::OS,
        env::consts::ARCH
    )
    .into_bytes();
    let prefix = signed.len();
    signed.extend(fs::read(package)?);
    VerifyingKey::from_bytes(public)?.verify_strict(&signed, &signature)?;
    Ok(Candidate {
        version,
        bytes: signed.split_off(prefix),
    })
}
pub fn available(storage: &Path) -> Option<Candidate> {
    verified(&storage.join("Updates"), include_bytes!("update.pub")).ok()
}
pub fn install(storage: &Path, offered: &str) -> Result<()> {
    let c = available(storage).context("No verified update found")?;
    ensure!(
        c.version.to_string() == offered,
        "Update changed. Please check again."
    );
    let mut stage = tempfile::NamedTempFile::new()?;
    stage.write_all(&c.bytes)?;
    stage.flush()?;
    self_replace::self_replace(stage.path())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn update_requires_correct_version_platform_and_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = key.verifying_key().to_bytes();
        let path = d.join(format!("rustlings-gui{}", env::consts::EXE_SUFFIX));
        fs::write(d.join("version"), "10.0.0").unwrap();
        fs::write(&path, b"sample").unwrap();
        let content = format!(
            "rustlings-gui 10.0.0 {} {}\nsample",
            env::consts::OS,
            env::consts::ARCH
        );
        fs::write(d.join("signature"), key.sign(content.as_bytes()).to_bytes()).unwrap();
        assert!(verified(d, &public).is_ok());
        fs::write(&path, b"change").unwrap();
        assert!(verified(d, &public).is_err());
    }
}
