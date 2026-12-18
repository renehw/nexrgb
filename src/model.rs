//! Aparelhos, zonas, posições dos LEDs e o projeto que fica salvo.

use crate::effects::EffectCfg;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Rgb = [u8; 3];

/// Tamanho do mapa de luz, em unidades próprias.
pub const MAP_W: f32 = 320.0;
pub const MAP_H: f32 = 180.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Board,
    Ram,
    Gpu,
    Cooler,
    Strip,
    Keyboard,
    Mouse,
    Other,
}

impl Kind {
    pub fn from_type(t: i64) -> Self {
        match t {
            0 => Kind::Board,
            1 => Kind::Ram,
            2 => Kind::Gpu,
            3 => Kind::Cooler,
            4 => Kind::Strip,
            5 => Kind::Keyboard,
            6 | 7 => Kind::Mouse,
            _ => Kind::Other,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Board => "Placa-mãe",
            Kind::Ram => "Memória",
            Kind::Gpu => "Placa de vídeo",
            Kind::Cooler => "Refrigeração",
            Kind::Strip => "Fita de LED",
            Kind::Keyboard => "Teclado",
            Kind::Mouse => "Mouse",
            Kind::Other => "Aparelho",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub name: String,
    pub start: usize,
    pub count: usize,
    pub min: usize,
    pub max: usize,
    /// (largura, altura, posições); u32::MAX marca um espaço vazio.
    pub matrix: Option<(usize, usize, Vec<u32>)>,
}

impl Zone {
    pub fn resizable(&self) -> bool {
        self.max > self.min
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// Identidade estável: nome + ordem entre aparelhos de mesmo nome.
    pub key: String,
    pub name: String,
    pub kind: Kind,
    pub location: String,
    pub zones: Vec<Zone>,
    pub leds: Vec<String>,
}

impl Device {
    /// Tem LEDs ou pode vir a ter: uma controladora nova começa com todos os conectores em zero.
    pub fn has_lights(&self) -> bool {
        !self.leds.is_empty() || self.zones.iter().any(Zone::resizable)
    }

    pub fn zone_title(&self, z: usize) -> String {
        let zone = &self.zones[z];
        let n = zone.name.to_lowercase();
        if zone.resizable() && n.contains("addressable") {
            let digits: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
            format!("Conector de fita/ventoinha {digits}")
                .trim()
                .to_string()
        } else if self.kind == Kind::Board && n.contains("mainboard") {
            "LEDs da placa".into()
        } else if self.kind == Kind::Keyboard {
            "Teclas".into()
        } else if self.kind == Kind::Ram {
            "Pente".into()
        } else {
            zone.name.clone()
        }
    }
}

/// Dá chaves e nomes amigáveis a uma lista recém-lida.
pub fn finish_devices(devs: &mut [Device]) {
    let names: Vec<String> = devs.iter().map(|d| d.name.clone()).collect();
    for i in 0..devs.len() {
        let nth = names[..i].iter().filter(|n| **n == names[i]).count();
        let total = names.iter().filter(|n| **n == names[i]).count();
        devs[i].key = format!("{}#{}", names[i], nth);
        let base = if names[i] == "ENE DRAM" {
            "Memória RAM".to_string()
        } else {
            names[i].clone()
        };
        devs[i].name = if total > 1 {
            format!("{base} {}", nth + 1)
        } else {
            base
        };
    }
}

/// Lê os aparelhos que o OpenRGB já reconheceu neste PC, sem tocar no hardware.
pub fn load_known_devices() -> Option<Vec<Device>> {
    // No macOS o OpenRGB também guarda em ~/.config.
    let home = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"));
    [config_dir(), home].into_iter().flatten().find_map(|base| {
        let text = std::fs::read_to_string(base.join("OpenRGB/Configuration.json")).ok()?;
        parse_known_devices(&text)
    })
}

pub fn parse_known_devices(text: &str) -> Option<Vec<Device>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let mut out: Vec<Device> = vec![];
    for c in v["controllers"].as_array()? {
        let name = c["name"].as_str().unwrap_or("Aparelho").to_string();
        let location = c["location"].as_str().unwrap_or("").to_string();
        // O arquivo pode guardar o mesmo aparelho duas vezes (versão antiga e nova).
        if out.iter().any(|d| d.name == name && d.location == location) {
            continue;
        }
        let leds: Vec<String> = c["leds"]
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|x| x["name"].as_str().unwrap_or("LED").to_string())
                    .collect()
            })
            .unwrap_or_default();
        let mut zones = vec![];
        let mut start = 0;
        for z in c["zones"].as_array().into_iter().flatten() {
            let num = |k: &str| z[k].as_u64().unwrap_or(0) as usize;
            let count = num("leds_count").min(leds.len().saturating_sub(start));
            let m = &z["matrix_map"];
            let (w, h) = (
                m["width"].as_u64().unwrap_or(0) as usize,
                m["height"].as_u64().unwrap_or(0) as usize,
            );
            let map: Vec<u32> = m["map"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| x.as_u64().unwrap_or(u32::MAX as u64) as u32)
                        .collect()
                })
                .unwrap_or_default();
            zones.push(Zone {
                name: z["name"].as_str().unwrap_or("Zona").to_string(),
                start,
                count,
                min: num("leds_min"),
                max: num("leds_max"),
                matrix: (w * h > 0 && map.len() == w * h).then_some((w, h, map)),
            });
            start += count;
        }
        let dev = Device {
            key: String::new(),
            name,
            kind: Kind::from_type(c["type"].as_i64().unwrap_or(-1)),
            location,
            zones,
            leds,
        };
        if dev.has_lights() {
            out.push(dev);
        }
    }
    finish_devices(&mut out);
    (!out.is_empty()).then_some(out)
}

