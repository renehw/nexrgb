//! PC readings: processor use and temperature, and the sound that is playing.
//!
//! The reader (`sysinfo`) is built into the program and works on Linux, Windows and macOS.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use sysinfo::{Components, System};

#[cfg(target_os = "linux")]
use pulse::Audio;
#[cfg(not(target_os = "linux"))]
use system_audio::Audio;

pub const BANDS: usize = 10;

#[derive(Clone, Debug, Default)]
pub struct Readings {
    /// Processor use, from 0 to 1.
    pub cpu: f32,
    /// Degrees Celsius. With no sensor, it follows the processor use so the effect does not stop.
    pub temp: f32,
    /// Whether `temp` comes from a real sensor; when false it is estimated from the processor use.
    pub has_temp: bool,
    /// Average strength of all the sound bands, from 0 to 1.
    pub level: f32,
    /// Strength of each sound band, from bass to treble, from 0 to 1; it rises fast and falls
    /// slowly.
    pub bands: [f32; BANDS],
}

impl Readings {
    /// Returns made-up values that move with `t`, for the effect thumbnails.
    pub fn demo(t: f32) -> Self {
        let mut r = Self {
            cpu: 0.55 + 0.3 * (t * 0.7).sin(),
            temp: 58.0 + 22.0 * (t * 0.4).sin(),
            has_temp: true,
            level: 0.4,
            bands: [0.0; BANDS],
        };
        for (i, b) in r.bands.iter_mut().enumerate() {
            let f = i as f32;
            *b = (0.5 + 0.3 * (t * (2.0 + f * 0.37) + f).sin() + 0.15 * (t * 5.3 + f * 2.0).sin())
                .clamp(0.05, 1.0);
        }
        r
    }
}

pub struct Sensors {
    pub now: Readings,
    last: Option<Instant>,
    system: Option<System>,
    /// All the temperature sensors and the index of the processor's one.
    temp: Option<(Components, usize)>,
    audio: Option<Audio>,
    audio_retry: Option<Instant>,
}

impl Sensors {
    pub fn new() -> Self {
        Self {
            now: Readings {
                temp: 45.0,
                ..Default::default()
            },
            last: None,
            system: System::new().ok(),
            temp: find_temp(),
            audio: None,
            audio_retry: None,
        }
    }

    /// Refreshes the readings: processor use and temperature at most every 700 ms, and the sound
    /// only while `want_audio` is true.
    pub fn update(&mut self, want_audio: bool) {
        if self
            .last
            .is_none_or(|l| l.elapsed() > Duration::from_millis(700))
        {
            self.last = Some(Instant::now());
            if let Some(sys) = &mut self.system {
                sys.refresh_cpu_usage();
                let v = sys.global_cpu_usage() / 100.0;
                if v.is_finite() {
                    self.now.cpu += (v.clamp(0.0, 1.0) - self.now.cpu) * 0.6;
                }
            }
            let t = self.temp.as_mut().and_then(|(all, i)| {
                let c = all.get_mut(*i)?;
                c.refresh();
                plausible(c.temperature())
            });
            self.now.has_temp = t.is_some();
            self.now.temp = t.unwrap_or(35.0 + 50.0 * self.now.cpu);
        }
        if !want_audio {
            self.audio = None;
            self.now.level = 0.0;
            self.now.bands = [0.0; BANDS];
            return;
        }
        // If the sound capturer dies, try again after a pause.
        if self.audio.as_mut().is_some_and(|a| !a.alive()) {
            self.audio = None;
        }
        if self.audio.is_none()
            && self
                .audio_retry
                .is_none_or(|r| r.elapsed() > Duration::from_secs(5))
        {
            self.audio_retry = Some(Instant::now());
            self.audio = Audio::start();
        }
        if let Some(a) = &self.audio {
            let v = a.bands();
            for i in 0..BANDS {
                let (old, new) = (self.now.bands[i], v[i]);
                self.now.bands[i] = if new > old {
                    old + (new - old) * 0.7
                } else {
                    old + (new - old) * 0.18
                };
            }
            self.now.level = self.now.bands.iter().sum::<f32>() / BANDS as f32;
        }
    }
}

fn plausible(t: Option<f32>) -> Option<f32> {
    t.filter(|t| (1.0..130.0).contains(t))
}

/// Finds the sensor that best represents the processor. Graphics cards and disks do not qualify.
fn find_temp() -> Option<(Components, usize)> {
    let all = Components::new_with_refreshed_list().ok()?;
    // A sensor without a plausible reading gets no name, so it is never chosen.
    let label = |c: &sysinfo::Component| {
        plausible(c.temperature()).map_or(String::new(), |_| c.label().to_lowercase())
    };
    let i = best_label(&all.iter().map(label).collect::<Vec<_>>())?;
    Some((all, i))
}

