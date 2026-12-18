//! The program's screens.

use crate::autostart;
use crate::effects::{EFFECTS, EffectCfg, Group, hsv, info};
use crate::engine::{self, Cmd, Handle, Status};
use crate::i18n::{self, Lang, Message, Text, leds, tr, trf};
use crate::model::{
    Cell, Device, Kind, MAP_H, MAP_W, NO_CONFIG_DIR, Project, Rgb, Scene, Shape as ZoneShape,
    ZoneCfg, key_label, load_known_devices, sample_devices, zone_cells,
};
use crate::sensors::Readings;
use crate::single::Reply;
use crate::tray::{Ask, Inbox, Tray};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Frame, Id, Layout,
    Margin, Panel, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Slider, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand, pos2, vec2,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const BG: Color32 = Color32::from_rgb(18, 19, 23);
const PANEL: Color32 = Color32::from_rgb(25, 27, 32);
const CARD: Color32 = Color32::from_rgb(33, 35, 42);
const CARD_HI: Color32 = Color32::from_rgb(43, 46, 55);
const LINE: Color32 = Color32::from_rgb(52, 55, 65);
const TEXT: Color32 = Color32::from_rgb(234, 234, 238);
const DIM: Color32 = Color32::from_rgb(160, 163, 175);
const ACCENT: Color32 = Color32::from_rgb(255, 176, 84);
const ON_ACCENT: Color32 = Color32::from_rgb(38, 24, 8);
const GOOD: Color32 = Color32::from_rgb(112, 214, 148);
const BAD: Color32 = Color32::from_rgb(255, 128, 118);

const PALETTES: &[(Text, &[Rgb])] = &[
    (
        Text::new("Sunset", "Pôr do sol", "Atardecer"),
        &[[255, 60, 120], [255, 170, 50], [90, 60, 255]],
    ),
    (
        Text::new("Ice", "Gelo", "Hielo"),
        &[[20, 60, 160], [90, 200, 255], [230, 250, 255]],
    ),
    (
        Text::new("Forest", "Floresta", "Bosque"),
        &[[10, 70, 40], [60, 200, 90], [210, 230, 90]],
    ),
    (
        Text::new("Neon", "Neon", "Neón"),
        &[[255, 0, 140], [0, 240, 255], [140, 0, 255]],
    ),
    (
        Text::new("Embers", "Brasa", "Brasas"),
        &[[120, 10, 0], [255, 80, 0], [255, 220, 90]],
    ),
    (
        Text::new("Candy", "Doce", "Dulce"),
        &[[255, 130, 190], [150, 190, 255], [180, 255, 210]],
    ),
];

const QUICK: &[Rgb] = &[
    [255, 255, 255],
    [255, 0, 0],
    [255, 110, 0],
    [255, 210, 0],
    [60, 230, 60],
    [0, 210, 170],
    [0, 160, 255],
    [40, 60, 255],
    [150, 50, 255],
    [255, 50, 170],
    [0, 0, 0],
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Map,
    Effects,
    Devices,
    Paint,
    Scenes,
    Settings,
}

impl View {
    /// The view, its name on screen and its name on the command line (`--tela`), which
    /// never changes with the language.
    const ALL: [(View, Text, &'static str); 6] = [
        (View::Map, Text::new("Map", "Mapa", "Mapa"), "mapa"),
        (
            View::Effects,
            Text::new("Effects", "Efeitos", "Efectos"),
            "efeitos",
        ),
        (
            View::Devices,
            Text::new("Devices", "Aparelhos", "Dispositivos"),
            "aparelhos",
        ),
        (
            View::Paint,
            Text::new("Paint LEDs", "Pintar LEDs", "Pintar LED"),
            "pintar",
        ),
        (
            View::Scenes,
            Text::new("Scenes", "Cenas", "Escenas"),
            "cenas",
        ),
        (
            View::Settings,
            Text::new("Settings", "Ajustes", "Ajustes"),
            "ajustes",
        ),
    ];
    /// Returns the view with the given command-line name; an unknown name gives the map.
    pub fn from_name(n: &str) -> Self {
        Self::ALL
            .iter()
            .find(|v| v.2 == n)
            .map_or(View::Map, |v| v.0)
    }
    /// The name on screen, in the current language.
    fn title(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|v| v.0 == self)
            .map_or("", |v| v.1.get())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Brush,
    Eraser,
    Picker,
}

struct Shot {
    path: PathBuf,
    frames: u32,
    began: Instant,
    /// 0 waiting, 1 saved, 2 failed.
    state: Arc<AtomicU8>,
}

/// How the program was opened.
pub struct Opening {
    /// File to save a screenshot of the window to. When set, nothing is connected and the program
    /// closes once the image is saved.
    pub shot: Option<PathBuf>,
    pub view: View,
    /// Port of the OpenRGB server.
    pub port: u16,
    /// Opened by the system, when the computer starts.
    pub login: bool,
    /// Took the place of a copy that was controlling the lights.
    pub reconnect: bool,
    /// Keeps this the only open copy and listens for other copies being opened.
    pub only: Option<crate::single::Only>,
    /// The saved settings, already read.
    pub project: Project,
}

/// What the settings screen shows about starting with the computer.
struct Startup {
    dir: Option<PathBuf>,
    on: bool,
    rivals: Vec<String>,
    error: Option<Message>,
    read_at: Instant,
}

impl Startup {
    fn new(dir: Option<PathBuf>) -> Self {
        let mut s = Self {
            dir,
            on: false,
            rivals: vec![],
            error: None,
            read_at: Instant::now(),
        };
        s.read();
        s
    }

    fn read(&mut self) {
        self.read_at = Instant::now();
        if let Some(d) = &self.dir {
            self.on = autostart::is_on(d);
            self.rivals = autostart::rivals(d);
        }
    }

    fn set(&mut self, on: bool) {
        self.error = match &self.dir {
            Some(d) => autostart::this_program()
                .and_then(|exe| autostart::set(d, &exe, on))
                .err(),
            None => Some(NO_CONFIG_DIR.into()),
        };
        self.read();
    }
}

/// The permission to reach the lights, which on Linux an AppImage cannot install on its own.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct Permission {
    missing: bool,
    asking: Option<std::thread::JoinHandle<Result<(), Message>>>,
    error: Option<Message>,
}

pub struct App {
    engine: Handle,
    tx: Sender<Cmd>,
    thread: Option<std::thread::JoinHandle<()>>,
    // Copy of what the engine published, renewed every frame.
    devices: Arc<Vec<Device>>,
    frame: Vec<Vec<Rgb>>,
    status: Status,
    readings: Readings,
    phase: f32,
    project: Project,
    saved: Project,
    save_at: Instant,
    save_error: Option<Message>,
    history: Vec<crate::model::Look>,
    settled: crate::model::Look,
    real_devices: bool,
    view: View,
    /// (device, zone) chosen on the map.
    selected: Option<(usize, usize)>,
    paint_dev: usize,
    tool: Tool,
    brush: Rgb,
    search: String,
    group: Option<Group>,
    only_favorites: bool,
    scene_name: String,
    thumbs: HashMap<&'static str, TextureHandle>,
    map_tex: Option<TextureHandle>,
    shot: Option<Shot>,
    startup: Startup,
    #[cfg(target_os = "linux")]
    permission: Permission,
    /// The window still has to be moved out of the way (discreet start, when the computer starts).
    tuck_away: bool,
    inbox: Inbox,
    tray: Option<Tray>,
    /// The window is really closing, not just going to the tray.
    quitting: bool,
}

impl App {
    /// Creates the app and starts controlling the lights. The window comes later, with
    /// [`Self::attach`].
    pub fn new(open: Opening) -> Self {
        let Opening {
            shot,
            view,
            port,
            login,
            reconnect,
            only,
            mut project,
        } = open;
        let known = load_known_devices();
        let real_devices = known.is_some();
        let devices = known.unwrap_or_else(sample_devices);
        project.look.ensure(&devices);
        let (engine, tx, thread) =
            engine::start(project.clone(), devices.clone(), port, shot.is_none());
        if (project.auto_connect || reconnect) && shot.is_none() {
            let _ = tx.send(Cmd::Connect);
        }
        let inbox = Inbox::default();
        if let Some(only) = only {
            let (h, state, asks) = (engine.clone(), inbox.clone(), inbox.clone());
            only.listen(
                move || {
                    if state.hidden() {
                        return Reply::Show;
                    }
                    Reply::Leave {
                        controlling: matches!(h.lock().status, Status::On | Status::Starting),
                    }
                },
                move |r| {
                    asks.post(if r == Reply::Show {
                        Ask::Show
                    } else {
                        Ask::Quit
                    })
                },
            );
        }
        // On the other systems the icon needs the window to be already open.
        #[cfg(target_os = "linux")]
        let tray = if shot.is_none() {
            Tray::new(inbox.clone())
        } else {
            None
        };
        #[cfg(not(target_os = "linux"))]
        let tray = None;
        let dir = autostart::dir();
        if shot.is_none()
            && let (Some(d), Ok(exe)) = (&dir, autostart::this_program())
            && let Err(e) = autostart::heal(d, &exe)
        {
            eprintln!(
                "{}",
                trf!(
                    "couldn't update the automatic start: {e}",
                    "não consegui atualizar o início automático: {e}",
                    "no pude actualizar el inicio automático: {e}"
                )
            );
        }
        let paint_dev = devices
            .iter()
            .position(|d| d.kind == Kind::Keyboard)
            .unwrap_or(0);
        Self {
            engine,
            tx,
            thread: Some(thread),
            devices: Arc::new(devices),
            frame: vec![],
            status: Status::Off,
            readings: Readings::default(),
            phase: 0.0,
            saved: project.clone(),
            settled: project.look.clone(),
            project,
            save_at: Instant::now(),
            save_error: None,
            history: vec![],
            real_devices,
            view,
            selected: None,
            paint_dev,
            tool: Tool::Brush,
            brush: [255, 120, 40],
            search: String::new(),
            group: None,
            only_favorites: false,
            scene_name: String::new(),
            thumbs: HashMap::new(),
            map_tex: None,
            shot: shot.map(|path| Shot {
                path,
                frames: 0,
                began: Instant::now(),
                state: Arc::new(AtomicU8::new(0)),
            }),
            startup: Startup::new(dir),
            #[cfg(target_os = "linux")]
            permission: Permission {
                missing: crate::bundle::needs_permission(),
                ..Default::default()
            },
            tuck_away: login,
            inbox,
            tray,
            quitting: false,
        }
    }

    /// Attaches a new window, which starts showing the program.
    pub fn attach(&mut self, ctx: &egui::Context) {
        theme(ctx);
        // The images belonged to the previous window.
        self.thumbs.clear();
        self.map_tex = None;
        self.inbox.attach(Some(ctx.clone()));
        #[cfg(not(target_os = "linux"))]
        if self.shot.is_none() && self.tray.is_none() {
            self.tray = Tray::new(self.inbox.clone());
        }
    }

    /// Returns whether closing the window leaves the program in the tray.
    fn stays_in_tray(&self) -> bool {
        self.shot.is_none()
            && self.project.close_to_tray
            && self.tray.as_ref().is_some_and(Tray::ready)
    }

    /// Returns whether the program was opened by the system and can go straight to the tray,
    /// without showing the window.
    #[cfg(target_os = "linux")]
    pub fn starts_in_tray(&mut self) -> bool {
        let quiet = self.tuck_away && self.project.start_minimized && self.project.close_to_tray;
        // Less than the time another copy waits for an answer.
        let ok = quiet
            && self
                .tray
                .as_ref()
                .is_some_and(|t| t.ready_within(Duration::from_secs(15)));
        self.tuck_away &= !ok;
        ok
    }

    /// Waits in the tray, without a window. Returns `false` when the program should exit.
    ///
    /// On Wayland a program can neither hide its own window nor bring it back, so on Linux the
    /// window really closes and another one is created later.
    #[cfg(target_os = "linux")]
    pub fn rest_in_tray(&mut self) -> bool {
        if self.quitting {
            return false;
        }
        self.inbox.attach(None);
        self.inbox.set_hidden(true);
        let ask = self.inbox.wait();
        self.inbox.set_hidden(false);
        ask == Ask::Show
    }

    fn save_if_changed(&mut self) {
        if self.shot.is_none() && self.project != self.saved {
            self.save();
        }
    }

