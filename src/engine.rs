//! Lights engine: computes the colors and sends them to the devices in the background, even
//! while the window is minimized.

use crate::i18n::{Message, tr, trf};
use crate::model::{Device, Look, Project, Rgb, zone_cells};
use crate::openrgb::{Client, SavedMode};
use crate::sensors::{Readings, Sensors};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Port the OpenRGB server listens on by default.
///
/// NexRGB only starts OpenRGB itself on this port; on any other port it just tries to connect.
pub const DEFAULT_PORT: u16 = 6742;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Starting,
    On,
    Failed(Failure),
}

/// Why connecting to the lights failed. It carries data, not text: the engine thread builds
/// it and the screen turns it into words in the current language every time it draws.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The connection was working and dropped; carries the low-level detail.
    Dropped(Message),
    /// OpenRGB exited right after we started it.
    Closed,
    /// A custom port was given and nothing answered there.
    NoAnswer { port: u16, detail: Message },
    /// OpenRGB did not open in time.
    TooSlow,
    /// OpenRGB opened but found no device with lights.
    NoDevices,
    /// An OpenRGB we did not start is running without accepting connections.
    AlreadyOpen,
    /// Another lights program is running.
    OtherProgram,
    /// The OpenRGB program could not be started; carries the detail.
    CannotOpen(Message),
    /// There is no OpenRGB to start.
    NotInstalled,
    /// A low-level error that has no message of its own; carries the detail.
    Detail(Message),
}

impl From<Message> for Failure {
    fn from(detail: Message) -> Self {
        Failure::Detail(detail)
    }
}

impl Failure {
    /// Returns the failure as a sentence in the current language.
    pub fn text(&self) -> String {
        let connect = crate::i18n::CONNECT.get();
        match self {
            Failure::Dropped(e) => trf!(
                "The connection to the lights dropped ({e}). Click \"{connect}\" to try again.",
                "A conexão com as luzes caiu ({e}). Clique em Conectar para tentar de novo.",
                "Se perdió la conexión con las luces ({e}). Haz clic en \"{connect}\" para intentarlo de nuevo."
            ),
            Failure::Closed => tr(
                "OpenRGB closed on its own while starting.",
                "O OpenRGB fechou sozinho ao iniciar.",
                "OpenRGB se cerró solo al iniciar.",
            )
            .into(),
            Failure::NoAnswer { port, detail } => trf!(
                "Nothing answered on port {port} ({detail}).",
                "Nada respondeu na porta {port} ({detail}).",
                "Nada respondió en el puerto {port} ({detail})."
            ),
            Failure::TooSlow => tr(
                "OpenRGB took too long to open.",
                "O OpenRGB demorou demais para abrir.",
                "OpenRGB tardó demasiado en abrirse.",
            )
            .into(),
            Failure::NoDevices => {
                let hint = if cfg!(windows) {
                    tr(
                        " Memory and some motherboards only show up with PawnIO installed (pawnio.eu) and NexRGB running as administrator.",
                        " Memórias e algumas placas-mãe só aparecem com o PawnIO instalado (pawnio.eu) e o NexRGB aberto como administrador.",
                        " La memoria y algunas placas base solo aparecen con PawnIO instalado (pawnio.eu) y NexRGB abierto como administrador.",
                    )
                } else {
                    ""
                };
                trf!(
                    "OpenRGB opened but did not find any device with lights.{hint}",
                    "O OpenRGB abriu, mas não encontrou nenhum aparelho com luz.{hint}",
                    "OpenRGB se abrió, pero no encontró ningún dispositivo con luces.{hint}"
                )
            }
            Failure::AlreadyOpen => trf!(
                "OpenRGB is already open but not accepting connections. Close it and click \"{connect}\".",
                "O OpenRGB já está aberto, mas sem aceitar conexões. Feche-o e clique em Conectar.",
                "OpenRGB ya está abierto, pero no acepta conexiones. Ciérralo y haz clic en \"{connect}\"."
            ),
            Failure::OtherProgram => trf!(
                "Another lights program is open. Close it and click \"{connect}\".",
                "Outro programa de luzes está aberto. Feche-o e clique em Conectar.",
                "Hay otro programa de luces abierto. Ciérralo y haz clic en \"{connect}\"."
            ),
            Failure::CannotOpen(e) => trf!(
                "Couldn't open OpenRGB ({e}).",
                "Não consegui abrir o OpenRGB ({e}).",
                "No pude abrir OpenRGB ({e})."
            ),
            Failure::NotInstalled if cfg!(target_os = "linux") => tr(
                "OpenRGB is not installed. It is free and needed to talk to the lights.",
                "O OpenRGB não está instalado. Ele é gratuito e necessário para falar com as luzes.",
                "OpenRGB no está instalado. Es gratuito y hace falta para hablar con las luces.",
            )
            .into(),
            Failure::NotInstalled => tr(
                "Couldn't find OpenRGB. It is free and needed to talk to the lights: install it or put its folder next to NexRGB.",
                "Não encontrei o OpenRGB. Ele é gratuito e necessário para falar com as luzes: instale-o ou coloque a pasta dele ao lado do NexRGB.",
                "No encontré OpenRGB. Es gratuito y hace falta para hablar con las luces: instálalo o pon su carpeta junto a NexRGB.",
            )
            .into(),
            Failure::Detail(e) => {
                let e = e.to_string();
                let mut c = e.chars();
                c.next().map_or(String::new(), |f| {
                    let dot = if e.ends_with(['.', '!', '?']) { "" } else { "." };
                    format!("{}{}{dot}", f.to_uppercase(), c.as_str())
                })
            }
        }
    }
}