/// Aparelhos de exemplo, para quando nada foi reconhecido ainda.
pub fn sample_devices() -> Vec<Device> {
    let line = |name: &str, kind, n: usize| Device {
        key: String::new(),
        name: name.into(),
        kind,
        location: "exemplo".into(),
        zones: vec![Zone {
            name: "LEDs".into(),
            start: 0,
            count: n,
            min: n,
            max: n,
            matrix: None,
        }],
        leds: (1..=n).map(|i| format!("LED {i}")).collect(),
    };
    let mut v = vec![
        line("Fita de exemplo", Kind::Strip, 20),
        line("Memória de exemplo", Kind::Ram, 8),
        line("Placa-mãe de exemplo", Kind::Board, 5),
    ];
    finish_devices(&mut v);
    v
}

// ---------- posições dos LEDs ----------

/// Retângulo de um LED dentro da zona, em "teclas" (1.0 = uma tecla).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Shape {
    #[default]
    Auto,
    Row,
    Column,
    Ring,
}

impl Shape {
    pub const ALL: [(Shape, &'static str); 4] = [
        (Shape::Auto, "Automático"),
        (Shape::Row, "Linha"),
        (Shape::Column, "Coluna"),
        (Shape::Ring, "Anel"),
    ];
}

/// Altura da fileira e suas teclas: nome, posição e largura.
type KeyRow = (f32, &'static [(&'static str, f32, f32)]);