    /// Gives the lights back and closes OpenRGB.
    pub fn finish(&mut self) {
        self.save_if_changed();
        let _ = self.tx.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    fn pull(&mut self) {
        let s = self.engine.lock();
        let changed = !Arc::ptr_eq(&s.devices, &self.devices) && *s.devices != *self.devices;
        self.devices = s.devices.clone();
        self.frame.clone_from(&s.frame);
        self.status = s.status.clone();
        self.readings = s.readings.clone();
        self.phase = s.phase;
        drop(s);
        if changed {
            self.real_devices |= self.status == Status::On;
            self.project.look.ensure(&self.devices);
            self.selected = None;
            if self.paint_dev >= self.devices.len() {
                self.paint_dev = 0;
            }
        }
    }

    fn push(&mut self, ctx: &egui::Context) {
        if *self.engine.lock().project != self.project {
            self.engine.lock().project = Arc::new(self.project.clone());
        }
        // One "undo" step per gesture: wait for the mouse to be released.
        let busy = ctx.input(|i| i.pointer.any_down());
        if !busy && self.project.look != self.settled {
            self.history.push(std::mem::replace(
                &mut self.settled,
                self.project.look.clone(),
            ));
            if self.history.len() > 60 {
                self.history.remove(0);
            }
        }
        if self.shot.is_none()
            && self.project != self.saved
            && self.save_at.elapsed() > Duration::from_secs(1)
        {
            self.save();
        }
    }

    fn save(&mut self) {
        self.save_at = Instant::now();
        self.save_error = self.project.save().err();
        self.saved = self.project.clone();
    }

    fn undo(&mut self) {
        if let Some(l) = self.history.pop() {
            self.project.look = l.clone();
            self.project.look.ensure(&self.devices);
            self.settled = self.project.look.clone();
        }
    }

    fn visible(&self) -> Vec<usize> {
        (0..self.devices.len())
            .filter(|i| self.devices[*i].has_lights())
            .collect()
    }

    fn led_color(&self, dev: usize, led: usize) -> Color32 {
        let c = self
            .frame
            .get(dev)
            .and_then(|f| f.get(led))
            .copied()
            .unwrap_or([0; 3]);
        rgb(c)
    }

    // ---------- frame ----------

    fn nav(&mut self, ui: &mut Ui) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let c = hsv(i as f32 / 8.0 - self.phase * 0.1, 0.75, 1.0).map(|v| v as u8);
                ui.painter()
                    .circle_filled(r.center() + vec2(a.cos(), a.sin()) * 9.5, 2.7, rgb(c));
            }
            ui.label(RichText::new("NexRGB").size(21.0).strong().color(TEXT));
        });
        ui.add_space(20.0);
        for (v, name, _) in View::ALL {
            let name = name.get();
            let on = self.view == v;
            let (r, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            let fill = if on {
                CARD_HI
            } else if resp.hovered() {
                CARD
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(r, 8, fill);
            let col = if on { ACCENT } else { DIM };
            nav_icon(ui.painter(), pos2(r.left() + 20.0, r.center().y), v, col);
            ui.painter().text(
                pos2(r.left() + 40.0, r.center().y),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(15.0),
                if on { TEXT } else { DIM },
            );
            access(&resp, name, on);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.view = v;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(12.0);
            if self.readings.has_temp {
                ui.label(
                    RichText::new(trf!(
                        "Temperature  {t:.0} °C",
                        "Temperatura  {t:.0} °C",
                        "Temperatura  {t:.0} °C",
                        t = self.readings.temp
                    ))
                    .size(12.5)
                    .color(DIM),
                );
            }
            ui.label(
                RichText::new(trf!(
                    "CPU  {c:.0}%",
                    "Processador  {c:.0}%",
                    "Procesador  {c:.0}%",
                    c = self.readings.cpu * 100.0
                ))
                .size(12.5)
                .color(DIM),
            );
        });
    }

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let (dot, text) = match &self.status {
                Status::Off => (
                    DIM,
                    tr("Display only", "Só na tela", "Solo en pantalla").into(),
                ),
                Status::Starting => (
                    ACCENT,
                    tr(
                        "Looking for the lights…",
                        "Procurando as luzes…",
                        "Buscando las luces…",
                    )
                    .into(),
                ),
                Status::On => (GOOD, self.controlling_text()),
                Status::Failed(_) => (
                    BAD,
                    tr("Not connected", "Não conectado", "No conectado").into(),
                ),
            };
            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.5, dot);
            ui.label(RichText::new(text).color(TEXT));
            match self.status {
                Status::Off | Status::Failed(_) => {
                    if primary(ui, i18n::CONNECT.get()).clicked() {
                        let _ = self.tx.send(Cmd::Connect);
                    }
                }
                Status::Starting => {
                    ui.spinner();
                    if ui.button(tr("Cancel", "Cancelar", "Cancelar")).clicked() {
                        let _ = self.tx.send(Cmd::Disconnect);
                    }
                }
                Status::On => {
                    if ui
                        .button(tr("Disconnect", "Desconectar", "Desconectar"))
                        .clicked()
                    {
                        let _ = self.tx.send(Cmd::Disconnect);
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (off, on) = (
                    tr("Turn all off", "Apagar tudo", "Apagar todo"),
                    tr("Turn on", "Acender", "Encender"),
                );
                let label = if self.project.lights_on { off } else { on };
                // The button keeps one width for both labels, so it does not jump when toggled.
                let wide = [off, on]
                    .map(|t| text_width(ui, t, 14.0) + 2.0 * ui.spacing().button_padding.x)
                    .into_iter()
                    .fold(100.0, f32::max);
                if ui
                    .add_sized([wide, 30.0], egui::Button::new(label))
                    .clicked()
                {
                    self.project.lights_on = !self.project.lights_on;
                }
                ui.add_space(10.0);
                percent(ui, &mut self.project.brightness);
                ui.label(RichText::new(tr("Brightness", "Brilho geral", "Brillo")).color(DIM));
                ui.add_space(10.0);
                let can = !self.history.is_empty();
                if ui
                    .add_enabled(can, egui::Button::new(tr("Undo", "Desfazer", "Deshacer")))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    self.undo();
                }
            });
        });
    }

    fn controlling_text(&self) -> String {
        trf!(
            "Controlling {c}",
            "Controlando {c}",
            "Controlando {c}",
            c = devices_count(self.controlled())
        )
    }

    fn controlled(&self) -> usize {
        self.visible()
            .iter()
            .filter(|i| {
                self.project
                    .look
                    .devices
                    .get(&self.devices[**i].key)
                    .is_some_and(|c| c.enabled)
            })
            .count()
    }

    // ---------- map ----------

    fn map_view(&mut self, ui: &mut Ui) {
        Panel::right("inspetor")
            .exact_size(316.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    // Keeps the scroll bar outside the content.
                    ui.set_max_width(ui.available_width() - 8.0);
                    match self.selected {
                        Some((d, z)) if d < self.devices.len() => {
                            if ui
                                .link(tr(
                                    "Back to the general effect",
                                    "Voltar ao efeito geral",
                                    "Volver al efecto general",
                                ))
                                .clicked()
                            {
                                self.selected = None;
                            }
                            ui.add_space(6.0);
                            self.device_controls(ui, d, Some(z));
                        }
                        _ => {
                            ui.heading(tr("General effect", "Efeito geral", "Efecto general"));
                            ui.add_space(8.0);
                            effect_picker(ui, "efeito-geral", &mut self.project.look.effect);
                            effect_controls(ui, &mut self.project.look.effect);
                        }
                    }
                });
            });
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| {
            ui.horizontal(|ui| {
                title(
                    ui,
                    tr("Light map", "Mapa de luz", "Mapa de luz"),
                    tr(
                        "Drag each device to where it really sits. The effect sweeps across all of them together.",
                        "Arraste cada aparelho para onde ele fica de verdade. O efeito atravessa todos juntos.",
                        "Arrastra cada dispositivo al lugar donde está de verdad. El efecto los recorre todos a la vez.",
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui.button(tr("Rearrange", "Reorganizar", "Reorganizar")).clicked() {
                        self.rearrange();
                    }
                });
            });
            ui.add_space(10.0);
            self.notice(ui);
            let space = ui.available_size();
            let k = (space.x / MAP_W).min((space.y - 34.0) / MAP_H).max(1.0);
            let (area, bg) = ui.allocate_exact_size(vec2(MAP_W * k, MAP_H * k), Sense::click());
            if bg.clicked() {
                self.selected = None;
            }
            self.draw_map(ui, area, k);
            ui.add_space(8.0);
            let total: usize = self.devices.iter().map(|d| d.leds.len()).sum();
            ui.label(
                RichText::new(trf!(
                    "{d}, {l}. Click a device to adjust just that one.",
                    "{d}, {l}. Clique em um aparelho para ajustar só ele.",
                    "{d}, {l}. Haz clic en un dispositivo para ajustar solo ese.",
                    d = devices_count(self.visible().len()),
                    l = leds(total)
                ))
                .color(DIM),
            );
        });
    }

    /// Puts everything back in the initial positions, keeping what describes the devices.
    fn rearrange(&mut self) {
        let mut fresh = crate::model::Look::default();
        fresh.ensure(&self.devices);
        for (k, c) in &mut self.project.look.devices {
            let Some(f) = fresh.devices.get(k) else {
                continue;
            };
            for (z, n) in c.zones.iter_mut().zip(&f.zones) {
                (z.x, z.y, z.scale, z.rot) = (n.x, n.y, n.scale, n.rot);
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn permission_card(&mut self, ui: &mut Ui) {
        if let Some(t) = self.permission.asking.take_if(|t| t.is_finished()) {
            self.permission.error = t
                .join()
                .unwrap_or_else(|_| {
                    Err(Text::new("unexpected error", "erro inesperado", "error inesperado").into())
                })
                .err();
            self.permission.missing = crate::bundle::needs_permission();
            // Whoever had already tried to connect does not need to click again.
            if self.permission.error.is_none() && self.status != Status::Off {
                let _ = self.tx.send(Cmd::Disconnect);
                let _ = self.tx.send(Cmd::Connect);
            }
        }
        if !self.permission.missing {
            return;
        }
        Frame::new().fill(CARD).corner_radius(8).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let msg = tr(
                "Access to the lights still needs to be allowed on this computer. You only need to do this once, and the system will ask for your administrator password.",
                "Falta liberar o acesso às luzes neste computador. É uma vez só, e o sistema vai pedir a senha de administrador.",
                "Falta permitir el acceso a las luces en este equipo. Solo se hace una vez, y el sistema te pedirá la contraseña de administrador.",
            );
            ui.label(RichText::new(msg).color(ACCENT));
            if self.permission.asking.is_some() {
                ui.spinner();
                // To notice the answer even when nobody touches the window.
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            } else if primary(ui, tr("Allow access", "Liberar acesso", "Permitir acceso")).clicked()
            {
                self.permission.error = None;
                self.permission.asking = Some(std::thread::spawn(crate::bundle::allow));
            }
            if let Some(e) = &self.permission.error {
                let msg = trf!(
                    "Couldn't allow access: {e}.",
                    "Não consegui liberar: {e}.",
                    "No pude permitir el acceso: {e}."
                );
                ui.label(RichText::new(msg).color(BAD));
            }
        });
        ui.add_space(10.0);
    }

    fn notice(&mut self, ui: &mut Ui) {
        #[cfg(target_os = "linux")]
        self.permission_card(ui);
        let (text, color) = match &self.status {
            Status::Failed(e) => (e.text(), BAD),
            Status::Off if !self.real_devices => (
                tr(
                    "These are sample devices. Connect to see the ones in your PC.",
                    "Estes são aparelhos de exemplo. Conecte para ver os do seu PC.",
                    "Estos son dispositivos de ejemplo. Conéctate para ver los de tu PC.",
                )
                .to_string(),
                ACCENT,
            ),
            _ => return,
        };
        Frame::new()
            .fill(CARD)
            .corner_radius(8)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(text).color(color));
            });
        ui.add_space(10.0);
    }

    fn draw_map(&mut self, ui: &mut Ui, area: Rect, k: f32) {
        const W: usize = 96;
        const H: usize = 54;
        let mut fx = self.project.look.effect.clone();
        fx.phase = self.phase;
        let dim = if self.project.lights_on {
            0.30 * (0.3 + 0.7 * self.project.brightness)
        } else {
            0.03
        };
        let img = sample_image(&fx, &self.readings, W, H, dim);
        let tex = self.map_tex.get_or_insert_with(|| {
            ui.ctx()
                .load_texture("mapa", img.clone(), TextureOptions::LINEAR)
        });
        tex.set(img, TextureOptions::LINEAR);
        let tex = tex.clone();
        paint_texture(ui, &tex, area, 12);
        ui.painter()
            .rect_stroke(area, 12, Stroke::new(1.0, LINE), StrokeKind::Inside);

        let devices = self.devices.clone();
        let p = ui.painter().with_clip_rect(area);
        for d in self.visible() {
            let dev = &devices[d];
            for z in 0..dev.zones.len() {
                if dev.zones[z].count == 0 {
                    continue;
                }
                let Some(mut zc) = self
                    .project
                    .look
                    .devices
                    .get(&dev.key)
                    .and_then(|c| c.zones.get(z))
                    .cloned()
                else {
                    continue;
                };
                let (cells, w, h) = zone_cells(dev, z, zc.shape);
                let to_screen = |zc: &ZoneCfg, x: f32, y: f32| {
                    let (mx, my) = zc.to_map(x, y, w, h);
                    area.min + vec2(mx, my) * k
                };
                let pad = 5.0 / (zc.scale * k);
                let corners = |zc: &ZoneCfg| {
                    [
                        (-pad, -pad),
                        (w + pad, -pad),
                        (w + pad, h + pad),
                        (-pad, h + pad),
                    ]
                    .map(|(x, y)| to_screen(zc, x, y))
                };
                let hit = Rect::from_points(&corners(&zc));
                let resp = ui
                    .interact(
                        hit.intersect(area),
                        Id::unique(("zona", &dev.key, z)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(CursorIcon::Grab);
                access(
                    &resp,
                    &format!("{} – {}", dev.title(), dev.zone_title(z)),
                    self.selected == Some((d, z)),
                );
                if resp.clicked() || resp.drag_started() {
                    self.selected = Some((d, z));
                }
                if resp.dragged() {
                    let m = resp.drag_delta() / k;
                    zc.x = (zc.x + m.x).clamp(6.0, MAP_W - 6.0);
                    zc.y = (zc.y + m.y).clamp(6.0, MAP_H - 6.0);
                    if let Some(c) = self
                        .project
                        .look
                        .devices
                        .get_mut(&dev.key)
                        .and_then(|c| c.zones.get_mut(z))
                    {
                        *c = zc.clone();
                    }
                }
                let sel = self.selected == Some((d, z));
                let edge = if sel {
                    Stroke::new(2.0, ACCENT)
                } else if resp.hovered() {
                    Stroke::new(1.5, TEXT)
                } else {
                    Stroke::new(1.0, Color32::from_white_alpha(40))
                };
                p.add(Shape::convex_polygon(
                    corners(&zc).to_vec(),
                    Color32::from_black_alpha(205),
                    edge,
                ));
                for (i, c) in cells.iter().enumerate() {
                    let g = 0.08;
                    let quad = [
                        (c.x + g, c.y + g),
                        (c.x + c.w - g, c.y + g),
                        (c.x + c.w - g, c.y + c.h - g),
                        (c.x + g, c.y + c.h - g),
                    ]
                    .map(|(x, y)| to_screen(&zc, x, y));
                    let col = self.led_color(d, dev.zones[z].start + i);
                    p.add(Shape::convex_polygon(
                        quad.to_vec(),
                        lift(col),
                        Stroke::NONE,
                    ));
                }
                if sel || resp.hovered() {
                    let label = if dev.zones.len() > 1 {
                        format!("{}: {}", dev.title(), dev.zone_title(z))
                    } else {
                        dev.title()
                    };
                    tag(&p, area, hit, &label);
                }
            }
        }
    }

    // ---------- a device's controls ----------

    fn device_controls(&mut self, ui: &mut Ui, d: usize, zone: Option<usize>) {
        let devices = self.devices.clone();
        let dev = &devices[d];
        let connected = self.status == Status::On;
        ui.heading(dev.title());
        ui.label(
            RichText::new(trf!(
                "{k} with {l}",
                "{k} com {l}",
                "{k} con {l}",
                k = dev.kind.label(),
                l = leds(dev.leds.len())
            ))
            .color(DIM),
        );
        ui.add_space(8.0);
        let mut paint = false;
        let mut identify = false;
        ui.horizontal(|ui| {
            paint = ui.button(View::Paint.title()).clicked();
            identify = ui
                .button(tr("Blink", "Piscar", "Parpadear"))
                .on_hover_text(tr(
                    "Flashes white so you can find the device",
                    "Pisca em branco para você achar o aparelho",
                    "Parpadea en blanco para que encuentres el dispositivo",
                ))
                .clicked();
        });
        if paint {
            self.paint_dev = d;
            self.view = View::Paint;
        }
        if identify {
            self.engine.lock().identify = Some((d, Instant::now()));
        }
        let Some(cfg) = self.project.look.devices.get_mut(&dev.key) else {
            return;
        };
        ui.add_space(6.0);
        ui.checkbox(
            &mut cfg.enabled,
            tr(
                "Control this device",
                "Controlar este aparelho",
                "Controlar este dispositivo",
            ),
        )
        .on_hover_text(tr(
            "When unchecked, the program sends nothing to it",
            "Desmarcado, o programa não envia nada a ele",
            "Si lo desmarcas, el programa no le envía nada",
        ));
        row(ui, tr("Brightness", "Brilho", "Brillo"), |ui| {
            percent(ui, &mut cfg.brightness)
        });

        section(ui, tr("Effect", "Efeito", "Efecto"));
        let mut follow = cfg.own_effect.is_none();
        if ui
            .checkbox(
                &mut follow,
                tr(
                    "Follow the general effect",
                    "Seguir o efeito geral",
                    "Seguir el efecto general",
                ),
            )
            .changed()
        {
            cfg.own_effect = if follow {
                None
            } else {
                Some(self.project.look.effect.clone())
            };
        }
        let Some(cfg) = self.project.look.devices.get_mut(&dev.key) else {
            return;
        };
        if let Some(own) = &mut cfg.own_effect {
            effect_picker(ui, ("efeito-proprio", &dev.key), own);
            effect_controls(ui, own);
        }

        let zones: Vec<usize> = zone.map_or_else(|| (0..dev.zones.len()).collect(), |z| vec![z]);
        for z in zones {
            let (Some(zc), Some(info)) = (cfg.zones.get_mut(z), dev.zones.get(z)) else {
                continue;
            };
            let heading = if dev.zones.len() > 1 {
                dev.zone_title(z)
            } else {
                tr(
                    "Position and shape",
                    "Posição e formato",
                    "Posición y forma",
                )
                .into()
            };
            section(ui, &heading);
            if info.resizable() {
                row(ui, i18n::LEDS_ON.get(), |ui| {
                    let mut n = zc.leds.unwrap_or(info.count);
                    if ui
                        .add(
                            egui::DragValue::new(&mut n)
                                .range(info.min..=info.max.min(300))
                                .speed(0.2),
                        )
                        .changed()
                    {
                        zc.leds = Some(n);
                    }
                });
                let pending = zc.leds.is_some_and(|n| n != info.count);
                let hint = match (pending, connected) {
                    (true, false) => tr(
                        "The new number applies when you connect.",
                        "O novo número vale quando você conectar.",
                        "El nuevo número se aplica al conectar.",
                    ),
                    (true, true) => tr(
                        "Applying the new number…",
                        "Aplicando o novo número…",
                        "Aplicando el nuevo número…",
                    ),
                    _ => tr(
                        "If part of the strip or fan stays dark, increase this number.",
                        "Se parte da fita ou ventoinha fica apagada, aumente este número.",
                        "Si una parte de la tira o del ventilador queda apagada, aumenta este número.",
                    ),
                };
                ui.label(RichText::new(hint).size(12.5).color(DIM));
                ui.add_space(4.0);
            }
            row(ui, tr("Shape", "Formato", "Forma"), |ui| {
                let name = ZoneShape::ALL
                    .iter()
                    .find(|s| s.0 == zc.shape)
                    .map_or("", |s| s.1.get());
                egui::ComboBox::from_id_salt(("formato", &dev.key, z))
                    .selected_text(name)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (s, n) in ZoneShape::ALL {
                            ui.selectable_value(&mut zc.shape, s, n.get());
                        }
                    });
            });
            row(ui, tr("Size", "Tamanho", "Tamaño"), |ui| {
                ui.add(Slider::new(&mut zc.scale, 3.0..=24.0).show_value(false));
            });
            row(ui, tr("Rotation", "Rotação", "Rotación"), |ui| {
                ui.add(
                    Slider::new(&mut zc.rot, -180.0..=180.0)
                        .step_by(5.0)
                        .suffix("°")
                        .fixed_decimals(0),
                );
            });
        }

        section(
            ui,
            tr("White balance", "Ajuste de branco", "Balance de blancos"),
        );
        ui.label(
            RichText::new(tr(
                "If white looks bluish or pinkish, lower the color that sticks out.",
                "Se o branco parece azulado ou rosado, abaixe a cor que sobra.",
                "Si el blanco se ve azulado o rosado, baja el color que sobra.",
            ))
            .size(12.5)
            .color(DIM),
        );
        for (i, n) in [
            tr("Red", "Vermelho", "Rojo"),
            tr("Green", "Verde", "Verde"),
            tr("Blue", "Azul", "Azul"),
        ]
        .into_iter()
        .enumerate()
        {
            row(ui, n, |ui| percent(ui, &mut cfg.gain[i]));
        }
        ui.add_space(12.0);
    }

    // ---------- effects ----------

    fn effects_view(&mut self, ui: &mut Ui) {
        Panel::right("ajuste-efeito")
            .exact_size(316.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    let e = &mut self.project.look.effect;
                    ui.heading(e.info().name.get());
                    ui.label(RichText::new(e.info().about.get()).color(DIM));
                    ui.add_space(8.0);
                    effect_controls(ui, e);
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(
                    ui,
                    View::Effects.title(),
                    tr(
                        "All unlocked, no account needed. Click to apply to every device.",
                        "Todos liberados, sem conta. Clique para aplicar em todos os aparelhos.",
                        "Todos desbloqueados, sin cuenta. Haz clic para aplicarlo a todos los dispositivos.",
                    ),
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text(tr("Search effects", "Buscar efeito", "Buscar efecto"))
                            .desired_width(180.0)
                            .margin(Margin::symmetric(10, 7)),
                    );
                    ui.add_space(6.0);
                    if ui
                        .selectable_label(
                            self.group.is_none() && !self.only_favorites,
                            tr("All", "Todos", "Todos"),
                        )
                        .clicked()
                    {
                        self.group = None;
                        self.only_favorites = false;
                    }
                    for (g, n) in Group::ALL {
                        if ui.selectable_label(self.group == Some(g), n.get()).clicked() {
                            self.group = Some(g);
                            self.only_favorites = false;
                        }
                    }
                    if ui
                        .selectable_label(
                            self.only_favorites,
                            tr("Favorites", "Favoritos", "Favoritos"),
                        )
                        .clicked()
                    {
                        self.only_favorites = true;
                        self.group = None;
                    }
                });
                ui.add_space(12.0);
                let q = fold(&self.search);
                let list: Vec<_> = EFFECTS
                    .iter()
                    .filter(|e| self.group.is_none_or(|g| e.group == g))
                    .filter(|e| {
                        !self.only_favorites || self.project.favorites.iter().any(|f| f == e.id)
                    })
                    .filter(|e| {
                        q.is_empty()
                            || fold(e.name.get()).contains(&q)
                            || fold(e.about.get()).contains(&q)
                    })
                    .collect();
                if list.is_empty() {
                    let msg = if self.only_favorites && q.is_empty() {
                        tr(
                            "No favorites yet. Click an effect's star to keep it here.",
                            "Nenhum favorito ainda. Clique na estrela de um efeito para guardá-lo aqui.",
                            "Aún no hay favoritos. Haz clic en la estrella de un efecto para guardarlo aquí.",
                        )
                    } else {
                        tr(
                            "No effects match that search.",
                            "Nenhum efeito encontrado com essa busca.",
                            "No se encontró ningún efecto con esa búsqueda.",
                        )
                    };
                    ui.label(RichText::new(msg).color(DIM));
                    return;
                }
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let gap = 14.0;
                    let full = ui.available_width() - 10.0;
                    let cols = ((full + gap) / (200.0 + gap)).floor().max(1.0);
                    let w = (full - gap * (cols - 1.0)) / cols;
                    for chunk in list.chunks(cols as usize) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for e in chunk {
                                self.effect_card(ui, e, w);
                            }
                        });
                        ui.add_space(gap - ui.spacing().item_spacing.y);
                    }
                });
            });
    }

    fn effect_card(&mut self, ui: &mut Ui, e: &'static crate::effects::Info, w: f32) {
        let th = w * 9.0 / 16.0;
        let (r, resp) = ui.allocate_exact_size(vec2(w, th + 56.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let current = self.project.look.effect.id == e.id;
        let img_rect = Rect::from_min_size(r.min, vec2(w, th));
        let t = ui.input(|i| i.time) as f32;
        let mut fx = EffectCfg::new(e.id);
        fx.phase = t + 4.0;
        let img = sample_image(&fx, &Readings::demo(t), 48, 27, 1.0);
        let tex = self.thumbs.entry(e.id).or_insert_with(|| {
            ui.ctx()
                .load_texture(e.id, img.clone(), TextureOptions::LINEAR)
        });
        tex.set(img, TextureOptions::LINEAR);
        let tex = tex.clone();
        let p = ui.painter();
        p.rect_filled(r, 10, if resp.hovered() { CARD_HI } else { CARD });
        paint_texture(
            ui,
            &tex,
            img_rect,
            CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            },
        );
        p.text(
            pos2(r.left() + 12.0, img_rect.bottom() + 19.0),
            Align2::LEFT_CENTER,
            e.name.get(),
            FontId::proportional(15.0),
            TEXT,
        );
        let about = p.with_clip_rect(r.shrink(6.0));
        about.text(
            pos2(r.left() + 12.0, img_rect.bottom() + 39.0),
            Align2::LEFT_CENTER,
            e.about.get(),
            FontId::proportional(12.0),
            DIM,
        );
        if current {
            p.rect_stroke(r, 10, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
        access(&resp, e.name.get(), current);
        let fav = self.project.favorites.iter().any(|f| f == e.id);
        let star = Rect::from_center_size(
            pos2(r.right() - 20.0, img_rect.bottom() + 19.0),
            vec2(26.0, 26.0),
        );
        let favorite = tr("Favorite", "Favorito", "Favorito");
        let sr = ui
            .interact(star, Id::unique(("fav", e.id)), Sense::click())
            .on_hover_text(favorite);
        access(&sr, favorite, fav);
        ui.painter().text(
            star.center(),
            Align2::CENTER_CENTER,
            if fav { "★" } else { "☆" },
            FontId::proportional(17.0),
            if fav { ACCENT } else { DIM },
        );
        if sr.clicked() {
            if fav {
                self.project.favorites.retain(|f| f != e.id);
            } else {
                self.project.favorites.push(e.id.into());
            }
        } else if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !current {
            self.project.look.effect = EffectCfg::new(e.id);
        }
    }

    // ---------- devices ----------

    /// Draws the screen for a connection with nothing to show: the only device was unplugged, for
    /// example.
    fn no_devices(&mut self, ui: &mut Ui, name: &str) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(
                    ui,
                    name,
                    tr(
                        "No devices with lights were found.",
                        "Nenhum aparelho com luz foi encontrado.",
                        "No se encontró ningún dispositivo con luces.",
                    ),
                );
                ui.add_space(12.0);
                self.notice(ui);
                ui.label(
                    RichText::new(tr(
                        "Check that it is plugged into the PC. When it's back, it shows up here by itself.",
                        "Confira se ele está ligado ao PC. Quando voltar, aparece aqui sozinho.",
                        "Comprueba que esté conectado al PC. Cuando vuelva, aparecerá aquí solo.",
                    ))
                    .color(DIM),
                );
            });
    }

    fn devices_view(&mut self, ui: &mut Ui) {
        if self.devices.is_empty() {
            return self.no_devices(ui, View::Devices.title());
        }
        let d = self
            .selected
            .map_or(self.visible().first().copied().unwrap_or(0), |s| s.0)
            .min(self.devices.len() - 1);
        Panel::right("ajuste-aparelho")
            .exact_size(316.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    self.device_controls(ui, d, None);
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(
                    ui,
                    View::Devices.title(),
                    tr(
                        "Pick one to adjust its brightness, effect and colors.",
                        "Escolha um para ajustar brilho, efeito e cores só nele.",
                        "Elige uno para ajustar su brillo, efecto y colores.",
                    ),
                );
                ui.add_space(12.0);
                self.notice(ui);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    let devices = self.devices.clone();
                    for i in self.visible() {
                        let dev = &devices[i];
                        let Some(cfg) = self.project.look.devices.get(&dev.key).cloned() else {
                            continue;
                        };
                        let (r, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 10.0, 92.0),
                            Sense::click(),
                        );
                        let p = ui.painter();
                        p.rect_filled(
                            r,
                            10,
                            if resp.hovered() || i == d {
                                CARD_HI
                            } else {
                                CARD
                            },
                        );
                        if i == d {
                            p.rect_stroke(r, 10, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
                        }
                        p.text(
                            r.min + vec2(18.0, 24.0),
                            Align2::LEFT_CENTER,
                            dev.title(),
                            FontId::proportional(16.0),
                            TEXT,
                        );
                        let fx = cfg.own_effect.as_ref().map_or_else(
                            || {
                                tr(
                                    "follows the general effect",
                                    "segue o efeito geral",
                                    "sigue el efecto general",
                                )
                                .to_string()
                            },
                            |e| {
                                let name = e.info().name.get();
                                trf!("{name} effect", "efeito {name}", "efecto {name}")
                            },
                        );
                        let mut line =
                            format!("{}, {}, {fx}", dev.kind.label(), leds(dev.leds.len()));
                        if !cfg.paint.is_empty() {
                            line += &format!(", {}", painted(cfg.paint.len()));
                        }
                        p.text(
                            r.min + vec2(18.0, 46.0),
                            Align2::LEFT_CENTER,
                            line,
                            FontId::proportional(13.0),
                            DIM,
                        );
                        let state = if !cfg.enabled {
                            (tr("Not controlled", "Não controlar", "Sin controlar"), DIM)
                        } else if self.status == Status::On {
                            (tr("Controlling", "Controlando", "Controlando"), GOOD)
                        } else {
                            (
                                tr(
                                    "Ready to connect",
                                    "Pronto para conectar",
                                    "Listo para conectar",
                                ),
                                DIM,
                            )
                        };
                        p.text(
                            pos2(r.right() - 18.0, r.top() + 24.0),
                            Align2::RIGHT_CENTER,
                            state.0,
                            FontId::proportional(13.0),
                            state.1,
                        );
                        // Strip with the current colors.
                        let n = dev.leds.len().min(106);
                        let bar = Rect::from_min_max(
                            pos2(r.left() + 18.0, r.bottom() - 25.0),
                            pos2(r.right() - 18.0, r.bottom() - 13.0),
                        );
                        let step = (bar.width() / n as f32).min(34.0);
                        for k in 0..n {
                            let c = Rect::from_min_size(
                                pos2(bar.left() + k as f32 * step, bar.top()),
                                vec2((step - 1.5).max(1.0), bar.height()),
                            );
                            p.rect_filled(c, 2, lift(self.led_color(i, k)));
                        }
                        access(&resp, &dev.title(), i == d);
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.selected = Some((i, 0));
                        }
                        ui.add_space(4.0);
                    }
                });
            });
    }

    // ---------- painting ----------

    fn paint_view(&mut self, ui: &mut Ui) {
        if self.devices.is_empty() {
            return self.no_devices(ui, View::Paint.title());
        }
        let devices = self.devices.clone();
        let d = self.paint_dev.min(devices.len() - 1);
        let dev = &devices[d];
        Panel::right("pintura")
            .exact_size(316.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    ui.heading(tr("Tools", "Ferramentas", "Herramientas"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        for (t, n, tip) in [
                            (
                                Tool::Brush,
                                tr("Brush", "Pincel", "Pincel"),
                                tr(
                                    "Paints the LED with the chosen color",
                                    "Pinta o LED com a cor escolhida",
                                    "Pinta el LED con el color elegido",
                                ),
                            ),
                            (
                                Tool::Eraser,
                                tr("Eraser", "Borracha", "Borrador"),
                                tr(
                                    "The LED goes back to following the effect",
                                    "O LED volta a seguir o efeito",
                                    "El LED vuelve a seguir el efecto",
                                ),
                            ),
                            (
                                Tool::Picker,
                                tr("Picker", "Conta-gotas", "Cuentagotas"),
                                tr(
                                    "Copies the color of an LED",
                                    "Copia a cor de um LED",
                                    "Copia el color de un LED",
                                ),
                            ),
                        ] {
                            if ui
                                .selectable_label(self.tool == t, n)
                                .on_hover_text(tip)
                                .clicked()
                            {
                                self.tool = t;
                            }
                        }
                    });
                    section(ui, tr("Brush color", "Cor do pincel", "Color del pincel"));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().interact_size = vec2(64.0, 32.0);
                        ui.color_edit_button_srgb(&mut self.brush);
                        ui.label(
                            RichText::new(tr(
                                "Click to pick any color",
                                "Clique para escolher qualquer cor",
                                "Haz clic para elegir cualquier color",
                            ))
                            .size(12.5)
                            .color(DIM),
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                        for c in QUICK {
                            if swatch(ui, *c, self.brush == *c).clicked() {
                                self.brush = *c;
                                self.tool = Tool::Brush;
                            }
                        }
                    });
                    let brush = self.brush;
                    let Some(cfg) = self.project.look.devices.get_mut(&dev.key) else {
                        return;
                    };
                    if dev.kind == Kind::Keyboard {
                        section(
                            ui,
                            tr(
                                "Paint a group of keys",
                                "Pintar um grupo de teclas",
                                "Pintar un grupo de teclas",
                            ),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for (name, test) in KEY_GROUPS {
                                if ui.button(name.get()).clicked() {
                                    for (i, l) in dev.leds.iter().enumerate() {
                                        if test(l.strip_prefix("Key: ").unwrap_or(l)) {
                                            cfg.paint.insert(i, brush);
                                        }
                                    }
                                }
                            }
                        });
                    }
                    section(
                        ui,
                        tr("Whole device", "Aparelho inteiro", "Dispositivo completo"),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr("Paint all", "Pintar tudo", "Pintar todo"))
                            .clicked()
                        {
                            cfg.paint = (0..dev.leds.len()).map(|i| (i, brush)).collect();
                        }
                        if ui
                            .add_enabled(
                                !cfg.paint.is_empty(),
                                egui::Button::new(tr(
                                    "Clear paint",
                                    "Limpar pintura",
                                    "Borrar pintura",
                                )),
                            )
                            .clicked()
                        {
                            cfg.paint.clear();
                        }
                    });
                    ui.add_space(6.0);
                    let n = cfg.paint.len();
                    let msg = if n == 0 {
                        tr(
                            "Nothing painted: everything follows the effect.",
                            "Nada pintado: tudo segue o efeito.",
                            "Nada pintado: todo sigue el efecto.",
                        )
                        .to_string()
                    } else {
                        trf!(
                            "{p}. The others follow the effect.",
                            "{p}. Os outros seguem o efeito.",
                            "{p}. Los demás siguen el efecto.",
                            p = painted_leds(n)
                        )
                    };
                    ui.label(RichText::new(msg).color(DIM));
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(
                    ui,
                    View::Paint.title(),
                    tr(
                        "Click or drag over the LEDs. The painted color stays fixed on top of the effect.",
                        "Clique ou arraste sobre os LEDs. A cor pintada fica fixa por cima do efeito.",
                        "Haz clic o arrastra sobre los LED. El color pintado queda fijo sobre el efecto.",
                    ),
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    for i in self.visible() {
                        if ui.selectable_label(i == d, devices[i].title()).clicked() {
                            self.paint_dev = i;
                        }
                    }
                });
                ui.add_space(16.0);
                if dev.leds.is_empty() {
                    let (devices_tab, leds_on) = (View::Devices.title(), i18n::LEDS_ON.get());
                    let msg = trf!(
                        "This device still has zero LEDs. In {devices_tab}, increase \"{leds_on}\" and connect to the lights.",
                        "Este aparelho ainda está com zero LEDs. Em {devices_tab}, aumente \"{leds_on}\" e conecte às luzes.",
                        "Este dispositivo todavía tiene cero LED. En {devices_tab}, aumenta \"{leds_on}\" y conéctate a las luces."
                    );
                    ui.label(RichText::new(msg).color(DIM));
                    return;
                }
                let space = ui.available_size();
                let Some(cfg) = self.project.look.devices.get(&dev.key).cloned() else {
                    return;
                };
                let drawn: Vec<(usize, Vec<Cell>, f32, f32)> = (0..dev.zones.len())
                    .filter(|z| dev.zones[*z].count > 0)
                    .map(|z| {
                        let mut shape = cfg.zones.get(z).map_or(ZoneShape::Auto, |c| c.shape);
                        // Upright it would take up the whole screen; here the row lies flat.
                        if shape == ZoneShape::Column
                            || (shape == ZoneShape::Auto && dev.kind == Kind::Ram)
                        {
                            shape = ZoneShape::Row;
                        }
                        let (c, w, h) = zone_cells(dev, z, shape);
                        (z, c, w, h)
                    })
                    .collect();
                let wide = drawn.iter().map(|d| d.2).fold(1.0, f32::max);
                let tall: f32 = drawn.iter().map(|d| d.3).sum();
                let unit = (space.x / wide)
                    .min((space.y - 46.0 * drawn.len() as f32) / tall)
                    .clamp(8.0, 64.0);
                let (down, pointer) =
                    ui.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));
                for (z, cells, w, h) in &drawn {
                    if drawn.len() > 1 {
                        ui.label(RichText::new(dev.zone_title(*z)).color(DIM));
                        ui.add_space(4.0);
                    }
                    let (area, resp) =
                        ui.allocate_exact_size(vec2(w * unit, h * unit), Sense::click_and_drag());
                    access(&resp, &dev.zone_title(*z), false);
                    for (i, c) in cells.iter().enumerate() {
                        let led = dev.zones[*z].start + i;
                        let r = Rect::from_min_size(
                            area.min + vec2(c.x, c.y) * unit,
                            vec2(c.w, c.h) * unit,
                        )
                        .shrink(1.5);
                        let over = pointer.is_some_and(|p| r.expand(1.5).contains(p))
                            && (resp.hovered() || resp.dragged());
                        if over && (resp.clicked() || (down && resp.is_pointer_button_down_on())) {
                            self.touch(&dev.key, d, led);
                        }
                        let col = lift(self.led_color(d, led));
                        let painted = cfg.paint.contains_key(&led);
                        let edge = if over {
                            Stroke::new(2.0, TEXT)
                        } else if painted {
                            Stroke::new(1.5, ACCENT)
                        } else {
                            Stroke::NONE
                        };
                        let p = ui.painter();
                        p.rect(r, (unit * 0.14) as u8, col, edge, StrokeKind::Inside);
                        let label = if dev.kind == Kind::Keyboard {
                            key_label(&dev.leds[led])
                        } else {
                            (i + 1).to_string()
                        };
                        let size = (unit
                            * if label.chars().count() > 3 {
                                0.25
                            } else {
                                0.32
                            })
                        .clamp(8.0, 16.0);
                        p.with_clip_rect(r).text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(size),
                            ink(col),
                        );
                    }
                    ui.add_space(16.0);
                }
                ui.label(
                    RichText::new(tr(
                        "Orange outline: LED painted by hand.",
                        "Contorno laranja: LED pintado à mão.",
                        "Contorno naranja: LED pintado a mano.",
                    ))
                    .color(DIM),
                );
            });
    }

    fn touch(&mut self, key: &str, dev: usize, led: usize) {
        match self.tool {
            Tool::Picker => {
                if let Some(c) = self.frame.get(dev).and_then(|f| f.get(led)) {
                    self.brush = *c;
                }
            }
            t => {
                let Some(cfg) = self.project.look.devices.get_mut(key) else {
                    return;
                };
                if t == Tool::Brush {
                    cfg.paint.insert(led, self.brush);
                } else {
                    cfg.paint.remove(&led);
                }
            }
        }
    }

    // ---------- scenes ----------

    fn scenes_view(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| {
            title(
                ui,
                View::Scenes.title(),
                tr(
                    "Save the current look (effect, each device's brightness and paint) and come back to it with one click.",
                    "Guarde o visual atual (efeito, brilho de cada aparelho e pintura) e volte a ele com um clique.",
                    "Guarda el aspecto actual (efecto, brillo de cada dispositivo y pintura) y vuelve a él con un clic.",
                ),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.scene_name)
                        .hint_text(tr(
                            "Scene name, for example Movie",
                            "Nome da cena, por exemplo Filme",
                            "Nombre de la escena, p. ej. Película",
                        ))
                        .desired_width(280.0)
                        .margin(Margin::symmetric(10, 7)),
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let name = self.scene_name.trim().to_string();
                let exists = self.project.scenes.iter().any(|s| s.name == name);
                let label = if exists {
                    tr("Update scene", "Atualizar cena", "Actualizar escena")
                } else {
                    tr("Save current scene", "Salvar cena atual", "Guardar escena actual")
                };
                let clicked = ui.add_enabled_ui(!name.is_empty(), |ui| primary(ui, label).clicked()).inner;
                if (clicked || enter) && !name.is_empty() {
                    let look = self.project.look.clone();
                    match self.project.scenes.iter_mut().find(|s| s.name == name) {
                        Some(s) => s.look = look,
                        None => self.project.scenes.push(Scene { name, look }),
                    }
                    self.scene_name.clear();
                }
            });
            ui.add_space(18.0);
            if self.project.scenes.is_empty() {
                ui.label(
                    RichText::new(tr(
                        "No scenes saved yet. Put together a look you like, give it a name and save it here.",
                        "Nenhuma cena salva. Monte um visual que você goste, dê um nome e salve aqui.",
                        "Aún no hay escenas guardadas. Crea un aspecto que te guste, ponle un nombre y guárdalo aquí.",
                    ))
                    .color(DIM),
                );
                return;
            }
            let (mut apply, mut remove) = (None, None);
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (i, s) in self.project.scenes.iter().enumerate() {
                    Frame::new().fill(CARD).corner_radius(10).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(96.0, 40.0), Sense::hover());
                            let mut fx = s.look.effect.clone();
                            fx.phase = self.phase;
                            for x in 0..16 {
                                let c = fx.sample((x as f32 + 0.5) * MAP_W / 16.0, MAP_H * 0.6, &self.readings);
                                let cell = Rect::from_min_size(r.min + vec2(x as f32 * 6.0, 0.0), vec2(6.5, 40.0));
                                ui.painter().rect_filled(cell, 0, rgb(c));
                            }
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&s.name).size(16.0).color(TEXT));
                                let n: usize = s.look.devices.values().map(|d| d.paint.len()).sum();
                                let extra = if n > 0 { format!(", {}", painted_leds(n)) } else { String::new() };
                                ui.label(RichText::new(format!("{}{extra}", info(&s.look.effect.id).name.get())).color(DIM));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(tr("Delete", "Apagar", "Borrar")).clicked() {
                                    remove = Some(i);
                                }
                                if primary(ui, tr("Use", "Usar", "Usar")).clicked() {
                                    apply = Some(i);
                                }
                            });
                        });
                    });
                }
            });
            if let Some(i) = apply {
                let look = self.project.scenes[i].look.clone();
                self.project.look.apply_scene(&look);
            }
            if let Some(i) = remove {
                // The name and the look go back to the screen, so it can be saved again.
                self.scene_name = self.project.scenes.remove(i).name;
            }
        });
    }

    // ---------- settings ----------

    fn settings_view(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| {
            title(
                ui,
                View::Settings.title(),
                tr(
                    "Everything is stored on this computer.",
                    "Tudo fica guardado neste computador.",
                    "Todo se guarda en este equipo.",
                ),
            );
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(620.0);
            self.language_settings(ui);
            self.startup_settings(ui);
            self.background_settings(ui);
            section(
                ui,
                tr("Connection to the lights", "Conexão com as luzes", "Conexión con las luces"),
            );
            let auto = i18n::AUTO_CONNECT.get();
            ui.checkbox(
                &mut self.project.auto_connect,
                trf!(
                    "{auto} when the program opens",
                    "{auto} ao abrir o programa",
                    "{auto} al abrir el programa"
                ),
            );
            ui.checkbox(
                &mut self.project.restore_on_exit,
                tr(
                    "When disconnecting, give the lights back to the mode they were in",
                    "Ao desconectar, devolver as luzes ao modo em que estavam",
                    "Al desconectar, devolver las luces al modo en que estaban",
                ),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr(
                    "The program talks to the lights through OpenRGB, a free program that it opens without a window and closes on exit. \
                     Don't use two lights programs at the same time.",
                    "O programa conversa com as luzes pelo OpenRGB, um programa gratuito que ele abre sem janela e fecha ao sair. \
                     Não use dois programas de luzes ao mesmo tempo.",
                    "El programa habla con las luces mediante OpenRGB, un programa gratuito que abre sin ventana y cierra al salir. \
                     No uses dos programas de luces a la vez.",
                ))
                .color(DIM),
            );
            section(ui, tr("Smoothness", "Fluidez", "Fluidez"));
            row(ui, tr("Frames per second", "Quadros por segundo", "Fotogramas por segundo"), |ui| {
                ui.add(Slider::new(&mut self.project.fps, 10..=60));
            });
            ui.label(
                RichText::new(tr(
                    "If any device stutters, lower this number. 30 usually works for all of them.",
                    "Se algum aparelho engasgar, abaixe. 30 costuma servir para todos.",
                    "Si algún dispositivo se atasca, baja este número. 30 suele servir para todos.",
                ))
                .color(DIM),
            );
            section(ui, tr("Sensors", "Sensores", "Sensores"));
            let cpu = trf!(
                "CPU usage: {c:.0}%.",
                "Uso do processador: {c:.0}%.",
                "Uso del procesador: {c:.0}%.",
                c = self.readings.cpu * 100.0
            );
            let fx = info("temperatura").name.get();
            let temp = if self.readings.has_temp {
                trf!(
                    " CPU temperature: {t:.0} °C.",
                    " Temperatura do processador: {t:.0} °C.",
                    " Temperatura del procesador: {t:.0} °C.",
                    t = self.readings.temp
                )
            } else if cfg!(windows) {
                trf!(
                    " Windows did not provide the temperature, so the {fx} effect follows CPU usage. \
                      On some PCs it shows up when NexRGB is opened as administrator.",
                    " O Windows não liberou a temperatura, então o efeito {fx} segue o uso do processador. \
                      Em alguns PCs ela aparece ao abrir o NexRGB como administrador.",
                    " Windows no proporcionó la temperatura, así que el efecto {fx} sigue el uso del procesador. \
                      En algunos PC aparece al abrir NexRGB como administrador."
                )
            } else {
                trf!(
                    " This computer doesn't report the temperature, so the {fx} effect follows CPU usage.",
                    " Este computador não informa a temperatura, então o efeito {fx} segue o uso do processador.",
                    " Este equipo no informa la temperatura, así que el efecto {fx} sigue el uso del procesador."
                )
            };
            ui.label(RichText::new(cpu + &temp).color(DIM));
            section(ui, tr("Privacy", "Privacidade", "Privacidad"));
            let fx = info("som").name.get();
            ui.label(
                RichText::new(trf!(
                    "No account, no internet and no data collection. The {fx} effect listens only to the audio coming out of the PC, \
                     while it is in use, and records nothing.",
                    "Sem conta, sem internet e sem coleta de dados. O efeito de som escuta só o áudio que sai do PC, \
                     enquanto estiver em uso, e não grava nada.",
                    "Sin cuenta, sin internet y sin recopilación de datos. El efecto {fx} escucha solo el audio que sale del PC, \
                     mientras está en uso, y no graba nada.",
                ))
                .color(DIM),
            );
            if let Some(e) = &self.save_error {
                ui.add_space(12.0);
                let msg = trf!(
                    "Couldn't save your settings: {e}",
                    "Não consegui salvar seus ajustes: {e}",
                    "No pude guardar tus ajustes: {e}"
                );
                ui.label(RichText::new(msg).color(BAD));
            }
            });
        });
    }

    /// Always the first section, and titled in both languages so it can be found from any of them.
    fn language_settings(&mut self, ui: &mut Ui) {
        section(
            ui,
            tr(
                "Language / Idioma",
                "Idioma / Language",
                "Idioma / Language",
            ),
        );
        let system = trf!(
            "System language ({name})",
            "Idioma do sistema ({name})",
            "Idioma del sistema ({name})",
            name = i18n::system().name()
        );
        let mut choice = self.project.language;
        let shown = choice.map_or_else(|| system.clone(), |l| l.name().to_string());
        egui::ComboBox::from_id_salt("idioma")
            .selected_text(shown)
            .width(260.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, None, &system);
                for l in Lang::ALL {
                    ui.selectable_value(&mut choice, Some(l), l.name());
                }
            });
        if choice != self.project.language {
            self.set_language(choice);
        }
    }

    /// Applies to the whole window and the tray menu at once, and is saved with the settings.
    fn set_language(&mut self, choice: Option<Lang>) {
        self.project.language = choice;
        i18n::set(choice);
        if let Some(t) = &self.tray {
            t.refresh();
        }
    }

    fn background_settings(&mut self, ui: &mut Ui) {
        section(ui, tr("Background", "Segundo plano", "Segundo plano"));
        ui.checkbox(
            &mut self.project.close_to_tray,
            tr(
                "When closing the window with the X, keep running in the system tray",
                "Ao fechar a janela no X, continuar na bandeja do sistema",
                "Al cerrar la ventana con la X, seguir en la bandeja del sistema",
            ),
        );
        let quit = crate::tray::quit_label();
        let msg = if !self.project.close_to_tray {
            tr(
                "Closing the window quits the program, and the effects stop. If you only minimize it, they keep running.",
                "Fechar a janela encerra o programa, e os efeitos param. Com ela só minimizada, eles continuam.",
                "Cerrar la ventana cierra el programa y los efectos se detienen. Si solo la minimizas, siguen funcionando.",
            )
            .to_string()
        } else if self.shot.is_some() || self.stays_in_tray() {
            trf!(
                "The lights keep running with the window closed. Click the tray icon to open it again; \
                 to quit, use {quit} in its menu.",
                "As luzes continuam com a janela fechada. Clique no ícone da bandeja para abrir de novo; \
                 para encerrar, use {quit} no menu dele.",
                "Las luces siguen funcionando con la ventana cerrada. Haz clic en el icono de la bandeja para abrirla de nuevo; \
                 para salir, usa {quit} en su menú."
            )
        } else {
            tr(
                "This system is not showing a tray, so for now closing the window quits the program.",
                "Este sistema não está mostrando uma bandeja, então por enquanto fechar a janela encerra o programa.",
                "Este sistema no muestra una bandeja, así que por ahora cerrar la ventana cierra el programa.",
            )
            .to_string()
        };
        ui.label(RichText::new(msg).color(DIM));
    }

    fn startup_settings(&mut self, ui: &mut Ui) {
        // The user may have changed it in the system settings while this screen was open.
        if self.startup.read_at.elapsed() > Duration::from_secs(2) {
            self.startup.read();
        }
        section(
            ui,
            tr(
                "Start with the computer",
                "Iniciar com o computador",
                "Iniciar con el equipo",
            ),
        );
        let mut on = self.startup.on;
        if ui
            .checkbox(
                &mut on,
                tr(
                    "Open NexRGB when the computer starts",
                    "Abrir o NexRGB quando o computador ligar",
                    "Abrir NexRGB al encender el equipo",
                ),
            )
            .changed()
        {
            self.startup.set(on);
            // Opening without connecting would not light anything.
            self.project.auto_connect |= self.startup.on;
        }
        ui.add_enabled_ui(self.startup.on, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.checkbox(
                    &mut self.project.start_minimized,
                    tr(
                        "Start in the background, without bringing the window to the front",
                        "Começar em segundo plano, sem abrir a janela na frente",
                        "Empezar en segundo plano, sin abrir la ventana al frente",
                    ),
                );
            });
        });
        if let Some(e) = &self.startup.error {
            let msg = trf!(
                "Couldn't change the automatic start: {e}",
                "Não consegui mudar o início automático: {e}",
                "No pude cambiar el inicio automático: {e}"
            );
            ui.label(RichText::new(msg).color(BAD));
        }
        if !self.startup.on {
            return;
        }
        if !self.project.auto_connect {
            let auto = i18n::AUTO_CONNECT.get();
            let msg = trf!(
                "The lights only come on by themselves if \"{auto}\", further down, is also checked.",
                "As luzes só acendem sozinhas se \"Conectar sozinho\", logo abaixo, também estiver marcado.",
                "Las luces solo se encienden solas si \"{auto}\", más abajo, también está marcado."
            );
            ui.label(RichText::new(msg).color(ACCENT));
        }
        for r in &self.startup.rivals {
            let msg = trf!(
                "{r} also opens along with the computer, and the two fight over the lights. Turn off its start option \
                 inside it and check the autostart list in your system settings.",
                "O {r} também abre junto com o computador, e os dois disputam as luzes. Desligue a opção de início \
                 dentro dele e confira a lista de início automático nas configurações do sistema.",
                "{r} también se abre al encender el equipo, y los dos se disputan las luces. Desactiva su opción de inicio \
                 dentro de él y revisa la lista de inicio automático en los ajustes del sistema."
            );
            Frame::new()
                .fill(CARD)
                .corner_radius(8)
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(msg).color(ACCENT));
                });
        }
    }

    fn shoot(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.shot else { return };
        s.frames += 1;
        if s.frames == 120 {
            let (path, state) = (s.path.clone(), s.state.clone());
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
                move |img| {
                    let bytes: Vec<u8> = img
                        .pixels()
                        .iter()
                        .flat_map(|p| [p.r(), p.g(), p.b()])
                        .collect();
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let [w, h] = img.resolution();
                    let r = image::save_buffer(
                        &path,
                        &bytes,
                        w as u32,
                        h as u32,
                        image::ColorType::Rgb8,
                    );
                    if let Err(e) = &r {
                        eprintln!(
                            "{}",
                            trf!(
                                "couldn't save the image: {e}",
                                "não consegui salvar a imagem: {e}",
                                "no pude guardar la imagen: {e}"
                            )
                        );
                    }
                    state.store(if r.is_ok() { 1 } else { 2 }, Ordering::SeqCst);
                },
            )));
        }
    }
}

