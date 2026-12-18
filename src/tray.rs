//! System tray icon, so the lights keep running with the window closed.

use crate::i18n::{tr, trf};
use eframe::egui;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Show,
    Quit,
}

/// Requests that arrive from outside the window: from the tray and from another copy of the
/// program.
#[derive(Clone, Default)]
pub struct Inbox(Arc<(Mutex<Pending>, Condvar)>);

#[derive(Default)]
struct Pending {
    show: bool,
    quit: bool,
    hidden: bool,
    window: Option<egui::Context>,
}

impl Pending {
    fn take(&mut self) -> Option<Ask> {
        let show = std::mem::take(&mut self.show);
        if std::mem::take(&mut self.quit) {
            Some(Ask::Quit)
        } else {
            show.then_some(Ask::Show)
        }
    }
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn post(&self, ask: Ask) {
        let window = {
            let mut p = self.lock();
            match ask {
                Ask::Show => p.show = true,
                Ask::Quit => p.quit = true,
            }
            p.window.clone()
        };
        self.0.1.notify_all();
        if let Some(w) = window {
            w.request_repaint();
        }
    }

    /// Takes the pending request, if any. Quit wins over show, and an old show request is not kept.
    pub fn take(&self) -> Option<Ask> {
        self.lock().take()
    }

    /// Waits for a request without using the processor. Meant for when there is no window.
    #[cfg(target_os = "linux")]
    pub fn wait(&self) -> Ask {
        let mut p = self.lock();
        loop {
            if let Some(a) = p.take() {
                return a;
            }
            p = self.0.1.wait(p).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The window that should be woken up when a request arrives.
    pub fn attach(&self, window: Option<egui::Context>) {
        self.lock().window = window;
    }

    /// Returns whether only the tray icon exists, with no window in sight.
    pub fn hidden(&self) -> bool {
        self.lock().hidden
    }

    pub fn set_hidden(&self, hidden: bool) {
        self.lock().hidden = hidden;
    }
}

fn open_label() -> &'static str {
    tr("Open NexRGB", "Abrir o NexRGB", "Abrir NexRGB")
}

fn no_tray(e: &dyn std::fmt::Display) -> String {
    trf!("no tray: {e}", "sem bandeja: {e}", "sin bandeja: {e}")
}

pub fn quit_label() -> &'static str {
    tr("Quit", "Sair", "Salir")
}

/// Returns the icon in RGBA, with its width and height.
fn icon() -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(include_bytes!("../packaging/nexrgb-bandeja.png"))
        .expect("valid icon")
        .into_rgba8();
    let (w, h) = img.dimensions();
    (img.into_raw(), w, h)
}