/// Teclado físico: nome da tecla -> posição.
fn key_cell(name: &str) -> Option<Cell> {
    const ROWS: &[KeyRow] = &[
        (
            0.0,
            &[
                ("Escape", 0.0, 1.0),
                ("F1", 2.0, 1.0),
                ("F2", 3.0, 1.0),
                ("F3", 4.0, 1.0),
                ("F4", 5.0, 1.0),
                ("F5", 6.5, 1.0),
                ("F6", 7.5, 1.0),
                ("F7", 8.5, 1.0),
                ("F8", 9.5, 1.0),
                ("F9", 11.0, 1.0),
                ("F10", 12.0, 1.0),
                ("F11", 13.0, 1.0),
                ("F12", 14.0, 1.0),
                ("Print Screen", 15.25, 1.0),
                ("Scroll Lock", 16.25, 1.0),
                ("Pause/Break", 17.25, 1.0),
            ],
        ),
        (
            1.25,
            &[
                ("`", 0.0, 1.0),
                ("1", 1.0, 1.0),
                ("2", 2.0, 1.0),
                ("3", 3.0, 1.0),
                ("4", 4.0, 1.0),
                ("5", 5.0, 1.0),
                ("6", 6.0, 1.0),
                ("7", 7.0, 1.0),
                ("8", 8.0, 1.0),
                ("9", 9.0, 1.0),
                ("0", 10.0, 1.0),
                ("-", 11.0, 1.0),
                ("=", 12.0, 1.0),
                ("Backspace", 13.0, 2.0),
                ("Insert", 15.25, 1.0),
                ("Home", 16.25, 1.0),
                ("Page Up", 17.25, 1.0),
                ("Num Lock", 18.5, 1.0),
                ("Number Pad /", 19.5, 1.0),
                ("Number Pad *", 20.5, 1.0),
                ("Number Pad -", 21.5, 1.0),
            ],
        ),
        (
            2.25,
            &[
                ("Tab", 0.0, 1.5),
                ("Q", 1.5, 1.0),
                ("W", 2.5, 1.0),
                ("E", 3.5, 1.0),
                ("R", 4.5, 1.0),
                ("T", 5.5, 1.0),
                ("Y", 6.5, 1.0),
                ("U", 7.5, 1.0),
                ("I", 8.5, 1.0),
                ("O", 9.5, 1.0),
                ("P", 10.5, 1.0),
                ("[", 11.5, 1.0),
                ("]", 12.5, 1.0),
                ("\\ (ANSI)", 13.5, 1.5),
                ("Delete", 15.25, 1.0),
                ("End", 16.25, 1.0),
                ("Page Down", 17.25, 1.0),
                ("Number Pad 7", 18.5, 1.0),
                ("Number Pad 8", 19.5, 1.0),
                ("Number Pad 9", 20.5, 1.0),
                ("Number Pad +", 21.5, 1.0),
            ],
        ),
        (
            3.25,
            &[
                ("Caps Lock", 0.0, 1.75),
                ("A", 1.75, 1.0),
                ("S", 2.75, 1.0),
                ("D", 3.75, 1.0),
                ("F", 4.75, 1.0),
                ("G", 5.75, 1.0),
                ("H", 6.75, 1.0),
                ("J", 7.75, 1.0),
                ("K", 8.75, 1.0),
                ("L", 9.75, 1.0),
                (";", 10.75, 1.0),
                ("'", 11.75, 1.0),
                ("Enter (ISO)", 12.75, 1.0),
                ("Enter", 13.75, 1.25),
                ("Number Pad 4", 18.5, 1.0),
                ("Number Pad 5", 19.5, 1.0),
                ("Number Pad 6", 20.5, 1.0),
            ],
        ),
        (
            4.25,
            &[
                ("Left Shift", 0.0, 1.25),
                ("\\ (ISO)", 1.25, 1.0),
                ("Z", 2.25, 1.0),
                ("X", 3.25, 1.0),
                ("C", 4.25, 1.0),
                ("V", 5.25, 1.0),
                ("B", 6.25, 1.0),
                ("N", 7.25, 1.0),
                ("M", 8.25, 1.0),
                (",", 9.25, 1.0),
                (".", 10.25, 1.0),
                ("/", 11.25, 1.0),
                ("Right Shift", 12.25, 2.75),
                ("Up Arrow", 16.25, 1.0),
                ("Number Pad 1", 18.5, 1.0),
                ("Number Pad 2", 19.5, 1.0),
                ("Number Pad 3", 20.5, 1.0),
                ("Number Pad Enter", 21.5, 1.0),
            ],
        ),
        (
            5.25,
            &[
                ("Left Control", 0.0, 1.25),
                ("Left Windows", 1.25, 1.25),
                ("Left Alt", 2.5, 1.25),
                ("Space", 3.75, 6.25),
                ("Right Alt", 10.0, 1.25),
                ("Right Windows", 11.25, 1.25),
                ("Menu", 12.5, 1.25),
                ("Right Control", 13.75, 1.25),
                ("Left Arrow", 15.25, 1.0),
                ("Down Arrow", 16.25, 1.0),
                ("Right Arrow", 17.25, 1.0),
                ("Number Pad 0", 18.5, 2.0),
                ("Number Pad .", 20.5, 1.0),
            ],
        ),
    ];
    let n = name.strip_prefix("Key: ").unwrap_or(name);
    for (y, keys) in ROWS {
        if let Some(&(_, x, w)) = keys.iter().find(|k| k.0 == n) {
            let h = if n == "Number Pad +" || n == "Number Pad Enter" {
                2.0
            } else {
                1.0
            };
            return Some(Cell { x, y: *y, w, h });
        }
    }
    None
}

/// Texto curto mostrado em cima da tecla.
pub fn key_label(name: &str) -> String {
    let n = name.strip_prefix("Key: ").unwrap_or(name);
    let n = n.strip_prefix("Number Pad ").unwrap_or(n);
    match n {
        "Escape" => "Esc",
        "Left Control" | "Right Control" => "Ctrl",
        "Left Shift" | "Right Shift" => "Shift",
        "Left Alt" | "Right Alt" => "Alt",
        "Left Windows" | "Right Windows" => "Sup",
        "Caps Lock" => "Caps",
        "Backspace" => "Apagar",
        "Enter (ISO)" => "Ent",
        "\\ (ISO)" | "\\ (ANSI)" => "\\",
        "Print Screen" => "Prt",
        "Scroll Lock" => "Scr",
        "Pause/Break" => "Pau",
        "Num Lock" => "Num",
        "Page Up" => "PgUp",
        "Page Down" => "PgDn",
        "Insert" => "Ins",
        "Delete" => "Del",
        "Space" => "Espaço",
        "Left Arrow" => "←",
        "Right Arrow" => "→",
        "Up Arrow" => "↑",
        "Down Arrow" => "↓",
        o => o,
    }
    .to_string()
}