impl App {
    /// Hides the window without closing it. Does not work on Wayland.
    fn hide(&mut self, ctx: &egui::Context) {
        self.save_if_changed();
        self.inbox.set_hidden(true);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }

    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
            self.undo();
        }
        Panel::left("menu")
            .exact_size(196.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(12, 0)),
            )
            .show(ui, |ui| self.nav(ui));
        Panel::top("topo")
            .exact_size(58.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| self.top(ui));
        match self.view {
            View::Map => self.map_view(ui),
            View::Effects => self.effects_view(ui),
            View::Devices => self.devices_view(ui),
            View::Paint => self.paint_view(ui),
            View::Scenes => self.scenes_view(ui),
            View::Settings => self.settings_view(ui),
        }
        self.push(&ctx);
        self.shoot(&ctx);
        let wait = if self.shot.is_some() {
            0
        } else if ctx.input(|i| i.focused) {
            33
        } else {
            80
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.pull();
        if std::mem::take(&mut self.tuck_away) && self.project.start_minimized {
            if cfg!(not(target_os = "linux")) && self.stays_in_tray() {
                self.hide(ctx);
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        }
        match self.inbox.take() {
            Some(Ask::Quit) => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Some(Ask::Show) => {
                self.inbox.set_hidden(false);
                for c in [
                    ViewportCommand::Visible(true),
                    ViewportCommand::Minimized(false),
                    ViewportCommand::Focus,
                ] {
                    ctx.send_viewport_cmd(c);
                }
            }
            None => {}
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if !self.stays_in_tray() {
                self.quitting = true;
            } else if cfg!(not(target_os = "linux")) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.hide(ctx);
            }
            // On Linux the window really closes, and `rest_in_tray` takes over from there.
        }
        if let Some(s) = &self.shot {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
            let state = s.state.load(Ordering::SeqCst);
            if state == 1 {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else if state == 2 || s.began.elapsed() > Duration::from_secs(20) {
                eprintln!(
                    "{}",
                    trf!(
                        "the image wasn't ready ({n} frames drawn)",
                        "a imagem não ficou pronta ({n} quadros desenhados)",
                        "la imagen no quedó lista ({n} fotogramas dibujados)",
                        n = s.frames
                    )
                );
                std::process::exit(1);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self) {
        self.save_if_changed();
    }
}

/// The window. The program lives outside it, so it can stay in the tray after the window closes.
pub struct Window(pub Rc<RefCell<App>>);

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.0.borrow_mut().logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.0.borrow_mut().ui(ui, frame);
    }

    fn on_exit(&mut self) {
        self.0.borrow_mut().on_exit();
    }
}

