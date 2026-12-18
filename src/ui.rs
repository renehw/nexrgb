//! Telas do programa.

use crate::autostart;
use crate::effects::{EFFECTS, EffectCfg, Group, hsv, info};
use crate::engine::{self, Cmd, Handle, Status};
use crate::model::{
    Cell, Device, Kind, MAP_H, MAP_W, Project, Rgb, Scene, Shape as ZoneShape, ZoneCfg, key_label,
    load_known_devices, sample_devices, zone_cells,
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

const PALETTES: &[(&str, &[Rgb])] = &[
    (
        "Pôr do sol",
        &[[255, 60, 120], [255, 170, 50], [90, 60, 255]],
    ),
    ("Gelo", &[[20, 60, 160], [90, 200, 255], [230, 250, 255]]),
    ("Floresta", &[[10, 70, 40], [60, 200, 90], [210, 230, 90]]),
    ("Neon", &[[255, 0, 140], [0, 240, 255], [140, 0, 255]]),
    ("Brasa", &[[120, 10, 0], [255, 80, 0], [255, 220, 90]]),
    ("Doce", &[[255, 130, 190], [150, 190, 255], [180, 255, 210]]),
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
    const ALL: [(View, &'static str, &'static str); 6] = [
        (View::Map, "Mapa", "mapa"),
        (View::Effects, "Efeitos", "efeitos"),
        (View::Devices, "Aparelhos", "aparelhos"),
        (View::Paint, "Pintar LEDs", "pintar"),
        (View::Scenes, "Cenas", "cenas"),
        (View::Settings, "Ajustes", "ajustes"),
    ];
    pub fn from_name(n: &str) -> Self {
        Self::ALL
            .iter()
            .find(|v| v.2 == n)
            .map_or(View::Map, |v| v.0)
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
    /// 0 esperando, 1 salvo, 2 falhou.
    state: Arc<AtomicU8>,
}

/// Como o programa foi aberto.
pub struct Opening {
    pub shot: Option<PathBuf>,
    pub view: View,
    pub port: u16,
    /// Aberto pelo sistema, ao ligar o computador.
    pub login: bool,
    /// Assumiu o lugar de uma cópia que controlava as luzes.
    pub reconnect: bool,
    pub only: Option<crate::single::Only>,
}

/// O que a tela de ajustes mostra sobre abrir junto com o computador.
struct Startup {
    dir: Option<PathBuf>,
    on: bool,
    rivals: Vec<String>,
    error: Option<String>,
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
            None => Some("pasta de configuração não encontrada".into()),
        };
        self.read();
    }
}

/// A permissão para alcançar as luzes, que no Linux um AppImage não consegue instalar sozinho.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct Permission {
    missing: bool,
    asking: Option<std::thread::JoinHandle<Result<(), String>>>,
    error: Option<String>,
}

pub struct App {
    engine: Handle,
    tx: Sender<Cmd>,
    thread: Option<std::thread::JoinHandle<()>>,
    // Cópia do que o motor publicou, renovada a cada quadro.
    devices: Arc<Vec<Device>>,
    frame: Vec<Vec<Rgb>>,
    status: Status,
    readings: Readings,
    phase: f32,
    project: Project,
    saved: Project,
    save_at: Instant,
    save_error: Option<String>,
    history: Vec<crate::model::Look>,
    settled: crate::model::Look,
    real_devices: bool,
    view: View,
    /// (aparelho, zona) escolhida no mapa.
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
    /// Falta tirar a janela da frente (abertura discreta, ao ligar o computador).
    tuck_away: bool,
    inbox: Inbox,
    tray: Option<Tray>,
    /// A janela está fechando para valer, não só indo para a bandeja.
    quitting: bool,
}