fn best_label(labels: &[String]) -> Option<usize> {
    // AMD, Intel, Macs with an Apple chip, Macs with an Intel chip and, on Windows, the overall
    // sensor.
    const WANTED: &[&str] = &[
        "tctl",
        "tdie",
        "k10temp",
        "zenpower",
        "package id",
        "coretemp",
        "pacc",
        "cpu",
        "soc mtr",
        "computer",
    ];
    WANTED
        .iter()
        .find_map(|w| labels.iter().position(|l| l.contains(w)))
}

const RATE: f32 = 22050.0;
const WINDOW: usize = 1024;

/// Listens to the sound output through PulseAudio/PipeWire (never the microphone); nothing is
/// recorded.
#[cfg(target_os = "linux")]
mod pulse {
    use super::{BANDS, WINDOW, bands};
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    pub struct Audio {
        child: Child,
        shared: Arc<Mutex<[f32; BANDS]>>,
    }

    impl Audio {
        pub fn start() -> Option<Self> {
            let mut child = Command::new("parec")
                .args([
                    "--device=@DEFAULT_MONITOR@",
                    "--format=s16le",
                    "--rate=22050",
                    "--channels=1",
                    "--latency-msec=25",
                    "--client-name=NexRGB",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut out = child.stdout.take()?;
            let shared = Arc::new(Mutex::new([0.0; BANDS]));
            let target = shared.clone();
            std::thread::spawn(move || {
                let mut window = vec![0f32; WINDOW];
                let mut buf = [0u8; 1024];
                while out.read_exact(&mut buf).is_ok() {
                    window.drain(..buf.len() / 2);
                    window.extend(
                        buf.as_chunks()
                            .0
                            .iter()
                            .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0),
                    );
                    if let Ok(mut t) = target.lock() {
                        *t = bands(&window);
                    }
                }
            });
            Some(Self { child, shared })
        }

        pub fn alive(&mut self) -> bool {
            matches!(self.child.try_wait(), Ok(None))
        }

        pub fn bands(&self) -> [f32; BANDS] {
            self.shared.lock().map_or([0.0; BANDS], |b| *b)
        }
    }

    impl Drop for Audio {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Listens to the sound output on Windows and macOS: opening the sound output as an input returns
/// what is playing.
#[cfg(not(target_os = "linux"))]
mod system_audio {
    use super::{BANDS, Mono, WINDOW, bands};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample};
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    type Window = Arc<Mutex<(VecDeque<f32>, Instant)>>;

    pub struct Audio {
        _stream: cpal::Stream,
        window: Window,
        broken: Arc<AtomicBool>,
    }

    impl Audio {
        pub fn start() -> Option<Self> {
            let device = cpal::default_host().default_output_device()?;
            let config = device.default_output_config().ok()?;
            let window: Window = Arc::new(Mutex::new((
                VecDeque::from(vec![0.0; WINDOW]),
                Instant::now(),
            )));
            let broken = Arc::new(AtomicBool::new(false));
            let stream = match config.sample_format() {
                SampleFormat::F32 => open::<f32>(&device, config.into(), &window, &broken),
                SampleFormat::I16 => open::<i16>(&device, config.into(), &window, &broken),
                SampleFormat::I32 => open::<i32>(&device, config.into(), &window, &broken),
                _ => None,
            }?;
            stream.play().ok()?;
            Some(Self {
                _stream: stream,
                window,
                broken,
            })
        }

        pub fn alive(&mut self) -> bool {
            !self.broken.load(Ordering::SeqCst)
        }

        pub fn bands(&self) -> [f32; BANDS] {
            let Ok(w) = self.window.lock() else {
                return [0.0; BANDS];
            };
            // With the PC silent, Windows stops sending sound instead of sending zeros.
            if w.1.elapsed() > Duration::from_millis(200) {
                return [0.0; BANDS];
            }
            let samples: Vec<f32> = w.0.iter().copied().collect();
            drop(w);
            bands(&samples)
        }
    }

    fn open<T: SizedSample>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        window: &Window,
        broken: &Arc<AtomicBool>,
    ) -> Option<cpal::Stream>
    where
        f32: FromSample<T>,
    {
        let (window, broken) = (window.clone(), broken.clone());
        let mut mono = Mono::new(config.sample_rate as f32, config.channels as usize);
        device
            .build_input_stream::<T, _, _>(
                config,
                move |data, _| {
                    let Ok(mut w) = window.lock() else { return };
                    mono.feed(data.iter().map(|s| f32::from_sample(*s)), |v| {
                        w.0.pop_front();
                        w.0.push_back(v);
                    });
                    w.1 = Instant::now();
                },
                move |e| {
                    if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                        broken.store(true, Ordering::SeqCst);
                    }
                },
                None,
            )
            .ok()
    }
}