// ---------- building blocks ----------

type KeyTest = fn(&str) -> bool;

const KEY_GROUPS: &[(Text, KeyTest)] = &[
    (Text::new("WASD", "WASD", "WASD"), |k| {
        matches!(k, "W" | "A" | "S" | "D")
    }),
    (Text::new("Arrows", "Setas", "Flechas"), |k| {
        k.ends_with("Arrow")
    }),
    (Text::new("Letters", "Letras", "Letras"), |k| {
        k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic())
    }),
    (Text::new("Numbers", "Números", "Números"), |k| {
        k.len() == 1 && k.chars().all(|c| c.is_ascii_digit())
    }),
    (Text::new("F1 to F12", "F1 a F12", "F1 a F12"), |k| {
        k.len() > 1 && k.starts_with('F') && k[1..].chars().all(|c| c.is_ascii_digit())
    }),
    (
        Text::new("Numpad", "Teclado numérico", "Teclado numérico"),
        |k| k.starts_with("Number Pad") || k == "Num Lock",
    ),
];

fn theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = Color32::from_rgb(13, 14, 17);
        v.override_text_color = None;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, ON_ACCENT);
        v.hyperlink_color = ACCENT;
        v.slider_trailing_fill = true;
        for (w, fill, text) in [
            (&mut v.widgets.noninteractive, PANEL, TEXT),
            (&mut v.widgets.inactive, CARD_HI, TEXT),
            (&mut v.widgets.hovered, Color32::from_rgb(58, 62, 74), TEXT),
            (&mut v.widgets.active, Color32::from_rgb(72, 76, 90), TEXT),
            (&mut v.widgets.open, CARD_HI, TEXT),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.fg_stroke = Stroke::new(1.0, text);
            w.corner_radius = CornerRadius::same(7);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.slider_width = 122.0;
        s.interaction.selectable_labels = false;
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(19.0));
    });
}