impl App {
    /// Começa a controlar as luzes. A janela vem depois, com `attach`.
    pub fn new(open: Opening) -> Self {
        let Opening {
            shot,
            view,
            port,
            login,
            reconnect,
            only,
        } = open;
        let mut project = Project::load();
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
        // Nos outros sistemas o ícone precisa da janela já aberta.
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
            eprintln!("não consegui atualizar o início automático: {e}");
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

    /// Uma janela nova passa a mostrar o programa.
    pub fn attach(&mut self, ctx: &egui::Context) {
        theme(ctx);
        // As imagens pertenciam à janela anterior.
        self.thumbs.clear();
        self.map_tex = None;
        self.inbox.attach(Some(ctx.clone()));
        #[cfg(not(target_os = "linux"))]
        if self.shot.is_none() && self.tray.is_none() {
            self.tray = Tray::new(self.inbox.clone());
        }
    }

    /// Fechar a janela deixa o programa na bandeja?
    fn stays_in_tray(&self) -> bool {
        self.shot.is_none()
            && self.project.close_to_tray
            && self.tray.as_ref().is_some_and(Tray::ready)
    }

    /// Aberto pelo sistema: dá para ir direto para a bandeja, sem mostrar a janela?
    #[cfg(target_os = "linux")]
    pub fn starts_in_tray(&mut self) -> bool {
        let quiet = self.tuck_away && self.project.start_minimized && self.project.close_to_tray;
        // Menos que o tempo que outra cópia espera por resposta.
        let ok = quiet
            && self
                .tray
                .as_ref()
                .is_some_and(|t| t.ready_within(Duration::from_secs(15)));
        self.tuck_away &= !ok;
        ok
    }

    /// Sem janela: espera na bandeja. Devolve falso quando é para encerrar o programa.
    ///
    /// No Wayland um programa não consegue esconder a própria janela nem trazê-la de volta, então
    /// no Linux ela fecha de verdade e outra é criada depois.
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

    /// Devolve as luzes e fecha o OpenRGB.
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
        // Um passo de "desfazer" por gesto: espera soltar o mouse.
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

    // ---------- moldura ----------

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
                    RichText::new(format!("Temperatura  {:.0} °C", self.readings.temp))
                        .size(12.5)
                        .color(DIM),
                );
            }
            ui.label(
                RichText::new(format!("Processador  {:.0}%", self.readings.cpu * 100.0))
                    .size(12.5)
                    .color(DIM),
            );
        });
    }

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let (dot, text) = match &self.status {
                Status::Off => (DIM, "Só na tela".to_string()),
                Status::Starting => (ACCENT, "Procurando as luzes…".to_string()),
                Status::On => (GOOD, format!("Controlando {} aparelhos", self.controlled())),
                Status::Failed(_) => (BAD, "Não conectado".to_string()),
            };
            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.5, dot);
            ui.label(RichText::new(text).color(TEXT));
            match self.status {
                Status::Off | Status::Failed(_) => {
                    if primary(ui, "Conectar às luzes").clicked() {
                        let _ = self.tx.send(Cmd::Connect);
                    }
                }
                Status::Starting => {
                    ui.spinner();
                    if ui.button("Cancelar").clicked() {
                        let _ = self.tx.send(Cmd::Disconnect);
                    }
                }
                Status::On => {
                    if ui.button("Desconectar").clicked() {
                        let _ = self.tx.send(Cmd::Disconnect);
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.project.lights_on {
                    "Apagar tudo"
                } else {
                    "Acender"
                };
                if ui
                    .add_sized([100.0, 30.0], egui::Button::new(label))
                    .clicked()
                {
                    self.project.lights_on = !self.project.lights_on;
                }
                ui.add_space(10.0);
                percent(ui, &mut self.project.brightness);
                ui.label(RichText::new("Brilho geral").color(DIM));
                ui.add_space(10.0);
                let can = !self.history.is_empty();
                if ui
                    .add_enabled(can, egui::Button::new("Desfazer"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    self.undo();
                }
            });
        });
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

    // ---------- mapa ----------

    fn map_view(&mut self, ui: &mut Ui) {
        Panel::right("inspetor")
            .exact_size(316.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    // Deixa a barra de rolagem fora do conteúdo.
                    ui.set_max_width(ui.available_width() - 8.0);
                    match self.selected {
                        Some((d, z)) if d < self.devices.len() => {
                            if ui.link("Voltar ao efeito geral").clicked() {
                                self.selected = None;
                            }
                            ui.add_space(6.0);
                            self.device_controls(ui, d, Some(z));
                        }
                        _ => {
                            ui.heading("Efeito geral");
                            ui.add_space(8.0);
                            effect_picker(ui, "efeito-geral", &mut self.project.look.effect);
                            effect_controls(ui, &mut self.project.look.effect);
                        }
                    }
                });
            });
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| {
            ui.horizontal(|ui| {
                title(ui, "Mapa de luz", "Arraste cada aparelho para onde ele fica de verdade. O efeito atravessa todos juntos.");
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui.button("Reorganizar").clicked() {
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
                RichText::new(format!("{} aparelhos, {total} LEDs. Clique em um aparelho para ajustar só ele.", self.visible().len()))
                    .color(DIM),
            );
        });
    }

    /// Recoloca tudo nas posições iniciais, preservando o que descreve os aparelhos.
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
                .unwrap_or_else(|_| Err("erro inesperado".into()))
                .err();
            self.permission.missing = crate::bundle::needs_permission();
            // Quem já tinha tentado conectar não precisa clicar de novo.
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
            let msg = "Falta liberar o acesso às luzes neste computador. É uma vez só, e o sistema vai pedir a senha de administrador.";
            ui.label(RichText::new(msg).color(ACCENT));
            if self.permission.asking.is_some() {
                ui.spinner();
                // Para perceber a resposta mesmo sem ninguém mexer na janela.
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            } else if primary(ui, "Liberar acesso").clicked() {
                self.permission.error = None;
                self.permission.asking = Some(std::thread::spawn(crate::bundle::allow));
            }
            if let Some(e) = &self.permission.error {
                ui.label(RichText::new(format!("Não consegui liberar: {e}.")).color(BAD));
            }
        });
        ui.add_space(10.0);
    }

    fn notice(&mut self, ui: &mut Ui) {
        #[cfg(target_os = "linux")]
        self.permission_card(ui);
        let (text, color) = match &self.status {
            Status::Failed(e) => (e.clone(), BAD),
            Status::Off if !self.real_devices => (
                "Estes são aparelhos de exemplo. Conecte para ver os do seu PC.".to_string(),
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
                    &format!("{} – {}", dev.name, dev.zone_title(z)),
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
                        format!("{}: {}", dev.name, dev.zone_title(z))
                    } else {
                        dev.name.clone()
                    };
                    tag(&p, area, hit, &label);
                }
            }
        }
    }

    // ---------- controles de um aparelho ----------

    fn device_controls(&mut self, ui: &mut Ui, d: usize, zone: Option<usize>) {
        let devices = self.devices.clone();
        let dev = &devices[d];
        let connected = self.status == Status::On;
        ui.heading(&dev.name);
        ui.label(
            RichText::new(format!("{} com {} LEDs", dev.kind.label(), dev.leds.len())).color(DIM),
        );
        ui.add_space(8.0);
        let mut paint = false;
        let mut identify = false;
        ui.horizontal(|ui| {
            paint = ui.button("Pintar LEDs").clicked();
            identify = ui
                .button("Piscar")
                .on_hover_text("Pisca em branco para você achar o aparelho")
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
        ui.checkbox(&mut cfg.enabled, "Controlar este aparelho")
            .on_hover_text("Desmarcado, o programa não envia nada a ele");
        row(ui, "Brilho", |ui| percent(ui, &mut cfg.brightness));

        section(ui, "Efeito");
        let mut follow = cfg.own_effect.is_none();
        if ui.checkbox(&mut follow, "Seguir o efeito geral").changed() {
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
                "Posição e formato".into()
            };
            section(ui, &heading);
            if info.resizable() {
                row(ui, "LEDs ligados", |ui| {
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
                    (true, false) => "O novo número vale quando você conectar.",
                    (true, true) => "Aplicando o novo número…",
                    _ => "Se parte da fita ou ventoinha fica apagada, aumente este número.",
                };
                ui.label(RichText::new(hint).size(12.5).color(DIM));
                ui.add_space(4.0);
            }
            row(ui, "Formato", |ui| {
                let name = ZoneShape::ALL
                    .iter()
                    .find(|s| s.0 == zc.shape)
                    .map_or("", |s| s.1);
                egui::ComboBox::from_id_salt(("formato", &dev.key, z))
                    .selected_text(name)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (s, n) in ZoneShape::ALL {
                            ui.selectable_value(&mut zc.shape, s, n);
                        }
                    });
            });
            row(ui, "Tamanho", |ui| {
                ui.add(Slider::new(&mut zc.scale, 3.0..=24.0).show_value(false));
            });
            row(ui, "Rotação", |ui| {
                ui.add(
                    Slider::new(&mut zc.rot, -180.0..=180.0)
                        .step_by(5.0)
                        .suffix("°")
                        .fixed_decimals(0),
                );
            });
        }

        section(ui, "Ajuste de branco");
        ui.label(
            RichText::new("Se o branco parece azulado ou rosado, abaixe a cor que sobra.")
                .size(12.5)
                .color(DIM),
        );
        for (i, n) in ["Vermelho", "Verde", "Azul"].into_iter().enumerate() {
            row(ui, n, |ui| percent(ui, &mut cfg.gain[i]));
        }
        ui.add_space(12.0);
    }

    // ---------- efeitos ----------

    fn effects_view(&mut self, ui: &mut Ui) {
        Panel::right("ajuste-efeito")
            .exact_size(316.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    let e = &mut self.project.look.effect;
                    ui.heading(e.info().name);
                    ui.label(RichText::new(e.info().about).color(DIM));
                    ui.add_space(8.0);
                    effect_controls(ui, e);
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(
                    ui,
                    "Efeitos",
                    "Todos liberados, sem conta. Clique para aplicar em todos os aparelhos.",
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Buscar efeito")
                            .desired_width(180.0)
                            .margin(Margin::symmetric(10, 7)),
                    );
                    ui.add_space(6.0);
                    if ui
                        .selectable_label(self.group.is_none() && !self.only_favorites, "Todos")
                        .clicked()
                    {
                        self.group = None;
                        self.only_favorites = false;
                    }
                    for (g, n) in Group::ALL {
                        if ui.selectable_label(self.group == Some(g), n).clicked() {
                            self.group = Some(g);
                            self.only_favorites = false;
                        }
                    }
                    if ui
                        .selectable_label(self.only_favorites, "Favoritos")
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
                        q.is_empty() || fold(e.name).contains(&q) || fold(e.about).contains(&q)
                    })
                    .collect();
                if list.is_empty() {
                    let msg = if self.only_favorites && q.is_empty() {
                        "Nenhum favorito ainda. Clique na estrela de um efeito para guardá-lo aqui."
                    } else {
                        "Nenhum efeito encontrado com essa busca."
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
            e.name,
            FontId::proportional(15.0),
            TEXT,
        );
        let about = p.with_clip_rect(r.shrink(6.0));
        about.text(
            pos2(r.left() + 12.0, img_rect.bottom() + 39.0),
            Align2::LEFT_CENTER,
            e.about,
            FontId::proportional(12.0),
            DIM,
        );
        if current {
            p.rect_stroke(r, 10, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
        access(&resp, e.name, current);
        let fav = self.project.favorites.iter().any(|f| f == e.id);
        let star = Rect::from_center_size(
            pos2(r.right() - 20.0, img_rect.bottom() + 19.0),
            vec2(26.0, 26.0),
        );
        let sr = ui
            .interact(star, Id::unique(("fav", e.id)), Sense::click())
            .on_hover_text("Favorito");
        access(&sr, "Favorito", fav);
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

    // ---------- aparelhos ----------

    /// Conectado, mas sem nada para mostrar: o único aparelho foi desligado da tomada, por exemplo.
    fn no_devices(&mut self, ui: &mut Ui, name: &str) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(ui, name, "Nenhum aparelho com luz foi encontrado.");
                ui.add_space(12.0);
                self.notice(ui);
                ui.label(
                    RichText::new(
                        "Confira se ele está ligado ao PC. Quando voltar, aparece aqui sozinho.",
                    )
                    .color(DIM),
                );
            });
    }

    fn devices_view(&mut self, ui: &mut Ui) {
        if self.devices.is_empty() {
            return self.no_devices(ui, "Aparelhos");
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
                    "Aparelhos",
                    "Escolha um para ajustar brilho, efeito e cores só nele.",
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
                            &dev.name,
                            FontId::proportional(16.0),
                            TEXT,
                        );
                        let fx = cfg
                            .own_effect
                            .as_ref()
                            .map_or("segue o efeito geral".into(), |e| {
                                format!("efeito {}", e.info().name)
                            });
                        let mut line =
                            format!("{}, {} LEDs, {fx}", dev.kind.label(), dev.leds.len());
                        if !cfg.paint.is_empty() {
                            line += &format!(", {} pintados", cfg.paint.len());
                        }
                        p.text(
                            r.min + vec2(18.0, 46.0),
                            Align2::LEFT_CENTER,
                            line,
                            FontId::proportional(13.0),
                            DIM,
                        );
                        let state = if !cfg.enabled {
                            ("Não controlar", DIM)
                        } else if self.status == Status::On {
                            ("Controlando", GOOD)
                        } else {
                            ("Pronto para conectar", DIM)
                        };
                        p.text(
                            pos2(r.right() - 18.0, r.top() + 24.0),
                            Align2::RIGHT_CENTER,
                            state.0,
                            FontId::proportional(13.0),
                            state.1,
                        );
                        // Tira com as cores atuais.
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
                        access(&resp, &dev.name, i == d);
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.selected = Some((i, 0));
                        }
                        ui.add_space(4.0);
                    }
                });
            });
    }

    // ---------- pintura ----------

    fn paint_view(&mut self, ui: &mut Ui) {
        if self.devices.is_empty() {
            return self.no_devices(ui, "Pintar LEDs");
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
                    ui.heading("Ferramentas");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        for (t, n, tip) in [
                            (Tool::Brush, "Pincel", "Pinta o LED com a cor escolhida"),
                            (Tool::Eraser, "Borracha", "O LED volta a seguir o efeito"),
                            (Tool::Picker, "Conta-gotas", "Copia a cor de um LED"),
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
                    section(ui, "Cor do pincel");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().interact_size = vec2(64.0, 32.0);
                        ui.color_edit_button_srgb(&mut self.brush);
                        ui.label(
                            RichText::new("Clique para escolher qualquer cor")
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
                        section(ui, "Pintar um grupo de teclas");
                        ui.horizontal_wrapped(|ui| {
                            for (name, test) in KEY_GROUPS {
                                if ui.button(*name).clicked() {
                                    for (i, l) in dev.leds.iter().enumerate() {
                                        if test(l.strip_prefix("Key: ").unwrap_or(l)) {
                                            cfg.paint.insert(i, brush);
                                        }
                                    }
                                }
                            }
                        });
                    }
                    section(ui, "Aparelho inteiro");
                    ui.horizontal(|ui| {
                        if ui.button("Pintar tudo").clicked() {
                            cfg.paint = (0..dev.leds.len()).map(|i| (i, brush)).collect();
                        }
                        if ui
                            .add_enabled(!cfg.paint.is_empty(), egui::Button::new("Limpar pintura"))
                            .clicked()
                        {
                            cfg.paint.clear();
                        }
                    });
                    ui.add_space(6.0);
                    let n = cfg.paint.len();
                    let msg = match n {
                        0 => "Nada pintado: tudo segue o efeito.".to_string(),
                        1 => "1 LED pintado. Os outros seguem o efeito.".to_string(),
                        _ => format!("{n} LEDs pintados. Os outros seguem o efeito."),
                    };
                    ui.label(RichText::new(msg).color(DIM));
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(20)))
            .show(ui, |ui| {
                title(
                    ui,
                    "Pintar LEDs",
                    "Clique ou arraste sobre os LEDs. A cor pintada fica fixa por cima do efeito.",
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    for i in self.visible() {
                        if ui.selectable_label(i == d, &devices[i].name).clicked() {
                            self.paint_dev = i;
                        }
                    }
                });
                ui.add_space(16.0);
                if dev.leds.is_empty() {
                    let msg = "Este aparelho ainda está com zero LEDs. Em Aparelhos, \
                           aumente \"LEDs ligados\" e conecte às luzes.";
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
                        // Em pé ocuparia a tela toda; aqui a fileira fica deitada.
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
                ui.label(RichText::new("Contorno laranja: LED pintado à mão.").color(DIM));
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

    // ---------- cenas ----------

    fn scenes_view(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| {
            title(ui, "Cenas", "Guarde o visual atual (efeito, brilho de cada aparelho e pintura) e volte a ele com um clique.");
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.scene_name)
                        .hint_text("Nome da cena, por exemplo Filme")
                        .desired_width(280.0)
                        .margin(Margin::symmetric(10, 7)),
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let name = self.scene_name.trim().to_string();
                let exists = self.project.scenes.iter().any(|s| s.name == name);
                let label = if exists { "Atualizar cena" } else { "Salvar cena atual" };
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
                ui.label(RichText::new("Nenhuma cena salva. Monte um visual que você goste, dê um nome e salve aqui.").color(DIM));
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
                                let extra = if n > 0 { format!(", {n} LEDs pintados") } else { String::new() };
                                ui.label(RichText::new(format!("{}{extra}", info(&s.look.effect.id).name)).color(DIM));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Apagar").clicked() {
                                    remove = Some(i);
                                }
                                if primary(ui, "Usar").clicked() {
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
                // O nome e o visual voltam para a tela, então dá para salvar de novo.
                self.scene_name = self.project.scenes.remove(i).name;
            }
        });
    }

    // ---------- ajustes ----------

    fn settings_view(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| {
            title(ui, "Ajustes", "Tudo fica guardado neste computador.");
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(620.0);
            self.startup_settings(ui);
            self.background_settings(ui);
            section(ui, "Conexão com as luzes");
            ui.checkbox(&mut self.project.auto_connect, "Conectar sozinho ao abrir o programa");
            ui.checkbox(&mut self.project.restore_on_exit, "Ao desconectar, devolver as luzes ao modo em que estavam");
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "O programa conversa com as luzes pelo OpenRGB, um programa gratuito que ele abre sem janela e fecha ao sair. \
                     Não use dois programas de luzes ao mesmo tempo.",
                )
                .color(DIM),
            );
            section(ui, "Fluidez");
            row(ui, "Quadros por segundo", |ui| {
                ui.add(Slider::new(&mut self.project.fps, 10..=60));
            });
            ui.label(RichText::new("Se algum aparelho engasgar, abaixe. 30 costuma servir para todos.").color(DIM));
            section(ui, "Sensores");
            let cpu = format!("Uso do processador: {:.0}%.", self.readings.cpu * 100.0);
            let temp = if self.readings.has_temp {
                format!(" Temperatura do processador: {:.0} °C.", self.readings.temp)
            } else if cfg!(windows) {
                " O Windows não liberou a temperatura, então o efeito Temperatura segue o uso do processador. \
                  Em alguns PCs ela aparece ao abrir o NexRGB como administrador."
                    .into()
            } else {
                " Este computador não informa a temperatura, então o efeito Temperatura segue o uso do processador.".into()
            };
            ui.label(RichText::new(cpu + &temp).color(DIM));
            section(ui, "Privacidade");
            ui.label(
                RichText::new(
                    "Sem conta, sem internet e sem coleta de dados. O efeito de som escuta só o áudio que sai do PC, \
                     enquanto estiver em uso, e não grava nada.",
                )
                .color(DIM),
            );
            if let Some(e) = &self.save_error {
                ui.add_space(12.0);
                ui.label(RichText::new(format!("Não consegui salvar seus ajustes: {e}")).color(BAD));
            }
            });
        });
    }

    fn background_settings(&mut self, ui: &mut Ui) {
        section(ui, "Segundo plano");
        ui.checkbox(
            &mut self.project.close_to_tray,
            "Ao fechar a janela no X, continuar na bandeja do sistema",
        );
        let msg = if !self.project.close_to_tray {
            "Fechar a janela encerra o programa, e os efeitos param. Com ela só minimizada, eles continuam."
        } else if self.shot.is_some() || self.stays_in_tray() {
            "As luzes continuam com a janela fechada. Clique no ícone da bandeja para abrir de novo; \
             para encerrar, use Sair no menu dele."
        } else {
            "Este sistema não está mostrando uma bandeja, então por enquanto fechar a janela encerra o programa."
        };
        ui.label(RichText::new(msg).color(DIM));
    }

    fn startup_settings(&mut self, ui: &mut Ui) {
        // A pessoa pode ter mudado nas configurações do sistema com esta tela aberta.
        if self.startup.read_at.elapsed() > Duration::from_secs(2) {
            self.startup.read();
        }
        section(ui, "Iniciar com o computador");
        let mut on = self.startup.on;
        if ui
            .checkbox(&mut on, "Abrir o NexRGB quando o computador ligar")
            .changed()
        {
            self.startup.set(on);
            // Abrir sem conectar não acenderia nada.
            self.project.auto_connect |= self.startup.on;
        }
        ui.add_enabled_ui(self.startup.on, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.checkbox(
                    &mut self.project.start_minimized,
                    "Começar em segundo plano, sem abrir a janela na frente",
                );
            });
        });
        if let Some(e) = &self.startup.error {
            ui.label(
                RichText::new(format!("Não consegui mudar o início automático: {e}")).color(BAD),
            );
        }
        if !self.startup.on {
            return;
        }
        if !self.project.auto_connect {
            let msg = "As luzes só acendem sozinhas se \"Conectar sozinho\", logo abaixo, também estiver marcado.";
            ui.label(RichText::new(msg).color(ACCENT));
        }
        for r in &self.startup.rivals {
            let msg = format!(
                "O {r} também abre junto com o computador, e os dois disputam as luzes. Desligue a opção de início \
                 dentro dele e confira a lista de início automático nas configurações do sistema."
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
                        eprintln!("não consegui salvar a imagem: {e}");
                    }
                    state.store(if r.is_ok() { 1 } else { 2 }, Ordering::SeqCst);
                },
            )));
        }
    }
}

