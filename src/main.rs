//! NexRGB: controle de LEDs do PC, sem conta e sem internet.

// No Windows, sem uma janela preta de terminal atrás do programa.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod autostart;
mod bundle;
mod effects;
mod engine;
mod model;
mod openrgb;
mod sensors;
mod single;
mod tray;
mod ui;

use eframe::egui;
use std::cell::RefCell;
use std::rc::Rc;

fn main() -> eframe::Result {
    let mut shot = None;
    let mut view = ui::View::Map;
    let mut port = engine::DEFAULT_PORT;
    let mut login = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => {
                let Some(f) = args.next() else {
                    eprintln!("uso: nexrgb --screenshot <arquivo.png>");
                    std::process::exit(2);
                };
                shot = Some(std::path::PathBuf::from(f));
            }
            "--tela" => view = args.next().map(|n| ui::View::from_name(&n)).unwrap_or(view),
            autostart::LOGIN_ARG => login = true,
            "--porta" => port = args.next().and_then(|p| p.parse().ok()).unwrap_or(port),
            _ => eprintln!("opção desconhecida: {a}"),
        }
    }

    // O modo de foto não mexe nas luzes, então pode rodar ao lado de uma cópia aberta.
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
                eprintln!("não consegui abrir: {e}");
                std::process::exit(1);
            }
        }
    }
    let photo = shot.is_some();
    if photo {
        // No Wayland, uma janela coberta ou com a tela bloqueada para de desenhar e a
        // foto nunca sai. Pelo X11 (XWayland) ela sai sempre.
        #[cfg(target_os = "linux")]
        if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
            // SAFETY: ainda não existe nenhuma outra thread neste ponto.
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
                .expect("ícone válido"),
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