fn panel_frame() -> Frame {
    Frame::new().fill(PANEL).inner_margin(Margin {
        left: 18,
        right: 10,
        top: 18,
        bottom: 10,
    })
}

fn title(ui: &mut Ui, t: &str, sub: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(t).size(24.0).color(TEXT));
        ui.label(RichText::new(sub).color(DIM));
    });
}

fn section(ui: &mut Ui, t: &str) {
    ui.add_space(16.0);
    ui.label(RichText::new(t).size(15.0).strong().color(TEXT));
    ui.add_space(2.0);
}

/// Width of a text in the given size, as it will be drawn.
fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(size), TEXT)
        .size()
        .x
}

/// "3 devices" / "1 device".
fn devices_count(n: usize) -> String {
    let word = match (i18n::current(), n == 1) {
        (Lang::En, true) => "device",
        (Lang::En, false) => "devices",
        (Lang::Pt, true) => "aparelho",
        (Lang::Pt, false) => "aparelhos",
        (Lang::Es, true) => "dispositivo",
        (Lang::Es, false) => "dispositivos",
    };
    format!("{n} {word}")
}

/// Returns "painted" in the current language, agreeing in number with `n`.
fn painted_word(n: usize) -> &'static str {
    match (i18n::current(), n == 1) {
        (Lang::En, _) => "painted",
        (_, true) => "pintado",
        (_, false) => "pintados",
    }
}

