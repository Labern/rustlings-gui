use crate::session::Session;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    thread,
};
use tiny_http::{Header, Method, Request, Response, Server};

fn random() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("OS randomness");
    URL_SAFE_NO_PAD.encode(bytes)
}

pub struct Connection {
    pub url: String,
    pub key: String,
    invitation: Mutex<Option<String>>,
}

impl Connection {
    pub fn invite(&self) -> String {
        let pin = random();
        *self.invitation.lock().unwrap() = Some(pin.clone());
        format!("{}/#connect={}", self.url, pin)
    }
    pub fn browser(&self) -> Result<()> {
        external(&self.invite())
    }
}
#[cfg(windows)]
pub fn external(url: &str) -> Result<()> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let target: Vec<u16> = url.encode_utf16().chain([0]).collect();
    // ShellExecuteW receives an app-generated local URL or an approved resource link.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(result as isize > 32, "Could not open the default browser");
    Ok(())
}
#[cfg(not(windows))]
pub fn external(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("/usr/bin/open");
    #[cfg(target_os = "macos")]
    if !url.starts_with("mailto:") {
        cmd.args(["-a", "Google Chrome"]);
    }
    #[cfg(not(target_os = "macos"))]
    let mut cmd = Command::new("xdg-open");
    ensure!(
        cmd.arg(url)
            .status()
            .context("Install a browser and xdg-utils to open the interface")?
            .success(),
        "Unable to open the browser"
    );
    Ok(())
}

fn pairing_key(storage: Option<&Path>) -> Result<String> {
    let Some(dir) = storage else {
        return Ok(random());
    };
    let path = dir.join("connection");
    if let Ok(key) = fs::read_to_string(&path)
        && key.len() == 43
    {
        return Ok(key);
    }
    fs::create_dir_all(dir)?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    let key = random();
    f.write_all(key.as_bytes())?;
    f.persist(path)?;
    Ok(key)
}

pub fn start(
    session: Arc<Session>,
    port: u16,
    allow_fallback: bool,
    storage: Option<&Path>,
) -> Result<Arc<Connection>> {
    use std::net::TcpListener;
    // Another copy of the Mac app may still own the usual port. Respect explicit --port.
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Err(e) if allow_fallback && e.kind() == std::io::ErrorKind::AddrInUse => {
            TcpListener::bind(("127.0.0.1", 0))?
        }
        result => result.with_context(|| format!("Could not listen on 127.0.0.1:{port}"))?,
    };
    let storage = storage.filter(|_| listener.local_addr().is_ok_and(|a| a.port() == port));
    let server =
        Arc::new(Server::from_listener(listener, None).map_err(|e| anyhow::anyhow!("{e}"))?);
    let link = Arc::new(Connection {
        url: format!("http://{}", server.server_addr()),
        key: pairing_key(storage)?,
        invitation: Mutex::new(None),
    });
    // Only the two long polls block. Keep other actions independent of compiler output.
    for _ in 0..8 {
        let server = server.clone();
        let app = session.clone();
        let conn = link.clone();
        thread::spawn(move || {
            for req in server.incoming_requests() {
                serve(req, &conn, &app)
            }
        });
    }
    Ok(link)
}