/// Posições de todos os LEDs da zona, e o tamanho total.
pub fn zone_cells(dev: &Device, z: usize, shape: Shape) -> (Vec<Cell>, f32, f32) {
    let zone = &dev.zones[z];
    let n = zone.count;
    let mut cells: Vec<Cell> = vec![];
    if shape == Shape::Auto {
        if dev.kind == Kind::Keyboard {
            let keys: Option<Vec<Cell>> = (zone.start..zone.start + n)
                .map(|i| dev.leds.get(i).and_then(|l| key_cell(l)))
                .collect();
            cells = keys.unwrap_or_default();
        }
        if cells.is_empty()
            && let Some((w, _, map)) = &zone.matrix
        {
            cells = vec![
                Cell {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0
                };
                n
            ];
            for (i, led) in map.iter().enumerate() {
                if let Some(c) = cells.get_mut(*led as usize) {
                    (c.x, c.y) = ((i % w) as f32, (i / w) as f32);
                }
            }
        }
    }
    if cells.len() != n {
        cells = (0..n)
            .map(|i| {
                let f = i as f32;
                let (x, y) = match shape {
                    Shape::Ring => {
                        let r = (n as f32 * 1.15 / std::f32::consts::TAU).max(0.9);
                        let a = f / n.max(1) as f32 * std::f32::consts::TAU
                            - std::f32::consts::FRAC_PI_2;
                        (r + r * a.cos(), r + r * a.sin())
                    }
                    Shape::Column => (0.0, f),
                    Shape::Row => (f, 0.0),
                    // Memórias ficam em pé; fitas longas quebram em várias linhas.
                    Shape::Auto if dev.kind == Kind::Ram => (0.0, f),
                    Shape::Auto => ((i % 24) as f32, (i / 24) as f32),
                };
                Cell {
                    x,
                    y,
                    w: 1.0,
                    h: 1.0,
                }
            })
            .collect();
    }
    let w = cells.iter().map(|c| c.x + c.w).fold(1.0, f32::max);
    let h = cells.iter().map(|c| c.y + c.h).fold(1.0, f32::max);
    (cells, w, h)
}

// ---------- configurações salvas ----------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoneCfg {
    /// Centro da zona no mapa.
    pub x: f32,
    pub y: f32,
    /// Tamanho de uma tecla/LED no mapa.
    pub scale: f32,
    /// Rotação em graus.
    pub rot: f32,
    pub shape: Shape,
    /// Quantos LEDs estão ligados no conector, quando isso é ajustável.
    pub leds: Option<usize>,
}

impl Default for ZoneCfg {
    fn default() -> Self {
        Self {
            x: MAP_W / 2.0,
            y: MAP_H / 2.0,
            scale: 8.0,
            rot: 0.0,
            shape: Shape::Auto,
            leds: None,
        }
    }
}

impl ZoneCfg {
    /// Ponto da zona (em teclas) -> ponto do mapa.
    pub fn to_map(&self, px: f32, py: f32, w: f32, h: f32) -> (f32, f32) {
        let (dx, dy) = ((px - w / 2.0) * self.scale, (py - h / 2.0) * self.scale);
        let (s, c) = self.rot.to_radians().sin_cos();
        (self.x + dx * c - dy * s, self.y + dx * s + dy * c)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceCfg {
    /// Falso: o programa nunca envia nada para este aparelho.
    pub enabled: bool,
    pub brightness: f32,
    /// Ajuste de branco: intensidade de vermelho, verde e azul.
    pub gain: [f32; 3],
    /// Efeito só deste aparelho. Vazio: segue o efeito geral.
    pub own_effect: Option<EffectCfg>,
    pub zones: Vec<ZoneCfg>,
    /// Cores fixas pintadas à mão, por LED.
    pub paint: BTreeMap<usize, Rgb>,
}

impl Default for DeviceCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness: 1.0,
            gain: [1.0; 3],
            own_effect: None,
            zones: vec![],
            paint: BTreeMap::new(),
        }
    }
}