/// "3 painted" / "1 painted": how many LEDs were painted by hand.
fn painted(n: usize) -> String {
    format!("{n} {}", painted_word(n))
}

/// "3 LEDs painted" / "1 LED painted".
fn painted_leds(n: usize) -> String {
    format!("{} {}", leds(n), painted_word(n))
}

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        // Wide enough for the text in any language, and never narrower than the usual column.
        let w = (text_width(ui, label, 14.0) + 10.0).max(88.0);
        ui.allocate_ui_with_layout(vec2(w, 24.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(w);
            ui.label(RichText::new(label).color(DIM));
        });
        add(ui);
    });
}

fn percent(ui: &mut Ui, v: &mut f32) {
    ui.add(
        Slider::new(v, 0.0..=1.0)
            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
            .custom_parser(|s| {
                s.trim()
                    .trim_end_matches('%')
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .map(|v| v / 100.0)
            }),
    );
}

fn primary(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).color(ON_ACCENT).strong()).fill(ACCENT))
}

fn swatch(ui: &mut Ui, c: Rgb, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let edge = if on {
        Stroke::new(2.5, ACCENT)
    } else {
        Stroke::new(1.0, LINE)
    };
    ui.painter().rect(r, 7, rgb(c), edge, StrokeKind::Inside);
    let name = trf!(
        "Color {} {} {}",
        "Cor {} {} {}",
        "Color {} {} {}",
        c[0],
        c[1],
        c[2]
    );
    access(&resp, &name, on);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Gives the control a name for screen readers.
fn access(r: &Response, name: &str, on: bool) {
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
}

fn effect_picker(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, e: &mut EffectCfg) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(e.info().name.get())
        .width(ui.available_width() - 8.0)
        .height(420.0)
        .show_ui(ui, |ui| {
            for (g, n) in Group::ALL {
                ui.label(RichText::new(n.get()).size(12.0).color(DIM));
                for i in EFFECTS.iter().filter(|i| i.group == g) {
                    if ui.selectable_label(e.id == i.id, i.name.get()).clicked() && e.id != i.id {
                        *e = EffectCfg::new(i.id);
                    }
                }
            }
        });
}