pub enum Cmd {
    Connect,
    Disconnect,
    Quit,
}

pub struct Shared {
    pub project: Arc<Project>,
    pub devices: Arc<Vec<Device>>,
    /// Current colors, per device and LED, as shown on screen.
    pub frame: Vec<Vec<Rgb>>,
    pub status: Status,
    pub readings: Readings,
    /// Progress of the general effect.
    pub phase: f32,
    /// Index of the device being identified and the moment its blink started; it lasts 2.4 seconds.
    pub identify: Option<(usize, Instant)>,
}

#[derive(Clone)]
pub struct Handle(Arc<Mutex<Shared>>);

impl Handle {
    /// Locks the shared state, recovering it if another thread panicked while holding the lock.
    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Starts the engine thread and returns its shared state, its command channel and its handle.
///
/// With `live` false the engine only renders: it never opens a connection, starts a program or
/// captures sound.
pub fn start(
    project: Project,
    devices: Vec<Device>,
    port: u16,
    live: bool,
) -> (Handle, Sender<Cmd>, std::thread::JoinHandle<()>) {
    let shared = Handle(Arc::new(Mutex::new(Shared {
        project: Arc::new(project),
        devices: Arc::new(devices),
        frame: vec![],
        status: Status::Off,
        readings: Readings::default(),
        phase: 0.0,
        identify: None,
    })));
    let (tx, rx) = channel();
    let h = shared.clone();
    let thread = std::thread::spawn(move || Engine::new(h, port, live).run(rx));
    (shared, tx, thread)
}

/// Returns the colors of all LEDs, per device and LED, with each device's brightness applied.
///
/// `phases` holds the animation phase of the general effect (key `""`) and of every device that
/// has its own effect (keyed by the device key).
pub fn render(
    look: &Look,
    devs: &[Device],
    phases: &HashMap<String, f32>,
    s: &Readings,
) -> Vec<Vec<Rgb>> {
    let phase = |k: &str| phases.get(k).copied().unwrap_or(0.0);
    let mut general = look.effect.clone();
    general.phase = phase("");
    devs.iter()
        .map(|d| {
            let mut out = vec![[0u8; 3]; d.leds.len()];
            let Some(cfg) = look.devices.get(&d.key) else {
                return out;
            };
            let own = cfg.own_effect.clone().map(|mut e| {
                e.phase = phase(&d.key);
                e
            });
            let fx = own.as_ref().unwrap_or(&general);
            for (z, zone) in d.zones.iter().enumerate() {
                let Some(zc) = cfg.zones.get(z) else { continue };
                let (cells, w, h) = zone_cells(d, z, zc.shape);
                for (i, c) in cells.iter().enumerate() {
                    let led = zone.start + i;
                    if let Some(o) = out.get_mut(led) {
                        let (x, y) = zc.to_map(c.x + c.w / 2.0, c.y + c.h / 2.0, w, h);
                        let base = cfg
                            .paint
                            .get(&led)
                            .copied()
                            .unwrap_or_else(|| fx.sample(x, y, s));
                        *o = base.map(|v| (v as f32 * cfg.brightness) as u8);
                    }
                }
            }
            out
        })
        .collect()
}

struct Engine {
    shared: Handle,
    port: u16,
    live: bool,
    client: Option<Client>,
    child: Option<Child>,
    starting: Option<Starting>,
    original: HashMap<String, (Option<SavedMode>, Vec<Rgb>)>,
    /// Devices that are already in direct mode because of us.
    taken: Vec<bool>,
    sent: Vec<(Vec<Rgb>, Instant)>,
    resized: HashSet<(String, usize, usize)>,
    checked: Instant,
}

struct Starting {
    since: Instant,
    next_try: Instant,
    count: usize,
    stable_since: Instant,
}

impl Engine {
    fn new(shared: Handle, port: u16, live: bool) -> Self {
        Self {
            shared,
            port,
            live,
            client: None,
            child: None,
            starting: None,
            original: HashMap::new(),
            taken: vec![],
            sent: vec![],
            resized: HashSet::new(),
            checked: Instant::now(),
        }
    }