impl App {
    /// Tira a janela da tela, mas não a fecha. Não funciona no Wayland.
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
            // No Linux a janela fecha mesmo, e quem segue é `rest_in_tray`.
        }
        if let Some(s) = &self.shot {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
            let state = s.state.load(Ordering::SeqCst);
            if state == 1 {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else if state == 2 || s.began.elapsed() > Duration::from_secs(20) {
                eprintln!(
                    "a imagem não ficou pronta ({} quadros desenhados)",
                    s.frames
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

/// A janela. O programa vive fora dela, para continuar na bandeja depois que ela fecha.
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

// ---------- peças ----------

type KeyTest = fn(&str) -> bool;

const KEY_GROUPS: &[(&str, KeyTest)] = &[
    ("WASD", |k| matches!(k, "W" | "A" | "S" | "D")),
    ("Setas", |k| k.ends_with("Arrow")),
    ("Letras", |k| {
        k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic())
    }),
    ("Números", |k| {
        k.len() == 1 && k.chars().all(|c| c.is_ascii_digit())
    }),
    ("F1 a F12", |k| {
        k.len() > 1 && k.starts_with('F') && k[1..].chars().all(|c| c.is_ascii_digit())
    }),
    ("Teclado numérico", |k| {
        k.starts_with("Number Pad") || k == "Num Lock"
    }),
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

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let w = if label.len() > 14 { 160.0 } else { 88.0 };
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
    access(&resp, &format!("Cor {} {} {}", c[0], c[1], c[2]), on);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Nome do controle para leitores de tela.
fn access(r: &Response, name: &str, on: bool) {
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
}

fn effect_picker(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, e: &mut EffectCfg) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(e.info().name)
        .width(ui.available_width() - 8.0)
        .height(420.0)
        .show_ui(ui, |ui| {
            for (g, n) in Group::ALL {
                ui.label(RichText::new(n).size(12.0).color(DIM));
                for i in EFFECTS.iter().filter(|i| i.group == g) {
                    if ui.selectable_label(e.id == i.id, i.name).clicked() && e.id != i.id {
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
        row(ui, "Velocidade", |ui| {
            ui.add(
                Slider::new(&mut e.speed, 0.0..=4.0)
                    .fixed_decimals(1)
                    .suffix("×"),
            );
        });
    }
    if i.size {
        row(ui, "Tamanho", |ui| {
            ui.add(
                Slider::new(&mut e.size, 0.3..=3.0)
                    .fixed_decimals(1)
                    .suffix("×"),
            );
        });
    }
    if i.angle {
        row(ui, "Direção", |ui| {
            ui.add(
                Slider::new(&mut e.angle, 0.0..=360.0)
                    .step_by(5.0)
                    .suffix("°")
                    .fixed_decimals(0),
            );
        });
    }
    if !i.colors.is_empty() {
        section(ui, if i.colors.len() == 1 { "Cor" } else { "Cores" });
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
            section(ui, "Combinações prontas");
            for (name, pal) in PALETTES {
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
                    // Com duas cores, usa as pontas da combinação.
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
        if ui.button("Voltar ao padrão").clicked() {
            *e = EffectCfg::new(i.id);
        }
    }
    ui.add_space(12.0);
}

fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Um LED apagado continua visível na tela, como plástico escuro.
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

/// Minúsculas sem acento, para a busca.
fn fold(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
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

/// Etiqueta com o nome do aparelho, sempre dentro do mapa.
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
    }

    impl Hand {
        /// Abre as telas sem janela; no modo de foto nada é salvo nem conectado.
        fn new(view: View) -> Self {
            let ctx = egui::Context::default();
            let open = Opening {
                shot: Some("nunca.png".into()),
                view,
                port: 1,
                login: false,
                reconnect: false,
                only: None,
            };
            let mut app = App::new(open);
            app.attach(&ctx);
            app.startup = Startup::new(None);
            let key = |n: &str| format!("Key: {n}");
            let mut devs = sample_devices();
            devs.push(Device {
                key: "teclado".into(),
                name: "Teclado".into(),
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
            let mut h = Self { ctx, app, t: 0.0 };
            h.step(vec![]);
            h.step(vec![]);
            h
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
            self.ctx
                .run_ui(input, |ui| app.draw(ui))
                .textures_delta
                .clear();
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
        // Varre a área inteira das teclas, linha por linha.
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
        // O mapa começa em (216, 148) e mede 728 de largura nesta janela.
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
        // Desce pela coluna das caixinhas até acertar a primeira.
        let mut y = 100.0;
        while !h.app.startup.on {
            y += 8.0;
            assert!(y < 300.0, "não achei a opção");
            h.drag(&[pos2(228.0, y)]);
        }
        assert!(h.app.startup.error.is_none() && autostart::is_on(&root));
        assert!(
            h.app.project.auto_connect,
            "abrir sem conectar não acenderia nada"
        );
        h.drag(&[pos2(228.0, y)]);
        assert!(!h.app.startup.on && !autostart::is_on(&root));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn todas_as_telas_abrem() {
        for (v, _, _) in View::ALL {
            Hand::new(v);
        }
    }

    #[test]
    fn telas_aguentam_os_aparelhos_sumirem_e_voltarem() {
        for (v, _, _) in View::ALL {
            let mut h = Hand::new(v);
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
        for (v, _, _) in View::ALL {
            let mut h = Hand::new(v);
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
