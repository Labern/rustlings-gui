mod course;
#[cfg(any(target_os = "macos", windows))]
mod desktop;
mod server;
mod session;
#[cfg(target_os = "macos")]
mod updates;
#[cfg(not(target_os = "macos"))]
#[path = "portable_updates.rs"]
mod updates;

use anyhow::{Context, Result, bail};
use std::{
    env,
    path::{Path, PathBuf},
};

const HELP: &str = "Rustlings GUI — run this command inside a Rustlings course.

  rustlings-gui                     Open the current course
  rustlings-gui --workspace <path>  Open a particular course
  rustlings-gui --web               Use the local browser view
  rustlings-gui --port <number>     Choose the local port (0 for a free port)

For a new course, run rustlings init, then cd rustlings, then rustlings-gui.";

fn main() {
    if let Err(err) = run() {
        eprintln!("{err:#}");
        #[cfg(target_os = "macos")]
        if bundled() {
            rfd::MessageDialog::new()
                .set_title("Rustlings GUI")
                .set_description(format!("{err:#}"))
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
        std::process::exit(1);
    }
}

fn bundled() -> bool {
    cfg!(target_os = "macos")
        && env::current_exe().is_ok_and(|p| p.ends_with("Contents/MacOS/rustlings-gui"))
}

fn course_at(path: &Path) -> bool {
    path.join("exercises").is_dir() && path.join("Cargo.toml").is_file()
}

fn from_directory(dir: &Path) -> Result<PathBuf> {
    if let Some(folder) = dir.ancestors().find(|p| course_at(p)) {
        return Ok(folder.to_owned());
    }
    bail!(
        "No Rustlings course found here.\nOpen the folder containing Cargo.toml and exercises, then run rustlings-gui.\nFor a new course, run these commands in order:\n  rustlings init\n  cd rustlings\n  rustlings-gui"
    )
}

fn run() -> Result<()> {
    let mut workspace = None;
    let mut port = None;
    let mut web = !cfg!(any(target_os = "macos", windows));
    let mut chrome = false;
    let mut private_file = None;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--web") => web = true,
            Some("--chrome") => chrome = true,
            Some("--relaunch") => std::thread::sleep(std::time::Duration::from_millis(1100)),
            Some("--workspace") => {
                workspace = Some(PathBuf::from(args.next().context("Missing workspace")?))
            }
            Some("--port") => {
                port = Some(
                    args.next()
                        .context("Missing port")?
                        .to_string_lossy()
                        .parse()?,
                );
            }
            Some("--test-connection") => {
                private_file = Some(PathBuf::from(args.next().context("Missing test file")?))
            }
            Some("--help" | "-h") => {
                println!("{HELP}");
                return Ok(());
            }
            Some("--version" | "-V") => {
                println!("rustlings-gui {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some(s) if s.starts_with("-psn_") => (),
            _ => bail!(
                "Unknown option: {}. Try rustlings-gui --help.",
                arg.to_string_lossy()
            ),
        }
    }
    let home = env::home_dir().context("No home folder")?;
    let storage = updates::storage(&home);
    let root = if let Some(path) = workspace {
        path
    } else {
        #[cfg(target_os = "macos")]
        // A test launch must never fall back to the learner's last course.
        if bundled() && private_file.is_none() {
            let last = std::fs::read_to_string(storage.join("course"))
                .ok()
                .map(PathBuf::from);
            let Some(root) = last
                .into_iter()
                .chain([home.join("Developer/rustlings")])
                .find(|p| course_at(p))
                .or_else(|| {
                    rfd::FileDialog::new()
                        .set_title("Choose your Rustlings folder")
                        .pick_folder()
                })
            else {
                return Ok(());
            };
            root
        } else {
            from_directory(&env::current_dir()?)?
        }
        #[cfg(not(target_os = "macos"))]
        from_directory(&env::current_dir()?)?
    };
    let course = course::Course::load(&root)?;
    let mut paths: Vec<_> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    paths.push(
        env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cargo"))
            .join("bin"),
    );
    #[cfg(target_os = "macos")]
    paths.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    let find = |name: &str| {
        paths
            .iter()
            .filter(|p| p.is_absolute())
            .map(|p| p.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
            .find(|p| p.is_file())
    };
    find("cargo").context("Install Rust with Cargo and Clippy from https://rustup.rs/")?;
    let exe = find("rustlings")
        .context("Rustlings was not found. Run cargo install rustlings --version 6.5.0 --locked")?;
    // Finder supplies a minimal PATH. Configure Cargo and rustc before starting threads.
    unsafe {
        env::set_var("PATH", env::join_paths(&paths)?);
    }
    #[cfg(windows)]
    if !web && wry::webview_version().is_err() {
        eprintln!("WebView2 is unavailable. Opening Rustlings GUI in your browser.");
        web = true;
    }
    let default_port = bundled() && port.is_none();
    let port = port.unwrap_or(if bundled() { 39176 } else { 0 });
    let persistent = bundled()
        && private_file.is_none()
        && port == 39176
        && root == home.join("Developer/rustlings");
    #[cfg(target_os = "macos")]
    if bundled() && private_file.is_none() && port == 39176 {
        std::fs::create_dir_all(&storage)?;
        let _ = std::fs::write(
            storage.join("course"),
            course.root.to_string_lossy().as_bytes(),
        );
    }
    let app = session::Session::open(course, exe)?;
    let link = server::start(
        app.clone(),
        port,
        default_port,
        persistent.then_some(storage.as_path()),
    )?;
    if let Some(path) = private_file {
        write_test_connection(&path, &link)?;
    } else if web || chrome {
        link.browser()?;
    }
    println!("Rustlings GUI at {}/", link.url);
    if web {
        println!("Keep this terminal open. Press Ctrl+C to stop.");
        loop {
            std::thread::park();
        }
    }
    #[cfg(any(target_os = "macos", windows))]
    desktop::open(app, link, storage)?;
    Ok(())
}

fn write_test_connection(path: &Path, link: &server::Connection) -> Result<()> {
    use std::io::Write;
    let mut f =
        tempfile::NamedTempFile::new_in(path.parent().context("Test file needs a directory")?)?;
    write!(f, "{}", link.invite())?;
    f.persist_noclobber(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_folder_or_nested_topic_only() {
        let temp = tempfile::tempdir().unwrap();
        let course = temp.path().join("My practice");
        let nested = course.join("exercises/01_variables");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(course.join("Cargo.toml"), "").unwrap();
        assert_eq!(from_directory(&course).unwrap(), course);
        assert_eq!(from_directory(&nested).unwrap(), course);
        assert!(from_directory(temp.path()).is_err());
    }
}
