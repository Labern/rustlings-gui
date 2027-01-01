use crate::{server::Connection, session::Session, updates};
use anyhow::Result;
#[cfg(target_os = "macos")]
use muda::{
    Menu, MenuEvent, MenuItem, PredefinedMenuItem as Standard, Submenu,
    accelerator::{Accelerator, Code, Modifiers},
};
use std::{fs, path::PathBuf, sync::Arc, thread, time::Duration};
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowBuilderExtMacOS;
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Theme, WindowBuilder},
};
use wry::WebViewBuilder;

#[cfg(target_os = "macos")]
fn dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    // Cargo installs a standalone executable without an app bundle or Info.plist.
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let data = NSData::with_bytes(include_bytes!("../icons/rustlings-gui.icns"));
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // The setter requires a non-null image on the application thread.
        unsafe { app.setApplicationIconImage(Some(&image)) }
    }
}

#[cfg(target_os = "macos")]
fn item(id: &str, title: &str, shortcut: Option<Code>) -> MenuItem {
    MenuItem::with_id(
        id,
        title,
        true,
        shortcut.map(|key| Accelerator::new(Modifiers::META, key)),
    )
}
#[cfg(target_os = "macos")]
fn menus() -> Result<(Menu, MenuItem)> {
    let check = item("check", "Check for Updates…", None);
    let app = Submenu::with_items(
        "Rustlings GUI",
        true,
        &[
            &Standard::about(Some("About Rustlings GUI"), None),
            &check,
            &Standard::separator(),
            &Standard::hide(None),
            &Standard::hide_others(None),
            &Standard::show_all(None),
            &Standard::separator(),
            &item("close", "Quit Rustlings GUI", Some(Code::KeyQ)),
        ],
    )?;
    let file = Submenu::with_items(
        "File",
        true,
        &[
            &item("save", "Save and Check", Some(Code::KeyS)),
            &item("code", "Open in VS Code", None),
            &item("browser", "Open in Browser", None),
            &Standard::separator(),
            &item("close", "Close Window", Some(Code::KeyW)),
        ],
    )?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &item("undo", "Undo", Some(Code::KeyZ)),
            &MenuItem::with_id(
                "redo",
                "Redo",
                true,
                Some(Accelerator::new(
                    Modifiers::META | Modifiers::SHIFT,
                    Code::KeyZ,
                )),
            ),
            &Standard::separator(),
            &Standard::cut(None),
            &Standard::copy(None),
            &Standard::paste(None),
            &Standard::select_all(None),
        ],
    )?;
    let window = Submenu::with_items(
        "Window",
        true,
        &[
            &Standard::minimize(None),
            &Standard::zoom(None),
            &Standard::fullscreen(None),
        ],
    )?;
    let help = Submenu::with_items("Help", true, &[&item("help", "Rustlings GUI Manual", None)])?;
    let menu = Menu::with_items(&[&app, &file, &edit, &window, &help])?;
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    help.set_as_help_menu_for_nsapp();
    Ok((menu, check))
}

