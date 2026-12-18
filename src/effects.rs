//! Light effects: each one computes the color of a point of the map at a given instant.

use crate::i18n::Text;
use crate::model::{MAP_H, MAP_W, Rgb};
use crate::sensors::Readings;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Calm,
    Lively,
    Nature,
    Reactive,
}

impl Group {
    pub const ALL: [(Group, Text); 4] = [
        (Group::Calm, Text::new("Calm", "Suaves", "Suaves")),
        (Group::Lively, Text::new("Lively", "Animados", "Animados")),
        (Group::Nature, Text::new("Nature", "Natureza", "Naturaleza")),
        (
            Group::Reactive,
            Text::new("Reactive", "Reagem ao PC", "Reaccionan al PC"),
        ),
    ];
}

/// Static description of an effect.
///
/// `speed`, `size` and `angle` tell whether the effect has that control; `colors` is its default
/// palette.
pub struct Info {
    pub id: &'static str,
    pub name: Text,
    pub about: Text,
    pub group: Group,
    pub colors: &'static [Rgb],
    pub speed: bool,
    pub size: bool,
    pub angle: bool,
}

const fn fx(
    id: &'static str,
    name: Text,
    about: Text,
    group: Group,
    colors: &'static [Rgb],
    opts: (bool, bool, bool),
) -> Info {
    Info {
        id,
        name,
        about,
        group,
        colors,
        speed: opts.0,
        size: opts.1,
        angle: opts.2,
    }
}

pub const EFFECTS: &[Info] = &[
    fx(
        "onda",
        Text::new("Rainbow wave", "Onda arco-íris", "Onda arcoíris"),
        Text::new(
            "Every color sweeps across your PC",
            "Todas as cores atravessam o PC",
            "Todos los colores recorren tu PC",
        ),
        Group::Lively,
        &[],
        (true, true, true),
    ),
    fx(
        "solida",
        Text::new("Solid color", "Cor única", "Color único"),
        Text::new(
            "One steady color everywhere",
            "Uma cor parada em tudo",
            "Un color fijo en todo",
        ),
        Group::Calm,
        &[[255, 120, 40]],
        (false, false, false),
    ),
    fx(
        "respirar",
        Text::new("Breathing", "Respiração", "Respiración"),
        Text::new(
            "The light slowly rises and falls",
            "A luz sobe e desce devagar",
            "La luz sube y baja despacio",
        ),
        Group::Calm,
        &[[60, 160, 255], [150, 70, 255]],
        (true, false, false),
    ),
    fx(
        "ciclo",
        Text::new("Color cycle", "Ciclo de cores", "Ciclo de colores"),
        Text::new(
            "Everything changes color together",
            "Tudo muda de cor junto",
            "Todo cambia de color a la vez",
        ),
        Group::Calm,
        &[],
        (true, false, false),
    ),
    fx(
        "degrade",
        Text::new("Gradient", "Degradê", "Degradado"),
        Text::new(
            "Colors that slide into each other",
            "Cores que deslizam uma na outra",
            "Colores que se funden entre sí",
        ),
        Group::Calm,
        &[[255, 60, 120], [255, 170, 50], [90, 60, 255]],
        (true, true, true),
    ),
    fx(
        "espiral",
        Text::new("Spiral", "Espiral", "Espiral"),
        Text::new(
            "A colorful whirlpool",
            "Um redemoinho colorido",
            "Un remolino de colores",
        ),
        Group::Lively,
        &[],
        (true, true, false),
    ),
    fx(
        "cometa",
        Text::new("Comets", "Cometas", "Cometas"),
        Text::new(
            "Streaks of light with tails",
            "Riscos de luz com cauda",
            "Destellos de luz con estela",
        ),
        Group::Lively,
        &[[60, 220, 255], [255, 70, 180]],
        (true, true, true),
    ),
    fx(
        "ondas",
        Text::new("Ripples", "Ondulação", "Ondulación"),
        Text::new(
            "Rings spreading from the center",
            "Anéis que saem do centro",
            "Anillos que salen del centro",
        ),
        Group::Lively,
        &[[20, 40, 140], [60, 240, 220]],
        (true, true, false),
    ),
    fx(
        "plasma",
        Text::new("Plasma", "Plasma", "Plasma"),
        Text::new(
            "Blobs of color that blend",
            "Manchas que se misturam",
            "Manchas que se mezclan",
        ),
        Group::Lively,
        &[[255, 40, 100], [80, 40, 255], [30, 220, 220]],
        (true, true, false),
    ),
    fx(
        "fogo",
        Text::new("Fire", "Fogo", "Fuego"),
        Text::new("Flames rising up", "Chamas que sobem", "Llamas que suben"),
        Group::Nature,
        &[[120, 10, 0], [255, 80, 0], [255, 220, 90]],
        (true, true, false),
    ),
    fx(
        "aurora",
        Text::new("Aurora", "Aurora", "Aurora"),
        Text::new(
            "Curtains of northern light",
            "Cortinas de luz do norte",
            "Cortinas de luz del norte",
        ),
        Group::Nature,
        &[[10, 30, 70], [30, 230, 140], [130, 70, 230]],
        (true, true, false),
    ),
    fx(
        "chuva",
        Text::new("Rain", "Chuva", "Lluvia"),
        Text::new(
            "Drops falling in the dark",
            "Gotas caindo no escuro",
            "Gotas cayendo en la oscuridad",
        ),
        Group::Nature,
        &[[5, 12, 40], [110, 200, 255]],
        (true, true, false),
    ),
    fx(
        "estrelas",
        Text::new("Stars", "Estrelas", "Estrellas"),
        Text::new(
            "Dots twinkling in the sky",
            "Pontos que piscam no céu",
            "Puntos que parpadean en el cielo",
        ),
        Group::Nature,
        &[[8, 8, 35], [255, 240, 200]],
        (true, true, false),
    ),
    fx(
        "oceano",
        Text::new("Ocean", "Oceano", "Océano"),
        Text::new(
            "Sea waves on the move",
            "Ondas do mar em movimento",
            "Olas del mar en movimiento",
        ),
        Group::Nature,
        &[[0, 20, 80], [0, 120, 200], [130, 240, 240]],
        (true, true, false),
    ),
    fx(
        "som",
        Text::new("Sound beat", "Batida do som", "Ritmo del sonido"),
        Text::new(
            "Follows the music that's playing",
            "Segue a música que está tocando",
            "Sigue la música que suena",
        ),
        Group::Reactive,
        &[[30, 220, 120], [255, 220, 40], [255, 50, 70]],
        (false, false, false),
    ),
    fx(
        "temperatura",
        Text::new("Temperature", "Temperatura", "Temperatura"),
        Text::new(
            "Cool is blue, hot is red",
            "Fria é azul, quente é vermelha",
            "Fría es azul, caliente es roja",
        ),
        Group::Reactive,
        &[[30, 120, 255], [60, 230, 120], [255, 50, 30]],
        (false, false, false),
    ),
    fx(
        "uso",
        Text::new("CPU usage", "Uso do processador", "Uso del procesador"),
        Text::new(
            "A bar that fills with the load",
            "Uma barra que enche com o esforço",
            "Una barra que crece con el uso",
        ),
        Group::Reactive,
        &[[25, 25, 60], [60, 220, 160], [255, 90, 60]],
        (false, false, true),
    ),
];