fn header<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn respond(req: Request, code: u16, mime: &str, body: impl Into<Vec<u8>>) {
    let mut res = Response::from_data(body.into()).with_status_code(code);
    for (k, v) in [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        (
            "Content-Security-Policy",
            "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; script-src 'self'; connect-src 'self'",
        ),
    ] {
        res.add_header(Header::from_bytes(k, v).unwrap());
    }
    let _ = req.respond(res);
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Action {
    Poll {
        revision: u64,
        file_revision: u64,
        cursor: u64,
    },
    Save {
        path: String,
        base: String,
        text: String,
    },
    Key {
        key: String,
    },
    Resize {
        cols: u16,
        rows: u16,
    },
    Course,
    Jump {
        index: usize,
        from: String,
    },
    Restart,
    Stop,
    Solution,
    #[cfg(target_os = "linux")]
    Updates {
        manual: bool,
    },
    #[cfg(target_os = "linux")]
    Install {
        version: String,
    },
    Code,
}

fn action(req: &mut Request, app: &Arc<Session>) -> Result<Value> {
    const MAX: usize = 6 * 1024 * 1024 + 4096;
    ensure!(
        req.body_length().is_some_and(|n| n <= MAX),
        "Invalid request length"
    );
    let mut body = Vec::new();
    req.as_reader().read_to_end(&mut body)?;
    match serde_json::from_slice(&body).context("Invalid request")? {
        Action::Poll {
            revision,
            file_revision,
            cursor,
        } => {
            return Ok(serde_json::to_value(app.poll(
                revision,
                file_revision,
                cursor,
            ))?);
        }
        Action::Save { path, base, text } => app.save(&path, &base, &text)?,
        Action::Key { key } => app.input(&key)?,
        Action::Resize { cols, rows } => app.resize(cols, rows)?,
        Action::Course => {
            return Ok(json!({"lessons":app.course.lessons, "portable":cfg!(target_os="linux")}));
        }
        Action::Jump { index, from } => app.jump(index, &from)?,
        Action::Restart => app.restart()?,
        Action::Stop => app.stop(),
        Action::Solution => return Ok(json!({"text":app.solution()?})),
        #[cfg(target_os = "linux")]
        Action::Updates { manual } => {
            let dir = crate::updates::storage(&std::env::home_dir().context("No home folder")?);
            let Some(c) = crate::updates::available(&dir) else {
                return Ok(json!({}));
            };
            let version = c.version.to_string();
            let flag = dir.join("offered");
            let show = manual || fs::read_to_string(&flag).ok().as_ref() != Some(&version);
            if show {
                let _ = fs::write(flag, &version);
            }
            return Ok(json!({"version":version,"show":show}));
        }
        #[cfg(target_os = "linux")]
        Action::Install { version } => {
            let dir = crate::updates::storage(&std::env::home_dir().context("No home folder")?);
            crate::updates::install(&dir, &version)?;
        }
        Action::Code => {
            #[cfg(target_os = "macos")]
            let mut cmd = {
                let mut c = Command::new("/usr/bin/open");
                c.args(["-a", "Visual Studio Code"]);
                c
            };
            #[cfg(not(any(target_os = "macos", windows)))]
            let mut cmd = Command::new("code");
            #[cfg(windows)]
            {
                let exe = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
                    .iter()
                    .filter_map(std::env::var_os)
                    .flat_map(|dir| {
                        [
                            "Programs/Microsoft VS Code/Code.exe",
                            "Microsoft VS Code/Code.exe",
                        ]
                        .map(|f| Path::new(&dir).join(f))
                    })
                    .find(|p| p.is_file())
                    .context("Install Visual Studio Code to open this file.")?;
                let mut command = Command::new(exe);
                command.arg(app.current_path()?).spawn()?;
                return Ok(json!({"ok":true}));
            };
            #[cfg(not(windows))]
            if !cmd
                .arg(app.current_path()?)
                .status()
                .context("Cannot open Visual Studio Code")?
                .success()
            {
                anyhow::bail!("Could not open Visual Studio Code");
            }
        }
    }
    Ok(json!({"ok":true}))
}

fn serve(mut req: Request, conn: &Connection, app: &Arc<Session>) {
    let forbidden = |req| {
        respond(
            req,
            403,
            "application/json",
            br#"{"error":"Run rustlings-gui again from your course folder to reconnect."}"#,
        )
    };
    if header(&req, "Host") != Some(&conn.url[7..]) {
        return forbidden(req);
    }
    if req.method() == &Method::Get {
        let (mime, data): (&str, &[u8]) = match req.url() {
            "/" => (
                "text/html; charset=utf-8",
                include_bytes!("../ui/index.html"),
            ),
            "/app.js" => (
                "text/javascript; charset=utf-8",
                include_bytes!("../dist/app.js"),
            ),
            "/app.css" => ("text/css; charset=utf-8", include_bytes!("../dist/app.css")),
            "/font.woff2" => ("font/woff2", include_bytes!("../ui/dm-sans.woff2")),
            "/manual" => ("text/plain; charset=utf-8", include_bytes!("../MANUAL.md")),
            "/favicon.ico" => ("image/x-icon", include_bytes!("../icons/rustlings-gui.ico")),
            _ => return respond(req, 404, "text/plain", "Not found"),
        };
        return respond(req, 200, mime, data);
    }
    if req.method() != &Method::Post || header(&req, "Origin") != Some(&conn.url) {
        return forbidden(req);
    }
    let key = header(&req, "X-Session").unwrap_or("");
    if req.url() == "/connect" {
        let mut pin = conn.invitation.lock().unwrap();
        if pin.as_deref() != Some(key) {
            return forbidden(req);
        }
        pin.take();
        return respond(
            req,
            200,
            "application/json",
            json!({"key":conn.key}).to_string(),
        );
    }
    if req.url() != "/api" || key != conn.key {
        return forbidden(req);
    }
    match action(&mut req, app) {
        Ok(v) => respond(req, 200, "application/json", v.to_string()),
        Err(e) => respond(
            req,
            409,
            "application/json",
            json!({"error":format!("{e:#}")}).to_string(),
        ),
    }
}