fn effect_controls(ui: &mut Ui, e: &mut EffectCfg) {
    let i = e.info();
    ui.add_space(6.0);
    if i.speed {
        row(ui, tr("Speed", "Velocidade", "Velocidad"), |ui| {
            ui.add(
                Slider::new(&mut e.speed, 0.0..=4.0)
                    .fixed_decimals(1)
                    .suffix("×"),
            );
        });
    }
    if i.size {
        row(ui, tr("Size", "Tamanho", "Tamaño"), |ui| {
            ui.add(
                Slider::new(&mut e.size, 0.3..=3.0)
                    .fixed_decimals(1)
                    .suffix("×"),
            );
        });
    }
    if i.angle {
        row(ui, tr("Direction", "Direção", "Dirección"), |ui| {
            ui.add(
                Slider::new(&mut e.angle, 0.0..=360.0)
                    .step_by(5.0)
                    .suffix("°")
                    .fixed_decimals(0),
            );
        });
    }
    if !i.colors.is_empty() {
        section(
            ui,
            if i.colors.len() == 1 {
                tr("Color", "Cor", "Color")
            } else {
                tr("Colors", "Cores", "Colores")
            },
        );
        e.colors
            .resize(i.colors.len().max(e.colors.len()), [255; 3]);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(52.0, 34.0);
            for c in &mut e.colors {
                ui.color_edit_button_srgb(c);
            }
        });
        if i.colors.len() == 1 {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                for c in QUICK.iter().take(10) {
                    if swatch(ui, *c, e.colors[0] == *c).clicked() {
                        e.colors[0] = *c;
                    }
                }
            });
        } else {
            section(
                ui,
                tr(
                    "Ready-made palettes",
                    "Combinações prontas",
                    "Paletas predefinidas",
                ),
            );
            for (name, pal) in PALETTES {
                let name = name.get();
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, 7, if resp.hovered() { CARD_HI } else { CARD });
                p.text(
                    pos2(r.left() + 12.0, r.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(13.5),
                    TEXT,
                );
                for (k, c) in pal.iter().enumerate() {
                    p.circle_filled(
                        pos2(r.right() - 58.0 + k as f32 * 20.0, r.center().y),
                        7.0,
                        rgb(*c),
                    );
                }
                access(&resp, name, false);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    let n = i.colors.len();
                    // With two colors, use the ends of the combination.
                    e.colors = if n == 2 {
                        vec![pal[0], pal[pal.len() - 1]]
                    } else {
                        pal.to_vec()
                    };
                }
            }
        }
    }
    if *e
        != (EffectCfg {
            phase: e.phase,
            ..EffectCfg::new(i.id)
        })
    {
        ui.add_space(12.0);
        if ui
            .button(tr(
                "Reset to default",
                "Voltar ao padrão",
                "Restablecer valores",
            ))
            .clicked()
        {
            *e = EffectCfg::new(i.id);
        }
    }
    ui.add_space(12.0);
}

fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Raises a color to a minimum, so that an unlit LED stays visible on screen as dark plastic.
fn lift(c: Color32) -> Color32 {
    Color32::from_rgb(c.r().max(34), c.g().max(35), c.b().max(40))
}

fn ink(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 125.0 {
        Color32::from_rgb(15, 15, 18)
    } else {
        Color32::WHITE
    }
}

/// Lowercase without accents, for the search.
fn fold(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

fn sample_image(fx: &EffectCfg, s: &Readings, w: usize, h: usize, dim: f32) -> ColorImage {
    let px = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            let c = fx.sample(x / w as f32 * MAP_W, y / h as f32 * MAP_H, s);
            rgb(c.map(|v| (v as f32 * dim) as u8))
        })
        .collect();
    ColorImage::new([w, h], px)
}

fn paint_texture(ui: &Ui, tex: &TextureHandle, r: Rect, radius: impl Into<CornerRadius>) {
    egui::Image::from_texture((tex.id(), r.size()))
        .corner_radius(radius)
        .paint_at(ui, r);
}

/// Draws a label with the device's name, always inside the map.
fn tag(p: &egui::Painter, area: Rect, over: Rect, text: &str) {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(13.0), TEXT);
    let size = g.size() + vec2(16.0, 8.0);
    let y = if over.top() - size.y - 6.0 > area.top() {
        over.top() - size.y - 6.0
    } else {
        over.bottom() + 6.0
    };
    let x = over.left().clamp(
        area.left() + 4.0,
        (area.right() - size.x - 4.0).max(area.left() + 4.0),
    );
    let r = Rect::from_min_size(pos2(x, y), size);
    p.rect_filled(r, 6, Color32::from_rgb(20, 21, 26));
    p.galley(r.min + vec2(8.0, 4.0), g, TEXT);
}