    fn status(&self, s: Status) {
        self.shared.lock().status = s;
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        let mut sensors = Sensors::new();
        let mut phases: HashMap<String, f32> = HashMap::new();
        let mut last = Instant::now();
        loop {
            let began = Instant::now();
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Connect
                        if self.live && self.client.is_none() && self.starting.is_none() =>
                    {
                        self.begin()
                    }
                    Cmd::Connect => {}
                    Cmd::Disconnect => {
                        self.release();
                        self.status(Status::Off);
                    }
                    Cmd::Quit => {
                        self.release();
                        return;
                    }
                }
            }
            if self.starting.is_some()
                && let Err(e) = self.keep_starting()
            {
                self.release();
                self.status(Status::Failed(e));
            }

            let dt = last.elapsed().as_secs_f32().min(0.25);
            last = Instant::now();
            let (project, devices) = {
                let s = self.shared.lock();
                (s.project.clone(), s.devices.clone())
            };
            let mut look = std::borrow::Cow::Borrowed(&project.look);
            if !look.is_ready(&devices) {
                look.to_mut().ensure(&devices);
            }
            let audio = look.effect.needs_audio()
                || look
                    .devices
                    .values()
                    .any(|d| d.own_effect.as_ref().is_some_and(|e| e.needs_audio()));
            sensors.update(audio && self.live);

