//! Ícone na bandeja do sistema, para as luzes continuarem com a janela fechada.

use eframe::egui;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Show,
    Quit,
}

/// Pedidos que chegam de fora da janela: da bandeja e de outra cópia do programa.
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

    pub fn take(&self) -> Option<Ask> {
        self.lock().take()
    }

    /// Espera um pedido, sem gastar processador. Para quando não existe janela.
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

    /// A janela que deve acordar quando chegar um pedido.
    pub fn attach(&self, window: Option<egui::Context>) {
        self.lock().window = window;
    }

    /// Só o ícone na bandeja, sem janela à vista.
    pub fn hidden(&self) -> bool {
        self.lock().hidden
    }

    pub fn set_hidden(&self, hidden: bool) {
        self.lock().hidden = hidden;
    }
}

const OPEN: &str = "Abrir o NexRGB";
const QUIT: &str = "Sair";

/// O ícone em RGBA, com a largura e a altura.
fn icon() -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(include_bytes!("../packaging/nexrgb-bandeja.png"))
        .expect("ícone válido")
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
                item(OPEN, Ask::Show),
                ksni::MenuItem::Separator,
                item(QUIT, Ask::Quit),
            ]
        }

        fn watcher_online(&self) {
            self.ready.store(true, Ordering::SeqCst);
        }

        fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
            self.ready.store(false, Ordering::SeqCst);
            true // a bandeja pode voltar, por exemplo se o painel reiniciar
        }
    }

    pub struct Tray {
        ready: Arc<AtomicBool>,
        _handle: Handle<Item>,
    }

    impl Tray {
        pub fn new(inbox: Inbox) -> Option<Self> {
            let ready = Arc::new(AtomicBool::new(true));
            let item = Item {
                inbox,
                ready: ready.clone(),
            };
            // Ao ligar o computador, o programa pode abrir antes da bandeja.
            let handle = item
                .assume_sni_available(true)
                .spawn()
                .map_err(|e| eprintln!("sem bandeja: {e}"))
                .ok()?;
            Some(Self {
                ready,
                _handle: handle,
            })
        }

        /// Existe uma bandeja mostrando o ícone agora? Sem ela, esconder a janela a deixaria perdida.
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

    pub struct Tray(#[allow(dead_code)] TrayIcon);

    impl Tray {
        /// Só uma vez, na thread da janela e com ela já aberta: exigência do macOS.
        pub fn new(inbox: Inbox) -> Option<Self> {
            Self::build(inbox)
                .map_err(|e| eprintln!("sem bandeja: {e}"))
                .ok()
        }

        fn build(inbox: Inbox) -> Result<Self, Box<dyn std::error::Error>> {
            let open = MenuItem::new(OPEN, true, None);
            let quit = MenuItem::new(QUIT, true, None);
            let menu = Menu::with_items(&[&open, &PredefinedMenuItem::separator(), &quit])?;
            let (rgba, w, h) = icon();
            let tray = TrayIconBuilder::new()
                .with_tooltip("NexRGB")
                .with_icon(Icon::from_rgba(rgba, w, h)?)
                .with_menu(Box::new(menu))
                // No Mac o costume é o clique abrir o menu; no Windows, abrir o programa.
                .with_menu_on_left_click(cfg!(target_os = "macos"))
                .build()?;
            let (box_, quit) = (inbox.clone(), quit.id().clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                box_.post(if e.id == quit { Ask::Quit } else { Ask::Show });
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
            Ok(Self(tray))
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
    fn icone_da_bandeja() {
        let (data, w, h) = icon();
        assert!(w == h && data.len() == (w * h * 4) as usize);
    }
}