fn nav_icon(p: &egui::Painter, c: Pos2, v: View, col: Color32) {
    let s = Stroke::new(1.6, col);
    let bx = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(c + vec2(x, y), vec2(w, h));
    match v {
        View::Map => {
            p.rect_stroke(bx(-8.0, -6.5, 16.0, 13.0), 3, s, StrokeKind::Middle);
            p.rect_filled(bx(-5.0, 0.0, 7.0, 3.5), 1, col);
            p.rect_filled(bx(3.5, -3.5, 2.0, 7.0), 1, col);
        }
        View::Effects => {
            for i in 0..4 {
                let h = [5.0, 11.0, 8.0, 14.0][i];
                p.rect_filled(bx(-8.0 + i as f32 * 4.5, -h / 2.0, 2.6, h), 1, col);
            }
        }
        View::Devices => {
            p.rect_stroke(bx(-6.0, -6.0, 12.0, 12.0), 2, s, StrokeKind::Middle);
            for d in [-3.0, 3.0] {
                p.line_segment([c + vec2(d, -9.0), c + vec2(d, -6.0)], s);
                p.line_segment([c + vec2(d, 6.0), c + vec2(d, 9.0)], s);
            }
        }
        View::Paint => {
            p.line_segment(
                [c + vec2(7.0, -7.0), c + vec2(-1.0, 1.0)],
                Stroke::new(2.6, col),
            );
            p.circle_filled(c + vec2(-4.0, 4.0), 3.6, col);
        }
        View::Scenes => {
            for i in 0..2 {
                for j in 0..2 {
                    p.rect_filled(
                        bx(-7.5 + i as f32 * 8.5, -7.5 + j as f32 * 8.5, 6.5, 6.5),
                        2,
                        col,
                    );
                }
            }
        }
        View::Settings => {
            for (i, x) in [-3.0f32, 4.0, -1.0].into_iter().enumerate() {
                let y = -6.0 + i as f32 * 6.0;
                p.line_segment([c + vec2(-8.0, y), c + vec2(8.0, y)], s);
                p.circle_filled(c + vec2(x, y), 2.8, col);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hand {
        ctx: egui::Context,
        app: App,
        t: f64,
        /// Every text drawn in the last frame, with its position.
        texts: Vec<(Pos2, String)>,
    }

    /// Collects the text of a drawn shape.
    fn collect(shape: &Shape, out: &mut Vec<(Pos2, String)>) {
        match shape {
            Shape::Text(t) => out.push((t.pos, t.galley.text().to_string())),
            Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    impl Hand {
        /// Opens the screens without a window, in English; in screenshot mode nothing is saved or
        /// connected.
        fn new(view: View) -> Self {
            Self::speaking(view, Lang::En)
        }

        /// The same, in the given language (each test runs on its own thread, so this is private
        /// to it).
        fn speaking(view: View, lang: Lang) -> Self {
            i18n::set(Some(lang));
            let ctx = egui::Context::default();
            let open = Opening {
                shot: Some("nunca.png".into()),
                view,
                port: 1,
                login: false,
                reconnect: false,
                only: None,
                project: Project::default(),
            };
            let mut app = App::new(open);
            app.attach(&ctx);
            app.startup = Startup::new(None);
            let key = |n: &str| format!("Key: {n}");
            let mut devs = sample_devices();
            devs.push(Device {
                key: "teclado".into(),
                name: "Teclado".into(),
                number: None,
                kind: Kind::Keyboard,
                location: String::new(),
                zones: vec![crate::model::Zone {
                    name: "Keyboard".into(),
                    start: 0,
                    count: 5,
                    min: 5,
                    max: 5,
                    matrix: None,
                }],
                leds: ["Escape", "W", "A", "S", "D"].map(key).to_vec(),
            });
            app.project = Project::default();
            app.project.look.ensure(&devs);
            app.settled = app.project.look.clone();
            app.paint_dev = 3;
            app.engine.lock().devices = Arc::new(devs);
            let mut h = Self {
                ctx,
                app,
                t: 0.0,
                texts: vec![],
            };
            h.step(vec![]);
            h.step(vec![]);
            h
        }

        /// Position of the first drawn text that satisfies `f`.
        fn find(&self, f: impl Fn(&str) -> bool) -> Option<Pos2> {
            self.texts.iter().find(|t| f(&t.1)).map(|t| t.0)
        }

        fn drew(&self, text: &str) -> bool {
            self.texts.iter().any(|t| t.1 == text)
        }

        fn step(&mut self, events: Vec<egui::Event>) {
            self.t += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
                time: Some(self.t),
                events,
                ..Default::default()
            };
            self.app.pull();
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            self.texts.clear();
            for s in &out.shapes {
                collect(&s.shape, &mut self.texts);
            }
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            let button = egui::PointerButton::Primary;
            self.step(vec![egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            }]);
        }

        fn drag(&mut self, path: &[Pos2]) {
            self.step(vec![egui::Event::PointerMoved(path[0])]);
            self.button(path[0], true);
            for p in &path[1..] {
                self.step(vec![egui::Event::PointerMoved(*p)]);
            }
            self.button(path[path.len() - 1], false);
            self.step(vec![]);
        }
    }

    #[test]
    fn pintar_com_arraste_e_desfazer() {
        let mut h = Hand::new(View::Paint);
        h.app.brush = [1, 2, 3];
        // Sweeps the whole keys area, row by row.
        let path: Vec<Pos2> = (0..60)
            .flat_map(|y| {
                (0..20).map(move |x| pos2(220.0 + x as f32 * 35.0, 205.0 + y as f32 * 5.0))
            })
            .collect();
        h.drag(&path);
        let painted = h.app.project.look.devices["teclado"].paint.clone();
        assert_eq!(painted.len(), 5, "{painted:?}");
        assert!(painted.values().all(|c| *c == [1, 2, 3]));
        assert_eq!(h.app.history.len(), 1, "um gesto, um passo de desfazer");
        h.app.undo();
        h.step(vec![]);
        assert!(h.app.project.look.devices["teclado"].paint.is_empty());
        assert!(h.app.history.is_empty());
    }

    #[test]
    fn arrastar_no_mapa() {
        let mut h = Hand::new(View::Map);
        let key = h.app.devices[1].key.clone();
        let before = h.app.project.look.devices[&key].zones[0].clone();
        // The map starts at (216, 148) and is 728 wide in this window.
        let k = 728.0 / MAP_W;
        let from = pos2(216.0 + before.x * k, 148.0 + before.y * k);
        h.drag(&[from, from + vec2(-20.0, 10.0), from + vec2(-91.0, 45.5)]);
        let after = &h.app.project.look.devices[&key].zones[0];
        assert!(
            (after.x - before.x + 40.0).abs() < 4.0,
            "{} -> {}",
            before.x,
            after.x
        );
        assert!(
            (after.y - before.y - 20.0).abs() < 4.0,
            "{} -> {}",
            before.y,
            after.y
        );
        assert_eq!(h.app.selected, Some((1, 0)));
    }

    #[test]
    fn escolher_efeito_e_aplicar_cena() {
        let mut h = Hand::new(View::Effects);
        h.drag(&[pos2(819.0, 464.0)]);
        assert_eq!(h.app.project.look.effect.id, "espiral");
        let scene = h.app.project.look.clone();
        let look = &mut h.app.project.look;
        look.effect = EffectCfg::new("fogo");
        let cfg = look.devices.get_mut("teclado").unwrap();
        cfg.paint.insert(0, [9, 9, 9]);
        cfg.enabled = false;
        cfg.zones[0].x = 12.0;
        look.apply_scene(&scene);
        assert_eq!(look.effect.id, "espiral");
        let cfg = &look.devices["teclado"];
        assert!(cfg.paint.is_empty());
        assert!(
            !cfg.enabled && cfg.zones[0].x == 12.0,
            "a cena não muda o que descreve o PC"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ligar_o_inicio_pela_tela() {
        let root = autostart::test_dir("tela");
        let mut h = Hand::new(View::Settings);
        h.app.startup = Startup::new(Some(root.clone()));
        h.step(vec![]);
        // The language section comes first, so look for the checkbox by its text, then click
        // its box (at the left edge of the label).
        let at = h
            .find(|t| t == "Open NexRGB when the computer starts")
            .expect("the option is on screen");
        let click = pos2(228.0, at.y + 8.0);
        assert!(at.x > click.x, "{at:?}");
        h.drag(&[click]);
        assert!(h.app.startup.on, "{:?}", h.app.startup.error);
        assert!(h.app.startup.error.is_none() && autostart::is_on(&root));
        assert!(
            h.app.project.auto_connect,
            "abrir sem conectar não acenderia nada"
        );
        assert_eq!(h.app.project.language, None, "the language was not touched");
        h.drag(&[click]);
        assert!(!h.app.startup.on && !autostart::is_on(&root));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn todas_as_telas_abrem() {
        for lang in Lang::ALL {
            for (v, name, _) in View::ALL {
                let h = Hand::speaking(v, lang);
                // Every screen shows its name in the language asked for, in the menu.
                assert!(
                    h.drew(name.in_lang(lang)),
                    "{lang:?} {}",
                    name.in_lang(lang)
                );
            }
        }
    }

    /// Picking a language in the settings changes every text on the next frame, saves the
    /// choice with the other settings, and leaves the scenes and the undo history alone.
    #[test]
    fn trocar_o_idioma_pela_tela_muda_tudo_na_hora() {
        let mut h = Hand::new(View::Settings);
        assert!(h.drew("Settings") && h.drew("Effects") && h.drew("Connect to the lights"));
        assert!(
            h.find(|t| t == "Language / Idioma").is_some(),
            "first section"
        );
        let history = h.app.history.len();
        let scenes = h.app.project.scenes.clone();
        let pick = |h: &mut Hand, shown: &str, wanted: &str| {
            let at = h.find(|t| t.starts_with(shown)).expect(shown);
            h.drag(&[at + vec2(10.0, 8.0)]);
            h.step(vec![]);
            let item = h.find(|t| t.starts_with(wanted)).expect(wanted);
            h.drag(&[item + vec2(10.0, 8.0)]);
            h.step(vec![]);
        };
        pick(&mut h, "System language (", "Español");
        assert_eq!(h.app.project.language, Some(Lang::Es));
        // In screenshot mode `saved` never changes, so this only checks that the project now differs
        // from the saved one in the language, which is what makes the app save.
        assert_ne!(h.app.project.language, h.app.saved.language);
        assert_eq!(i18n::current(), Lang::Es);
        assert!(h.drew("Ajustes") && h.drew("Efectos") && h.drew("Conectar a las luces"));
        assert!(!h.drew("Settings") && !h.drew("Connect to the lights"));
        assert!(h.find(|t| t == "Idioma / Language").is_some());
        assert!(h.drew("Abrir NexRGB al encender el equipo"));
        pick(&mut h, "Español", "Português (Brasil)");
        assert_eq!(h.app.project.language, Some(Lang::Pt));
        assert!(h.drew("Aparelhos") && h.drew("Conectar às luzes"));
        pick(&mut h, "Português (Brasil)", "Idioma do sistema (");
        assert_eq!(h.app.project.language, None);
        assert_eq!(i18n::current(), i18n::system());
        assert_eq!(h.app.history.len(), history);
        assert_eq!(h.app.project.scenes, scenes);
    }

    /// Every other screen follows a language change made from outside the settings.
    #[test]
    fn cada_tela_acompanha_o_idioma() {
        // One text from each screen's body (not the menu), in the order of `View::ALL`.
        let bodies = [
            [
                "Drag each device to where it really sits. The effect sweeps across all of them together.",
                "Arraste cada aparelho para onde ele fica de verdade. O efeito atravessa todos juntos.",
                "Arrastra cada dispositivo al lugar donde está de verdad. El efecto los recorre todos a la vez.",
            ],
            ["Search effects", "Buscar efeito", "Buscar efecto"],
            [
                "Control this device",
                "Controlar este aparelho",
                "Controlar este dispositivo",
            ],
            ["Tools", "Ferramentas", "Herramientas"],
            [
                "Save current scene",
                "Salvar cena atual",
                "Guardar escena actual",
            ],
            [
                "Open NexRGB when the computer starts",
                "Abrir o NexRGB quando o computador ligar",
                "Abrir NexRGB al encender el equipo",
            ],
        ];
        for ((v, name, _), body) in View::ALL.into_iter().zip(bodies) {
            let mut h = Hand::new(v);
            assert!(
                h.drew(name.in_lang(Lang::En)) && h.drew(body[0]),
                "{body:?}"
            );
            for (lang, now, gone) in [(Lang::Pt, 1, 0), (Lang::Es, 2, 1)] {
                h.app.set_language(Some(lang));
                h.step(vec![]);
                assert!(h.drew(name.in_lang(lang)), "{}", name.in_lang(lang));
                assert!(h.drew(body[now]), "{lang:?}: {}", body[now]);
                assert!(
                    !h.drew(body[gone]),
                    "{lang:?}: old text left: {}",
                    body[gone]
                );
            }
        }
    }

    /// An error that is already on screen changes language with the rest of the window.
    #[test]
    fn erro_na_tela_troca_de_idioma() {
        let mut h = Hand::new(View::Map);
        h.app.engine.lock().status = Status::Failed(crate::engine::Failure::OtherProgram);
        h.step(vec![]);
        assert!(
            h.drew("Another lights program is open. Close it and click \"Connect to the lights\".")
        );
        assert!(h.drew("Not connected"));
        h.app.set_language(Some(Lang::Es));
        h.step(vec![]);
        assert!(h.drew(
            "Hay otro programa de luces abierto. Ciérralo y haz clic en \"Conectar a las luces\"."
        ));
        assert!(h.drew("No conectado") && h.drew("Conectar a las luces"));
    }

    /// The error of the automatic start and the one of the permission change fully with the
    /// language, detail included.
    #[test]
    fn erros_de_inicio_e_de_permissao_trocam_de_idioma() {
        let mut start = Hand::new(View::Settings);
        start.app.startup.set(true); // no settings folder in this test app
        // Only Linux has a second case to add.
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut cases = vec![(
            start,
            [
                "Couldn't change the automatic start: settings folder not found",
                "Não consegui mudar o início automático: pasta de configuração não encontrada",
                "No pude cambiar el inicio automático: no se encontró la carpeta de configuración",
            ],
        )];
        #[cfg(target_os = "linux")]
        {
            let mut perm = Hand::new(View::Map);
            perm.app.permission.missing = true;
            perm.app.permission.error = Some(
                Text::new(
                    "the authorization was canceled or denied",
                    "a autorização foi cancelada ou negada",
                    "la autorización fue cancelada o denegada",
                )
                .into(),
            );
            cases.push((
                perm,
                [
                    "Couldn't allow access: the authorization was canceled or denied.",
                    "Não consegui liberar: a autorização foi cancelada ou negada.",
                    "No pude permitir el acceso: la autorización fue cancelada o denegada.",
                ],
            ));
        }
        for (mut h, msgs) in cases {
            h.app.set_language(Some(Lang::En));
            h.step(vec![]);
            assert!(h.drew(msgs[0]), "{:?}", h.texts);
            for (now, gone, lang) in [(1, 0, Lang::Pt), (2, 1, Lang::Es)] {
                h.app.set_language(Some(lang));
                h.step(vec![]);
                assert!(h.drew(msgs[now]), "{lang:?}: {}", msgs[now]);
                assert!(!h.drew(msgs[gone]), "{lang:?}: old text left");
            }
        }
    }

    /// The texts that quote a label quote it as written in the same language.
    #[test]
    fn textos_citam_os_rotulos_certos() {
        for lang in Lang::ALL {
            let mut h = Hand::speaking(View::Settings, lang);
            h.app.startup.on = true;
            h.app.project.auto_connect = false;
            h.step(vec![]);
            let auto = i18n::AUTO_CONNECT.in_lang(lang);
            assert!(
                h.find(|t| t.starts_with(auto) && t.len() > auto.len())
                    .is_some(),
                "{lang:?}: the checkbox starts with its quoted name"
            );
            assert!(
                h.find(|t| t.contains(&format!("\"{auto}\""))).is_some(),
                "{lang:?}: the hint quotes it"
            );
            let leds_on = i18n::LEDS_ON.in_lang(lang);
            let mut h = Hand::speaking(View::Paint, lang);
            let mut devs = (*h.app.devices).clone();
            devs[0].leds.clear();
            devs[0].zones[0].count = 0;
            h.app.paint_dev = 0;
            h.app.engine.lock().devices = Arc::new(devs);
            h.step(vec![]);
            h.step(vec![]);
            assert!(
                h.find(|t| t.contains(&format!("\"{leds_on}\""))).is_some(),
                "{lang:?}: {:?}",
                h.texts
            );
        }
    }

    #[test]
    fn busca_ignora_acentos_de_qualquer_idioma() {
        assert_eq!(
            fold("  Ñandú Über Café Pôr à è ì ò ù Ação "),
            "nandu uber cafe por a e i o u acao"
        );
        let find = |lang, q: &str| {
            i18n::set(Some(lang));
            EFFECTS
                .iter()
                .filter(|e| {
                    fold(e.name.get()).contains(&fold(q)) || fold(e.about.get()).contains(&fold(q))
                })
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(find(Lang::Es, "ondulacion"), ["ondas"]);
        assert_eq!(find(Lang::Pt, "ondulacao"), ["ondas"]);
        assert_eq!(find(Lang::En, "ripples"), ["ondas"]);
        assert_eq!(find(Lang::Es, "oceano"), ["oceano"]);
        i18n::set(Some(Lang::En));
    }

    #[test]
    fn telas_aguentam_os_aparelhos_sumirem_e_voltarem() {
        for (lang, (v, _, _)) in Lang::ALL
            .into_iter()
            .flat_map(|l| View::ALL.map(|v| (l, v)))
        {
            let mut h = Hand::speaking(v, lang);
            let devs = h.app.devices.clone();
            h.app.engine.lock().devices = Arc::new(vec![]);
            h.step(vec![]);
            assert!(h.app.devices.is_empty());
            h.app.engine.lock().devices = devs;
            h.step(vec![]);
            assert_eq!(h.app.visible().len(), 4);
        }
    }

    #[test]
    fn controladora_com_zero_leds_pode_ser_ajustada() {
        for (lang, (v, _, _)) in Lang::ALL
            .into_iter()
            .flat_map(|l| View::ALL.map(|v| (l, v)))
        {
            let mut h = Hand::speaking(v, lang);
            let zone = |max| crate::model::Zone {
                name: "Addressable 1".into(),
                start: 0,
                count: 0,
                min: 0,
                max,
                matrix: None,
            };
            let dev = |key: &str, max| Device {
                key: key.into(),
                name: key.into(),
                number: None,
                kind: Kind::Strip,
                location: String::new(),
                zones: vec![zone(max)],
                leds: vec![],
            };
            h.app.engine.lock().devices =
                Arc::new(vec![dev("controladora", 120), dev("sem luz", 0)]);
            h.step(vec![]);
            assert_eq!(h.app.visible(), [0], "só a que pode ganhar LEDs");
            h.step(vec![]);
        }
    }
}