            let mut step = |k: &str, speed: f32| {
                let p = phases.entry(k.to_string()).or_insert(0.0);
                *p = (*p + dt * speed) % 36000.0;
            };
            step("", look.effect.speed);
            for d in devices.iter() {
                if let Some(e) = look.devices.get(&d.key).and_then(|c| c.own_effect.as_ref()) {
                    step(&d.key, e.speed);
                }
            }
            let readings = if self.live {
                sensors.now.clone()
            } else {
                Readings::demo(phases[""])
            };
            let mut frame = render(&look, &devices, &phases, &readings);
            let master = if project.lights_on {
                project.brightness
            } else {
                0.0
            };
            for c in frame.iter_mut().flatten() {
                *c = c.map(|v| (v as f32 * master) as u8);
            }
            {
                let mut s = self.shared.lock();
                if let Some((d, t)) = s.identify {
                    let ms = t.elapsed().as_millis();
                    if ms > 2400 {
                        s.identify = None;
                    } else if let Some(f) = frame.get_mut(d) {
                        let on = (ms / 300) % 2 == 0;
                        f.fill(if on { [255; 3] } else { [0; 3] });
                    }
                }
                s.frame = frame.clone();
                s.readings = readings;
                s.phase = phases[""];
            }
            if self.client.is_some()
                && let Err(e) = self.send(&look, &devices, &frame)
            {
                self.client = None;
                self.release();
                self.status(Status::Failed(Failure::Dropped(e)));
            }
            let target = Duration::from_secs_f32(1.0 / project.fps.clamp(5, 60) as f32);
            std::thread::sleep(
                target
                    .saturating_sub(began.elapsed())
                    .max(Duration::from_millis(2)),
            );
        }
    }

    fn begin(&mut self) {
        let now = Instant::now();
        self.starting = Some(Starting {
            since: now,
            next_try: now,
            count: 0,
            stable_since: now,
        });
        self.status(Status::Starting);
    }

    /// Advances the connection by one step; never blocks for long.
    fn keep_starting(&mut self) -> Result<(), Failure> {
        let Some(st) = &mut self.starting else {
            return Ok(());
        };
        if Instant::now() < st.next_try {
            return Ok(());
        }
        st.next_try = Instant::now() + Duration::from_millis(500);
        let late = st.since.elapsed() > Duration::from_secs(45);
        let Some(client) = &mut self.client else {
            match Client::connect(self.port) {
                Ok(c) => self.client = Some(c),
                Err(e) => {
                    if let Some(child) = &mut self.child {
                        if let Ok(Some(_)) = child.try_wait() {
                            self.child = None;
                            return Err(Failure::Closed);
                        }
                    } else if self.port != DEFAULT_PORT {
                        return Err(Failure::NoAnswer {
                            port: self.port,
                            detail: e,
                        });
                    } else {
                        self.child = Some(launch(self.port)?);
                    }
                    if late {
                        return Err(Failure::TooSlow);
                    }
                }
            }
            return Ok(());
        };
        // Wait for the device scan to finish: the count must stop changing.
        client.poll()?;
        let n = client.count()?;
        if n != st.count {
            st.count = n;
            st.stable_since = Instant::now();
        }
        if n > 0 && st.stable_since.elapsed() > Duration::from_millis(2500) {
            self.starting = None;
            self.refresh()?;
            self.status(Status::On);
        } else if late {
            return Err(Failure::NoDevices);
        }
        Ok(())
    }

    /// Re-reads the device list.
    fn refresh(&mut self) -> Result<(), Message> {
        let Some(client) = &mut self.client else {
            return Ok(());
        };
        let found = client.devices()?;
        self.checked = Instant::now();
        self.taken = vec![false; found.len()];
        self.sent = vec![(vec![], Instant::now()); found.len()];
        for f in &found {
            self.original
                .entry(f.device.key.clone())
                .or_insert((f.mode.clone(), f.colors.clone()));
        }
        let mut s = self.shared.lock();
        s.devices = Arc::new(found.into_iter().map(|f| f.device).collect());
        s.identify = None;
        Ok(())
    }

    fn send(&mut self, look: &Look, devs: &[Device], frame: &[Vec<Rgb>]) -> Result<(), Message> {
        if self.starting.is_some() {
            return Ok(());
        }
        let Some(client) = &mut self.client else {
            return Ok(());
        };
        client.poll()?;
        if self.checked.elapsed() > Duration::from_secs(3) {
            self.checked = Instant::now();
            client.list_changed |= client.count()? != devs.len();
        }
        if client.list_changed || self.taken.len() != devs.len() {
            return self.refresh();
        }
        for (i, d) in devs.iter().enumerate() {
            let Some(cfg) = look.devices.get(&d.key) else {
                continue;
            };
            if !d.has_lights() {
                continue;
            }
            if !cfg.enabled {
                if self.taken[i] {
                    self.taken[i] = false;
                    give_back(client, i, self.original.get(&d.key))?;
                }
                continue;
            }
            for (z, zone) in d.zones.iter().enumerate() {
                let want = cfg.zones.get(z).and_then(|c| c.leds);
                let Some(n) = want else { continue };
                let valid =
                    zone.resizable() && n != zone.count && (zone.min..=zone.max).contains(&n);
                if valid && self.resized.insert((d.key.clone(), z, n)) {
                    // Forget the old sizes so that we can go back to them later.
                    self.resized
                        .retain(|r| r.0 != d.key || r.1 != z || r.2 == n);
                    client.resize_zone(i, z, n)?;
                    std::thread::sleep(Duration::from_millis(250));
                    return self.refresh();
                }
            }
            if !self.taken[i] {
                client.direct_mode(i)?;
                self.taken[i] = true;
                self.sent[i].0.clear();
            }
            let Some(shown) = frame.get(i) else { continue };
            let colors: Vec<Rgb> = shown
                .iter()
                .map(|c| [0, 1, 2].map(|k| (c[k] as f32 * cfg.gain[k].clamp(0.0, 1.0)) as u8))
                .collect();
            let (old, at) = &self.sent[i];
            if !colors.is_empty() && (*old != colors || at.elapsed() > Duration::from_secs(5)) {
                client.set_colors(i, &colors)?;
                self.sent[i] = (colors, Instant::now());
            }
        }
        Ok(())
    }

    /// Returns the lights to their previous state and closes only what we opened.
    fn release(&mut self) {
        self.starting = None;
        if let Some(mut client) = self.client.take() {
            let (devs, restore) = {
                let s = self.shared.lock();
                (s.devices.clone(), s.project.restore_on_exit)
            };
            let mut any = false;
            for (i, d) in devs.iter().enumerate() {
                if restore && self.taken.get(i) == Some(&true) {
                    any |= give_back(&mut client, i, self.original.get(&d.key)).is_ok();
                }
            }
            if any {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        self.taken.clear();
        self.sent.clear();
        self.original.clear();
        self.resized.clear();
        if let Some(mut child) = self.child.take() {
            // Ask it to close gracefully, so a write is not cut in the middle. On Windows there is
            // no such request for programs without a window: all that is left is to wait for the
            // last write and then end it.
            let patience = if cfg!(unix) {
                let _ = Command::new("kill")
                    .args(["-TERM", &child.id().to_string()])
                    .status();
                Duration::from_secs(3)
            } else {
                Duration::from_millis(400)
            };
            let t = Instant::now();
            while t.elapsed() < patience {
                if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn give_back(
    client: &mut Client,
    i: usize,
    before: Option<&(Option<SavedMode>, Vec<Rgb>)>,
) -> Result<(), Message> {
    match before {
        Some((Some(m), _)) if !m.direct => client.restore_mode(i, m),
        Some((_, colors)) if colors.iter().any(|c| *c != [0; 3]) => client.set_colors(i, colors),
        _ => Ok(()),
    }
}

/// Returns the lowercase names of the programs that are open now.
fn running() -> Vec<String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else {
        return vec![];
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    sys.processes()
        .values()
        .map(|p| p.name().to_string_lossy().to_lowercase())
        .collect()
}

/// Returns where to look for OpenRGB: inside the NexRGB package, installed on the system and,
/// finally, on the `PATH`.
fn openrgb_places() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = crate::bundle::openrgb().into_iter().collect();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            v.extend(
                std::env::var_os(var).map(|p| Path::new(&p).join("OpenRGB").join("OpenRGB.exe")),
            );
        }
    } else if cfg!(target_os = "macos") {
        v.push("/Applications/OpenRGB.app/Contents/MacOS/OpenRGB".into());
    }
    v.push("openrgb".into());
    v
}

/// Starts OpenRGB without a window, accepting connections only from this computer.
fn launch(port: u16) -> Result<Child, Failure> {
    let names = running();
    // Two programs working on the lights at the same time get in each other's way.
    if names.iter().any(|n| n == "openrgb" || n == "openrgb.exe") {
        return Err(Failure::AlreadyOpen);
    }
    if names
        .iter()
        .any(|n| n.contains("rgb") && !n.starts_with("nexrgb"))
    {
        return Err(Failure::OtherProgram);
    }
    for place in openrgb_places() {
        let mut cmd = Command::new(&place);
        cmd.args([
            "--server",
            "--server-host",
            "127.0.0.1",
            "--server-port",
            &port.to_string(),
            "--noautoconnect",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        crate::bundle::APPIMAGE_VARS
            .iter()
            .for_each(|v| _ = cmd.env_remove(v));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.spawn() {
            Ok(child) => return Ok(child),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Failure::CannotOpen(e.into())),
        }
    }
    Err(Failure::NotInstalled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::EffectCfg;
    use crate::model::{DeviceCfg, sample_devices};

    #[test]
    fn pintura_e_brilho_vencem_o_efeito() {
        let devs = sample_devices();
        let mut look = Look {
            effect: EffectCfg::new("solida"),
            ..Default::default()
        };
        look.ensure(&devs);
        let cfg: &mut DeviceCfg = look.devices.get_mut(&devs[0].key).unwrap();
        cfg.paint.insert(2, [200, 100, 0]);
        cfg.brightness = 0.5;
        let f = render(&look, &devs, &HashMap::new(), &Readings::default());
        assert_eq!(f[0][2], [100, 50, 0]);
        assert_eq!(f[0][3], [127, 60, 20]);
        assert_eq!(f[1][0], [255, 120, 40]);
    }

    #[test]
    fn falhas_sao_escritas_no_idioma_na_hora_de_mostrar() {
        use crate::i18n::{Lang, Text};
        const GONE: Text = Text::new(
            "OpenRGB was closed",
            "o OpenRGB foi fechado",
            "OpenRGB se cerró",
        );
        let all = [
            Failure::Dropped(Message::System("x".into())),
            Failure::Closed,
            Failure::NoAnswer {
                port: 7,
                detail: Message::System("y".into()),
            },
            Failure::TooSlow,
            Failure::NoDevices,
            Failure::AlreadyOpen,
            Failure::OtherProgram,
            Failure::CannotOpen(Message::System("z".into())),
            Failure::NotInstalled,
            Failure::Detail(GONE.into()),
            Failure::Dropped(GONE.into()),
        ];
        let say = |l, f: &Failure| {
            crate::i18n::set(Some(l));
            f.text()
        };
        for f in &all {
            let [en, pt, es] = Lang::ALL.map(|l| say(l, f));
            assert!(
                !en.is_empty() && en != pt && pt != es && en != es,
                "{f:?}: {en} / {pt} / {es}"
            );
        }
        // The texts that quote the button quote it as it is written in that language.
        let f = Failure::AlreadyOpen;
        assert!(say(Lang::En, &f).contains("\"Connect to the lights\""));
        assert!(say(Lang::Es, &f).contains("\"Conectar a las luces\""));
        let no_answer = Failure::NoAnswer {
            port: 7,
            detail: Message::System("y".into()),
        };
        assert_eq!(say(Lang::En, &no_answer), "Nothing answered on port 7 (y).");
        // A detail that is one of our texts follows the language, with nothing of the previous
        // one left, even inside the sentence that wraps it.
        let dropped = Failure::Dropped(GONE.into());
        assert_eq!(
            say(Lang::En, &dropped),
            "The connection to the lights dropped (OpenRGB was closed). Click \"Connect to the lights\" to try again."
        );
        let es = say(Lang::Es, &dropped);
        assert!(
            es.contains("(OpenRGB se cerró)") && !es.contains("was closed"),
            "{es}"
        );
        let pt = say(Lang::Pt, &Failure::Detail(GONE.into()));
        assert_eq!(pt, "O OpenRGB foi fechado.");
        crate::i18n::set(Some(Lang::En));
    }

    /// The whole path, against an isolated OpenRGB with fake devices.
    #[test]
    #[ignore]
    fn motor_com_servidor_isolado() {
        let port: u16 = std::env::var("NEXRGB_TESTE_PORTA")
            .expect("defina NEXRGB_TESTE_PORTA")
            .parse()
            .unwrap();
        assert_ne!(port, DEFAULT_PORT);
        let look = Look {
            effect: EffectCfg::new("solida"),
            ..Default::default()
        };
        let (h, tx, thread) = start(
            Project {
                look,
                ..Default::default()
            },
            vec![],
            port,
            true,
        );
        tx.send(Cmd::Connect).unwrap();
        let wait = |what: &str, ok: &mut dyn FnMut() -> bool| {
            let t = Instant::now();
            while !ok() {
                assert!(t.elapsed() < Duration::from_secs(20), "demorou: {what}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait("conectar", &mut || h.lock().status == Status::On);
        let mut other = Client::connect(port).unwrap();
        wait("todos na cor única", &mut || {
            let seen = other.devices().unwrap();
            seen.len() >= 3
                && seen
                    .iter()
                    .all(|f| f.colors.iter().all(|c| *c == [255, 120, 40]))
        });
        // A device marked as not to be controlled is left alone.
        let devs = h.lock().devices.clone();
        let mut p = (*h.lock().project).clone();
        p.look.ensure(&devs);
        p.look.effect.colors = vec![[0, 0, 250]];
        p.look.devices.get_mut(&devs[0].key).unwrap().enabled = false;
        h.lock().project = Arc::new(p);
        wait("só os outros azuis", &mut || {
            let seen = other.devices().unwrap();
            assert!(
                seen[0].colors.iter().all(|c| *c != [0, 0, 250]),
                "o aparelho desmarcado mudou"
            );
            seen[1..]
                .iter()
                .all(|f| f.colors.iter().all(|c| *c == [0, 0, 250]))
        });
        tx.send(Cmd::Quit).unwrap();
        thread.join().unwrap();
    }

    /// The real Connect button: starts OpenRGB, lights up the devices and closes everything on
    /// exit.
    ///
    /// Only runs inside a sandbox that has no access to the PC's lights.
    #[test]
    #[ignore]
    fn abre_e_fecha_o_openrgb_na_caixa() {
        if std::env::var_os("NEXRGB_TESTE_CAIXA").is_none() {
            return;
        }
        for d in [
            "/dev/hidraw0",
            "/dev/hidraw6",
            "/dev/i2c-0",
            "/dev/i2c-8",
            "/dev/bus/usb",
        ] {
            assert!(
                !std::path::Path::new(d).exists(),
                "{d} acessível: não é seguro testar"
            );
        }
        let running = || super::running().iter().any(|n| n == "openrgb");
        assert!(!running());
        let (h, tx, thread) = start(Project::default(), vec![], DEFAULT_PORT, true);
        tx.send(Cmd::Connect).unwrap();
        let t = Instant::now();
        while h.lock().status != Status::On {
            let s = h.lock().status.clone();
            assert!(
                !matches!(s, Status::Failed(_)) && t.elapsed() < Duration::from_secs(50),
                "{s:?}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        println!(
            "conectou em {:.1}s com {} aparelhos",
            t.elapsed().as_secs_f32(),
            h.lock().devices.len()
        );
        assert!(running());
        tx.send(Cmd::Quit).unwrap();
        thread.join().unwrap();
        assert!(!running(), "o OpenRGB ficou aberto");
    }
}
