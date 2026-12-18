//! NexRGB: PC LED control, with no account and no internet.

// On Windows, no black terminal window behind the program.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod autostart;
mod bundle;
mod effects;
mod engine;
mod i18n;
mod model;
mod openrgb;
mod sensors;
mod single;
mod tray;
mod ui;

use eframe::egui;
use i18n::{tr, trf};
use std::cell::RefCell;
use std::rc::Rc;

fn main() -> eframe::Result {
    // Before anything can print: only the language is taken from this first read.
    i18n::set(model::Project::load().language);
    let mut shot = None;
    let mut view = ui::View::Map;
    let mut port = engine::DEFAULT_PORT;
    let mut login = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => {
                let Some(f) = args.next() else {
                    eprintln!(
                        "{}",
                        tr(
                            "usage: nexrgb --screenshot <file.png>",
                            "uso: nexrgb --screenshot <arquivo.png>",
                            "uso: nexrgb --screenshot <archivo.png>"
                        )
                    );
                    std::process::exit(2);
                };
                shot = Some(std::path::PathBuf::from(f));
            }
            "--tela" => view = args.next().map(|n| ui::View::from_name(&n)).unwrap_or(view),
            autostart::LOGIN_ARG => login = true,
            "--porta" => port = args.next().and_then(|p| p.parse().ok()).unwrap_or(port),
            _ => eprintln!(
                "{}",
                trf!(
                    "unknown option: {a}",
                    "opção desconhecida: {a}",
                    "opción desconocida: {a}"
                )
            ),
        }
    }

    // Screenshot mode does not touch the lights, so it can run next to an open copy.
    let (mut only, mut reconnect) = (None, false);
    if shot.is_none()
        && let Some(dir) = single::dir()
    {
        match single::claim(&dir, login) {
            Ok(single::Claim::Open {
                only: o,
                reconnect: r,
            }) => (only, reconnect) = (Some(o), r),
            Ok(single::Claim::AlreadyOpen) => return Ok(()),
            Err(e) => {
                eprintln!(
                    "{}",
                    trf!(
                        "couldn't start: {e}",
                        "não consegui abrir: {e}",
                        "no pude abrir el programa: {e}"
                    )
                );
                std::process::exit(1);
            }
        }
    }
    // Read the project only now. Taking over from an open copy can wait while it saves and exits,
    // so a copy read before the claim would be stale and would overwrite that last save. The
    // language is set again because the other copy may have changed it meanwhile.
    let project = model::Project::load();
    i18n::set(project.language);
    let photo = shot.is_some();
    if photo {
        // On Wayland, a covered window, or one on a locked screen, stops drawing and the screenshot
        // never comes out. Through X11 (XWayland) it always does.
        #[cfg(target_os = "linux")]
        if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
            // SAFETY: no other thread exists yet at this point.
            unsafe {
                std::env::remove_var("WAYLAND_DISPLAY");
                std::env::remove_var("WAYLAND_SOCKET");
            }
        }
    }
    let app = Rc::new(RefCell::new(ui::App::new(ui::Opening {
        shot,
        view,
        port,
        login,
        reconnect,
        only,
        project,
    })));
    let window = || {
        let app = app.clone();
        let create = move |cc: &eframe::CreationContext| {
            app.borrow_mut().attach(&cc.egui_ctx);
            Ok(Box::new(ui::Window(app)) as Box<dyn eframe::App>)
        };
        eframe::run_native("NexRGB", options(photo), Box::new(create))
    };
    #[cfg(target_os = "linux")]
    let result = {
        let mut result = Ok(());
        let mut open = !app.borrow_mut().starts_in_tray();
        loop {
            if open {
                result = window();
            }
            if result.is_err() || !app.borrow_mut().rest_in_tray() {
                break result;
            }
            open = true;
        }
    };
    #[cfg(not(target_os = "linux"))]
    let result = window();
    app.borrow_mut().finish();
    result
}

fn options(photo: bool) -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("NexRGB")
        .with_app_id("nexrgb")
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../packaging/nexrgb.png"))
                .expect("valid icon"),
        )
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([1000.0, 640.0]);
    if photo {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if photo {
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        options.event_loop_builder = Some(Box::new(|b| {
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    options
}