/// O que uma cena guarda (tudo que muda as luzes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Look {
    pub effect: EffectCfg,
    pub devices: BTreeMap<String, DeviceCfg>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub look: Look,
    pub scenes: Vec<Scene>,
    pub favorites: Vec<String>,
    pub brightness: f32,
    pub lights_on: bool,
    pub fps: u32,
    pub auto_connect: bool,
    /// Ao abrir junto com o computador, não colocar a janela na frente.
    pub start_minimized: bool,
    pub restore_on_exit: bool,
    /// Fechar a janela deixa o programa na bandeja, com as luzes funcionando.
    pub close_to_tray: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            look: Look::default(),
            scenes: vec![],
            favorites: vec![],
            brightness: 1.0,
            lights_on: true,
            fps: 30,
            auto_connect: false,
            start_minimized: true,
            restore_on_exit: true,
            close_to_tray: true,
        }
    }
}

/// Pasta de configurações da pessoa, no lugar que cada sistema usa.
pub fn config_dir() -> Option<std::path::PathBuf> {
    let var = |n: &str| {
        std::env::var_os(n)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    }
}

impl Project {
    pub fn path() -> Option<std::path::PathBuf> {
        Some(config_dir()?.join("nexrgb/projeto.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str(&text) {
            Ok(p) => p,
            Err(_) => {
                // Arquivo estragado: guarda uma cópia em vez de perder as cenas.
                let _ = std::fs::copy(&path, path.with_extension("json.danificado"));
                Self::default()
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("pasta de configuração não encontrada")?;
        let dir = path.parent().ok_or("pasta inválida")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.novo");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }
}

impl Look {
    /// Troca efeitos, brilho e pintura pelos da cena, sem mexer no que descreve o PC
    /// (posições, quantidade de LEDs, ajuste de branco e quais aparelhos controlar).
    pub fn apply_scene(&mut self, scene: &Look) {
        self.effect = scene.effect.clone();
        for (key, cfg) in &mut self.devices {
            let s = scene.devices.get(key).cloned().unwrap_or_default();
            cfg.own_effect = s.own_effect;
            cfg.brightness = s.brightness;
            cfg.paint = s.paint;
        }
    }

    pub fn is_ready(&self, devs: &[Device]) -> bool {
        devs.iter().all(|d| {
            self.devices
                .get(&d.key)
                .is_some_and(|c| c.zones.len() >= d.zones.len())
        })
    }

    /// Garante uma configuração para cada aparelho e zona, com posição inicial sem sobreposição.
    pub fn ensure(&mut self, devs: &[Device]) {
        let (mut ram_x, mut strip_y, mut board_x) = (MAP_W - 54.0, 18.0, 70.0);
        for d in devs {
            let cfg = self.devices.entry(d.key.clone()).or_default();
            for z in 0..d.zones.len() {
                let (_, w, h) = zone_cells(d, z, Shape::Auto);
                let mut c = ZoneCfg::default();
                match d.kind {
                    Kind::Keyboard => {
                        c.scale = 9.5;
                        (c.x, c.y) = (w * c.scale / 2.0 + 14.0, MAP_H - h * c.scale / 2.0 - 12.0);
                    }
                    Kind::Ram => {
                        c.scale = 9.0;
                        (c.x, c.y) = (ram_x, 52.0);
                        ram_x += 24.0;
                    }
                    Kind::Board => {
                        c.scale = 11.0;
                        (c.x, c.y) = (board_x, 46.0);
                        board_x += 92.0;
                    }
                    _ => {
                        c.scale = (MAP_W * 0.7 / w).min(9.0);
                        (c.x, c.y) = (MAP_W * 0.42, strip_y);
                        strip_y += h * c.scale + 10.0;
                    }
                }
                if cfg.zones.len() <= z {
                    cfg.zones.push(c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconhece_controladora_ainda_sem_leds() {
        let zone = |max: u32| {
            format!(
                r#"[{{"name": "Addressable 1", "leds_count": 0, "leds_min": 0, "leds_max": {max}}}]"#
            )
        };
        let text = format!(
            r#"{{"controllers": [{{"name": "Fita", "zones": {}}}, {{"name": "Sem luz", "zones": {}}}]}}"#,
            zone(120),
            zone(0)
        );
        let names: Vec<String> = parse_known_devices(&text)
            .unwrap()
            .into_iter()
            .map(|d| d.name)
            .collect();
        assert_eq!(names, ["Fita"]);
    }
}