#[cfg(target_os = "linux")]
pub use linux::Tray;
#[cfg(not(target_os = "linux"))]
pub use others::Tray;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::StandardItem;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    struct Item {
        inbox: Inbox,
        ready: Arc<AtomicBool>,
    }

    impl ksni::Tray for Item {
        fn id(&self) -> String {
            "nexrgb".into()
        }

        fn title(&self) -> String {
            "NexRGB".into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let (mut data, w, h) = icon();
            data.as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p.rotate_right(1)); // RGBA -> ARGB
            vec![ksni::Icon {
                width: w as i32,
                height: h as i32,
                data,
            }]
        }

        fn activate(&mut self, _: i32, _: i32) {
            self.inbox.post(Ask::Show);
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            let item = |label: &str, ask: Ask| {
                StandardItem {
                    label: label.into(),
                    activate: Box::new(move |t: &mut Self| t.inbox.post(ask)),
                    ..Default::default()
                }
                .into()
            };
            vec![
                item(open_label(), Ask::Show),
                ksni::MenuItem::Separator,
                item(quit_label(), Ask::Quit),
            ]
        }

        fn watcher_online(&self) {
            self.ready.store(true, Ordering::SeqCst);
        }

        fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
            self.ready.store(false, Ordering::SeqCst);
            true // the tray may come back, for example if the panel restarts
        }
    }

    pub struct Tray {
        ready: Arc<AtomicBool>,
        handle: Handle<Item>,
    }

    impl Tray {
        pub fn new(inbox: Inbox) -> Option<Self> {
            let ready = Arc::new(AtomicBool::new(true));
            let item = Item {
                inbox,
                ready: ready.clone(),
            };
            // When the computer starts, the program may open before the tray.
            let handle = item
                .assume_sni_available(true)
                .spawn()
                .map_err(|e| eprintln!("{}", no_tray(&e)))
                .ok()?;
            Some(Self { ready, handle })
        }

        /// The menu labels follow the current language: asks the panel to read them again.
        ///
        /// The update waits for the tray service, which can take long while a panel registers
        /// it, so it runs on a short-lived thread and a stuck panel never freezes the window.
        pub fn refresh(&self) {
            let handle = self.handle.clone();
            std::thread::spawn(move || handle.update(|_| {}));
        }

        /// Returns whether a tray is showing the icon right now. Without one, hiding the window
        /// would leave it lost.
        pub fn ready(&self) -> bool {
            self.ready.load(Ordering::SeqCst)
        }

        pub fn ready_within(&self, limit: Duration) -> bool {
            let end = Instant::now() + limit;
            while !self.ready() {
                if Instant::now() >= end {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            true
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod others {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub struct Tray {
        _icon: TrayIcon,
        open: MenuItem,
        quit: MenuItem,
    }

    impl Tray {
        /// Only once, on the window thread and with it already open: a macOS requirement.
        pub fn new(inbox: Inbox) -> Option<Self> {
            Self::build(inbox)
                .map_err(|e| eprintln!("{}", no_tray(&e)))
                .ok()
        }

        fn build(inbox: Inbox) -> Result<Self, Box<dyn std::error::Error>> {
            let open = MenuItem::new(open_label(), true, None);
            let quit = MenuItem::new(quit_label(), true, None);
            let menu = Menu::with_items(&[&open, &PredefinedMenuItem::separator(), &quit])?;
            let (rgba, w, h) = icon();
            let tray = TrayIconBuilder::new()
                .with_tooltip("NexRGB")
                .with_icon(Icon::from_rgba(rgba, w, h)?)
                .with_menu(Box::new(menu))
                // On the Mac the custom is for a click to open the menu; on Windows, to open the
                // program.
                .with_menu_on_left_click(cfg!(target_os = "macos"))
                .build()?;
            let (box_, quit_id) = (inbox.clone(), quit.id().clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                box_.post(if e.id == quit_id {
                    Ask::Quit
                } else {
                    Ask::Show
                });
            })));
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                let up = |b, s| b == MouseButton::Left && s == MouseButtonState::Up;
                if cfg!(windows)
                    && let TrayIconEvent::Click {
                        button,
                        button_state,
                        ..
                    } = e
                    && up(button, button_state)
                {
                    inbox.post(Ask::Show);
                }
            }));
            Ok(Self {
                _icon: tray,
                open,
                quit,
            })
        }

        /// The menu labels follow the current language.
        pub fn refresh(&self) {
            self.open.set_text(open_label());
            self.quit.set_text(quit_label());
        }

        pub fn ready(&self) -> bool {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sair_vale_mais_que_abrir() {
        let b = Inbox::default();
        assert_eq!(b.take(), None);
        b.post(Ask::Quit);
        b.post(Ask::Show);
        assert_eq!(b.take(), Some(Ask::Quit));
        assert_eq!(b.take(), None, "o pedido antigo de abrir não fica guardado");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn o_pedido_acorda_quem_espera() {
        let b = Inbox::default();
        let other = b.clone();
        let t = std::thread::spawn(move || other.wait());
        b.post(Ask::Show);
        assert_eq!(t.join().unwrap(), Ask::Show);
    }

    #[test]
    fn menu_da_bandeja_nos_tres_idiomas() {
        use crate::i18n::{Lang, set};
        let labels = |l| {
            set(Some(l));
            (open_label(), quit_label())
        };
        assert_eq!(labels(Lang::En), ("Open NexRGB", "Quit"));
        assert_eq!(labels(Lang::Pt), ("Abrir o NexRGB", "Sair"));
        assert_eq!(labels(Lang::Es), ("Abrir NexRGB", "Salir"));
        set(Some(Lang::En));
    }

    #[test]
    fn icone_da_bandeja() {
        let (data, w, h) = icon();
        assert!(w == h && data.len() == (w * h * 4) as usize);
    }
}