/// Returns the description of the effect `id`, or of the first effect when the id is unknown.
pub fn info(id: &str) -> &'static Info {
    EFFECTS.iter().find(|e| e.id == id).unwrap_or(&EFFECTS[0])
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectCfg {
    pub id: String,
    pub colors: Vec<Rgb>,
    pub speed: f32,
    pub size: f32,
    pub angle: f32,
    /// Progress of the animation; it advances in the engine and is not saved.
    #[serde(skip)]
    pub phase: f32,
}

impl Default for EffectCfg {
    fn default() -> Self {
        Self::new("onda")
    }
}

impl EffectCfg {
    pub fn new(id: &str) -> Self {
        let i = info(id);
        Self {
            id: i.id.into(),
            colors: i.colors.to_vec(),
            speed: 1.0,
            size: 1.0,
            angle: 0.0,
            phase: 0.0,
        }
    }

    pub fn info(&self) -> &'static Info {
        info(&self.id)
    }

    #[cfg(test)]
    pub fn advance(&mut self, dt: f32) {
        self.phase = (self.phase + dt * self.speed) % 36000.0;
    }

    fn color(&self, i: usize) -> [f32; 3] {
        let d = self.info().colors;
        let c = self
            .colors
            .get(i)
            .or_else(|| d.get(i))
            .or_else(|| self.colors.last())
            .copied()
            .unwrap_or([255; 3]);
        c.map(|v| v as f32)
    }

    /// Returns the color along the palette, with `t` from 0 to 1.
    fn ramp(&self, t: f32) -> [f32; 3] {
        let n = self.colors.len().max(self.info().colors.len()).max(1);
        let p = t.clamp(0.0, 1.0) * (n - 1) as f32;
        let i = (p as usize).min(n - 1);
        mix(self.color(i), self.color((i + 1).min(n - 1)), p - i as f32)
    }

    /// Returns the color along a circular palette: the last color goes back to the first.
    fn ramp_loop(&self, t: f32) -> [f32; 3] {
        let n = self.colors.len().max(1);
        let p = t.rem_euclid(1.0) * n as f32;
        let i = (p as usize) % n;
        mix(self.color(i), self.color((i + 1) % n), smooth(p.fract()))
    }

    /// Returns the color of the map point (`x`, `y`) at the current `phase`.
    ///
    /// `s` supplies the PC readings that the reactive effects follow.
    pub fn sample(&self, x: f32, y: f32, s: &Readings) -> Rgb {
        let t = self.phase;
        let size = self.size.clamp(0.2, 4.0);
        let (dx, dy) = (x - MAP_W / 2.0, y - MAP_H / 2.0);
        let (sn, cs) = self.angle.to_radians().sin_cos();
        // Distance traveled in the chosen direction, about 0..1 across the map.
        let along = (dx * cs + dy * sn) / MAP_W + 0.5;
        let dist = dx.hypot(dy) / MAP_W;
        let c = match self.id.as_str() {
            "solida" => self.color(0),
            "respirar" => {
                let w = t * 0.25;
                let k = 0.5 - 0.5 * (w * TAU).cos();
                let base = if (w as i64) % 2 == 0 {
                    self.color(0)
                } else {
                    self.color(1)
                };
                base.map(|v| v * (0.04 + 0.96 * k * k))
            }
            "ciclo" => hsv(t * 0.08, 1.0, 1.0),
            "degrade" => self.ramp_loop(along / size - t * 0.08),
            "espiral" => hsv(dy.atan2(dx) / TAU + dist * 1.6 / size - t * 0.18, 1.0, 1.0),
            "cometa" => {
                let across = (-dx * sn + dy * cs) / 18.0;
                let lane = across.floor();
                let head = t * (0.28 + 0.22 * hash(lane, 3.0)) + hash(lane, 7.0);
                let d = (head - along).rem_euclid(1.0);
                let tail = (1.0 - d / (0.45 * size)).max(0.0);
                let col = if hash(lane, 11.0) < 0.5 {
                    self.color(0)
                } else {
                    self.color(1)
                };
                col.map(|v| v * tail * tail)
            }
            "ondas" => {
                let w = 0.5 + 0.5 * ((dist * 5.0 / size - t * 0.5) * TAU).cos();
                mix(self.color(0), self.color(1), w * w)
            }
            "plasma" => {
                let (u, v) = (dx / 60.0 / size, dy / 60.0 / size);
                let f = (u + t * 0.7).sin()
                    + (v * 1.3 - t * 0.5).sin()
                    + ((u + v) * 0.8 + t * 0.4).sin()
                    + ((u * u + v * v).sqrt() * 1.5 - t * 0.6).sin();
                self.ramp_loop(f / 8.0 + 0.5)
            }
            "fogo" => {
                let h = 1.0 - y / MAP_H;
                let n = noise(x / 22.0 / size, y / 26.0 / size + t * 1.6, 1.0) * 0.65
                    + noise(x / 9.0 / size, y / 12.0 / size + t * 2.6, 2.0) * 0.35;
                let heat = (n * 1.55 + 0.35 - h * 0.85).clamp(0.0, 1.0);
                self.ramp(heat).map(|v| v * (heat * 1.5).min(1.0))
            }
            "aurora" => {
                let w = noise(x / 45.0 / size + t * 0.12, y / 110.0 + t * 0.05, 5.0);
                let n = noise(x / 28.0 / size - t * 0.18, y / 90.0 + w * 2.0, 6.0);
                mix(
                    self.color(0),
                    self.ramp(0.45 + 0.55 * w),
                    smooth(((n - 0.25) * 1.8).clamp(0.0, 1.0)),
                )
            }
            "chuva" => {
                let col = (x / (7.0 * size)).floor();
                let fall = t * (0.45 + 0.5 * hash(col, 1.0)) + hash(col, 2.0) * 5.0;
                let d = (fall - y / MAP_H).rem_euclid(1.6);
                let k = (1.0 - d / 0.35).max(0.0);
                mix(self.color(0), self.color(1), k * k)
            }
            "estrelas" => {
                let g = 8.0 * size;
                let (cx, cy) = ((x / g).floor(), (y / g).floor());
                let r = hash(cx * 1.7 + cy * 31.3, 4.0);
                let tw = (t * (0.25 + r * 0.5) + r * 17.0).fract();
                let k = if r > 0.45 {
                    (1.0 - (tw * 2.0 - 1.0).abs()).powi(3)
                } else {
                    0.0
                };
                mix(self.color(0), self.color(1), k)
            }
            "oceano" => {
                let w = (x / 38.0 / size + t * 0.8 + (y / 30.0).sin()).sin() * 0.5
                    + (x / 17.0 / size - t * 1.1 + y / 24.0).sin() * 0.3
                    + (noise(x / 20.0, y / 14.0 + t * 0.5, 9.0) - 0.5) * 0.6;
                self.ramp((w * 0.5 + 0.5).clamp(0.0, 1.0))
            }
            "som" => {
                let p = (x / MAP_W).clamp(0.0, 0.999) * s.bands.len() as f32;
                let i = p as usize;
                let next = s.bands[(i + 1).min(s.bands.len() - 1)];
                let level = s.bands[i] + (next - s.bands[i]) * p.fract();
                let h = 1.0 - y / MAP_H;
                let k = ((level * 1.15 - h) * 5.0).clamp(0.0, 1.0);
                self.ramp(h)
                    .map(|v| v * (0.05 + 0.2 * s.level + 0.75 * k).min(1.0))
            }
            "temperatura" => self.ramp((s.temp - 35.0) / 50.0),
            "uso" => {
                let k = ((s.cpu - along) * 12.0 + 0.5).clamp(0.0, 1.0);
                let on = mix(self.color(1), self.color(2), along);
                mix(self.color(0), on, k)
            }
            // "onda" and any unknown identifier
            _ => hsv(along * 1.2 / size - t * 0.15, 1.0, 1.0),
        };
        c.map(|v| v.clamp(0.0, 255.0) as u8)
    }

    pub fn needs_audio(&self) -> bool {
        self.id == "som"
    }
}

fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Converts an HSV color to RGB components from 0 to 255.
///
/// `h` is a fraction of a full turn and wraps around; `s` and `v` go from 0 to 1.
pub fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let f = |n: f32| {
        let k = (n + h).rem_euclid(6.0);
        255.0 * v * (1.0 - s * k.min(4.0 - k).clamp(0.0, 1.0))
    };
    [f(5.0), f(3.0), f(1.0)]
}

fn hash(a: f32, b: f32) -> f32 {
    let mut n = (a as i32).wrapping_mul(374_761_393)
        ^ ((a.fract() * 4096.0) as i32).wrapping_mul(97_531)
        ^ (b as i32).wrapping_mul(668_265_263);
    n = (n ^ ((n as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    ((n ^ ((n as u32) >> 16) as i32) as u32 & 0xFFFF) as f32 / 65535.0
}

fn noise(x: f32, y: f32, seed: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (u, v) = (smooth(x - xi), smooth(y - yi));
    let h = |a: f32, b: f32| hash(a, b * 57.0 + seed * 1013.0);
    let top = h(xi, yi) + (h(xi + 1.0, yi) - h(xi, yi)) * u;
    let bot = h(xi, yi + 1.0) + (h(xi + 1.0, yi + 1.0) - h(xi, yi + 1.0)) * u;
    top + (bot - top) * v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_primarias() {
        assert_eq!(hsv(0.0, 1.0, 1.0), [255.0, 0.0, 0.0]);
        assert_eq!(
            hsv(1.0 / 3.0, 1.0, 1.0).map(|v| v.round()),
            [0.0, 255.0, 0.0]
        );
        assert_eq!(
            hsv(2.0 / 3.0, 1.0, 1.0).map(|v| v.round()),
            [0.0, 0.0, 255.0]
        );
    }

    /// Every effect lights something up, and the animated ones change over time.
    #[test]
    fn efeitos_vivos() {
        let s = Readings::demo(1.0);
        for e in EFFECTS {
            let mut c = EffectCfg::new(e.id);
            let frame = |c: &EffectCfg| -> Vec<Rgb> {
                (0..32 * 18)
                    .map(|i| c.sample((i % 32) as f32 * 10.0, (i / 32) as f32 * 10.0, &s))
                    .collect()
            };
            let mut lit = false;
            let first = frame(&c);
            let mut moved = false;
            for _ in 0..20 {
                c.advance(0.3);
                let f = frame(&c);
                lit |= f.iter().any(|p| p.iter().any(|v| *v > 100));
                moved |= f != first;
            }
            assert!(lit, "{} ficou apagado", e.id);
            assert_eq!(moved, e.speed, "{} animação", e.id);
        }
    }

    #[test]
    fn paleta_vazia_nao_quebra() {
        for e in EFFECTS {
            let mut c = EffectCfg::new(e.id);
            c.colors.clear();
            c.sample(10.0, 10.0, &Readings::demo(0.0));
        }
    }
}