/// Mixes the channels together and reduces them to 22050 samples per second, averaging each
/// stretch.
#[cfg(any(test, not(target_os = "linux")))]
struct Mono {
    /// How many input values (all channels) make up one output sample.
    step: f32,
    filled: f32,
    sum: f32,
    count: u32,
}

#[cfg(any(test, not(target_os = "linux")))]
impl Mono {
    fn new(rate: f32, channels: usize) -> Self {
        Self {
            step: (rate * channels as f32 / RATE).max(1.0),
            filled: 0.0,
            sum: 0.0,
            count: 0,
        }
    }

    fn feed(&mut self, input: impl Iterator<Item = f32>, mut out: impl FnMut(f32)) {
        for v in input {
            self.sum += v;
            self.count += 1;
            self.filled += 1.0;
            if self.filled >= self.step {
                self.filled -= self.step;
                out(self.sum / self.count as f32);
                (self.sum, self.count) = (0.0, 0);
            }
        }
    }
}

/// Returns the strength of each band, from bass to treble (Goertzel filter).
fn bands(w: &[f32]) -> [f32; BANDS] {
    let mut out = [0.0; BANDS];
    for (i, o) in out.iter_mut().enumerate() {
        let mut best: f32 = 0.0;
        for sub in 0..3 {
            let freq = 55.0 * (8000.0f32 / 55.0).powf((i as f32 + sub as f32 / 3.0) / BANDS as f32);
            let k = 2.0 * (TAU * freq / RATE).cos();
            let (mut a, mut b) = (0.0f32, 0.0f32);
            for (n, x) in w.iter().enumerate() {
                let hann = 0.5 - 0.5 * (TAU * n as f32 / w.len() as f32).cos();
                let c = x * hann + k * a - b;
                b = a;
                a = c;
            }
            let mag = (a * a + b * b - k * a * b).max(0.0).sqrt() * 4.0 / w.len() as f32;
            best = best.max(mag);
        }
        // From -55 dB (silence) to -10 dB (loud); treble has less energy.
        let db = 20.0 * (best + 1e-6).log10() + i as f32 * 1.6;
        *o = ((db + 55.0) / 45.0).clamp(0.0, 1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_o_sensor_do_processador() {
        let pick = |l: &[&str]| best_label(&l.iter().map(|s| s.to_lowercase()).collect::<Vec<_>>());
        assert_eq!(
            pick(&[
                "amdgpu edge",
                "nvme Composite",
                "k10temp Tccd1",
                "k10temp Tctl"
            ]),
            Some(3)
        );
        assert_eq!(
            pick(&["acpitz temp1", "coretemp Core 0", "coretemp Package id 0"]),
            Some(2)
        );
        assert_eq!(pick(&["gas gauge battery", "PMU tdie1"]), Some(1));
        assert_eq!(pick(&["Computer"]), Some(0));
        assert_eq!(pick(&["amdgpu edge"]), None);
    }

    #[test]
    fn leituras_de_verdade() {
        let mut s = Sensors::new();
        s.update(false);
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(750));
            s.update(false);
        }
        println!(
            "processador {:.0}%, temperatura {:.1} (sensor: {})",
            s.now.cpu * 100.0,
            s.now.temp,
            s.now.has_temp
        );
        assert!((0.0..=1.0).contains(&s.now.cpu) && s.now.temp.is_finite());
    }

    #[test]
    fn som_estereo_vira_mono() {
        for (rate, ch) in [(48000.0, 2usize), (44100.0, 2), (44100.0, 1), (96000.0, 6)] {
            let tone = (0..rate as usize)
                .flat_map(|n| std::iter::repeat_n((TAU * 90.0 * n as f32 / rate).sin() * 0.5, ch));
            let mut out = vec![];
            Mono::new(rate, ch).feed(tone, |v| out.push(v));
            assert!(
                (out.len() as f32 - RATE).abs() < 60.0,
                "{rate} {ch}: {}",
                out.len()
            );
            let b = bands(&out[out.len() - WINDOW..]);
            let peak = (0..BANDS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
            assert!(peak <= 2 && b[peak] > 0.5, "{b:?}");
        }
    }

    #[test]
    fn grave_e_agudo_em_lados_opostos() {
        let tone = |f: f32| -> Vec<f32> {
            (0..WINDOW)
                .map(|n| 0.5 * (TAU * f * n as f32 / RATE).sin())
                .collect()
        };
        let peak = |b: [f32; BANDS]| (0..BANDS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
        assert!(peak(bands(&tone(90.0))) <= 2);
        assert!(peak(bands(&tone(5500.0))) >= 8);
        assert!(bands(&vec![0.0; WINDOW]).iter().all(|v| *v == 0.0));
    }
}