pub fn open(session: Arc<Session>, link: Arc<Connection>, storage: PathBuf) -> Result<()> {
    let el = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = el.create_proxy();
    #[cfg(target_os = "macos")]
    let port = proxy.clone();
    let geometry = storage.join("window.json");
    let saved = fs::read(&geometry)
        .ok()
        .and_then(|v| serde_json::from_slice::<[f64; 4]>(&v).ok());
    let builder = WindowBuilder::new()
        .with_title("Rustlings")
        .with_theme(Some(Theme::Dark))
        .with_maximized(true)
        .with_min_inner_size(LogicalSize::new(790.0, 440.0));
    #[cfg(windows)]
    let mut builder = {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        use tao::window::Icon;
        builder
            .with_decorations(false)
            .with_window_icon(Icon::from_resource(1, Some((16, 16).into())).ok())
            .with_taskbar_icon(Icon::from_resource(1, Some((64, 64).into())).ok())
    };
    #[cfg(target_os = "macos")]
    let mut builder = builder
        .with_automatic_window_tabbing(false)
        .with_title_hidden(true)
        .with_titlebar_transparent(true)
        .with_fullsize_content_view(true);
    let monitor = el.primary_monitor();
    let (width, height) = monitor
        .as_ref()
        .map(|m| {
            let sz = m.size().to_logical::<f64>(m.scale_factor());
            (sz.width, sz.height)
        })
        .unwrap_or((1440., 900.));
    let (w, h) = ((width - 80.).min(1500.), (height - 140.).min(940.));
    if let Some([x, y, w, h]) = saved.filter(|[x, y, w, h]| {
        *w >= 790. && *h >= 440. && *x >= 0. && *y >= 0. && x + w <= width + 1. && y + h <= height
    }) {
        builder = builder
            .with_position(LogicalPosition::new(x, y))
            .with_inner_size(LogicalSize::new(w, h));
    } else {
        builder = builder
            .with_position(LogicalPosition::new(
                ((width - w) / 2.).max(0.),
                ((height - h) / 2.).max(25.),
            ))
            .with_inner_size(LogicalSize::new(w, h));
    }
    let window = builder.build(&el)?;
    #[cfg(target_os = "macos")]
    let (menu, check) = menus()?;
    #[cfg(target_os = "macos")]
    MenuEvent::set_event_handler(Some(Arc::new(move |e| {
        let _ = port.send_event(e.id.0);
    })));
    let origin = link.url.clone();
    let messages = proxy.clone();
    #[cfg(target_os = "macos")]
    let view = WebViewBuilder::new();
    #[cfg(windows)]
    let mut web_context = wry::WebContext::new(Some(storage.join("WebView")));
    #[cfg(windows)]
    let view = {
        use wry::WebViewBuilderExtWindows;
        WebViewBuilder::new_with_web_context(&mut web_context).with_browser_accelerator_keys(false)
    };
    let view = view
        .with_url(&link.url)
        .with_background_color((13, 17, 23, 255))
        .with_initialization_script(format!(
            "window.nativeKey={}",
            serde_json::to_string(&link.key)?
        ))
        .with_devtools(false)
        .with_navigation_handler(move |url| {
            if url == "mailto:help@paradoxica.co.uk?subject=RUSTLINGS%20GUI%20Feedback" {
                let _ = crate::server::external(&url);
                return false;
            }
            url == origin || url == format!("{origin}/")
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            let _ = messages.send_event(req.body().to_owned());
        })
        .build(&window)?;
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(2));
        while proxy.send_event("auto".into()).is_ok() {
            thread::sleep(Duration::from_secs(120));
        }
    });
    let mut zoom = 100;
    let mut dirty = false;
    let mut offered = String::new();
    el.run(move |event, _, control| {
        #[cfg(target_os = "macos")]
        let _keep_menu = &menu;
        *control = ControlFlow::Wait;
        let call = |cmd: &str, arg: &str| {
            let _ = view.evaluate_script(&format!(
                "window.command?.({:?},{})",
                cmd,
                serde_json::to_string(arg).unwrap()
            ));
        };
        let cmd = match event {
            Event::NewEvents(StartCause::Init) => {
                #[cfg(target_os = "macos")]
                if !crate::bundled() {
                    dock_icon();
                }
                window.set_focus();
                return;
            }
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => {
                window.set_minimized(false);
                window.set_visible(true);
                window.set_focus();
                return;
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => "close".to_owned(),
            Event::UserEvent(cmd) => cmd,
            Event::LoopDestroyed => {
                session.stop();
                return;
            }
            _ => return,
        };
        let mut quit = false;
        match cmd.as_str() {
            "drag" => {
                let _ = window.drag_window();
            }
            "minimize" => window.set_minimized(true),
            "zoom" => window.set_maximized(!window.is_maximized()),
            "zoom-in" | "zoom-out" => {
                let next = (zoom + if cmd == "zoom-in" { 10 } else { -10 }).clamp(70, 200);
                let factor = f64::from(next) / 100.0;
                if view.zoom(factor).is_ok() {
                    zoom = next;
                    call("zoomed", &factor.to_string());
                }
            }
            s if s.starts_with("link:") => {
                let url = &s[5..];
                let is_official = matches!(
                    url,
                    "https://rustlings.rust-lang.org/" | "https://rust-lang.org/"
                );
                let is_reference = session.course.lessons.iter().any(|l| l.reference == url);
                if (is_official || is_reference) && crate::server::external(url).is_err() {
                    call("error", "Could not open this page in a browser.");
                }
            }
            "browser" => {
                if let Err(e) = link.browser() {
                    call("error", &e.to_string())
                }
            }
            "dirty" => dirty = true,
            "clean" => dirty = false,
            "close" if !dirty => quit = true,
            "quit" => quit = true,
            "close" | "undo" | "redo" | "save" | "code" | "help" => call(&cmd, ""),
            "check" | "auto" => {
                if let Some(candidate) = updates::available(&storage) {
                    let version = candidate.version.to_string();
                    #[cfg(target_os = "macos")]
                    check.set_text(format!("Update to {version}…"));
                    call("available", &version);
                    if cmd == "check"
                        || (offered != version
                            && fs::read_to_string(storage.join("offered")).ok().as_ref()
                                != Some(&version))
                    {
                        offered = version.clone();
                        let _ = fs::create_dir_all(&storage);
                        let _ = fs::write(storage.join("offered"), &version);
                        call("offer", &version);
                    }
                } else if cmd == "check" {
                    call("current", "");
                }
            }
            "update" if !dirty => match updates::install(&storage, &offered) {
                Ok(()) => {
                    #[cfg(windows)]
                    let _ = std::process::Command::new(std::env::current_exe().unwrap())
                        .arg("--relaunch")
                        .arg("--workspace")
                        .arg(&session.course.root)
                        .spawn();
                    quit = true;
                }
                Err(e) => call("error", &format!("{e:#}")),
            },
            s if s.starts_with("title:") => window.set_title(&format!("{} — Rustlings", &s[6..])),
            _ => (),
        }
        if quit {
            // Remember only the size to restore when leaving maximised mode.
            if !window.is_maximized()
                && !window.is_minimized()
                && window.fullscreen().is_none()
                && let Ok(point) = window.outer_position()
            {
                let p = point.to_logical::<f64>(window.scale_factor());
                let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                let _ = fs::create_dir_all(&storage);
                let _ = fs::write(
                    &geometry,
                    serde_json::to_vec(&[p.x, p.y, size.width, size.height]).unwrap(),
                );
            }
            session.stop();
            *control = ControlFlow::Exit;
        }
    })
}
