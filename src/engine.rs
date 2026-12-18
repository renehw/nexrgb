//! Motor das luzes: calcula as cores e envia aos aparelhos em segundo plano,
//! mesmo com a janela minimizada.

use crate::model::{Device, Look, Project, Rgb, zone_cells};
use crate::openrgb::{Client, SavedMode};
use crate::sensors::{Readings, Sensors};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 6742;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Starting,
    On,
    Failed(String),
}

pub enum Cmd {
    Connect,
    Disconnect,
    Quit,
}

pub struct Shared {
    pub project: Arc<Project>,
    pub devices: Arc<Vec<Device>>,
    /// Cores atuais, por aparelho e LED, como aparecem na tela.
    pub frame: Vec<Vec<Rgb>>,
    pub status: Status,
    pub readings: Readings,
    /// Andamento do efeito geral.
    pub phase: f32,
    pub identify: Option<(usize, Instant)>,
}

#[derive(Clone)]
pub struct Handle(Arc<Mutex<Shared>>);

impl Handle {
    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// `live` falso: só desenha, nunca abre conexão, programa ou captura de som.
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

/// Cores de todos os LEDs, já com o brilho de cada aparelho.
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
    /// Aparelhos que já estão em modo direto por nossa causa.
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
                self.status(Status::Failed(format!(
                    "A conexão com as luzes caiu ({e}). Clique em Conectar para tentar de novo."
                )));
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

    /// Um passo da conexão; nunca bloqueia por muito tempo.
    fn keep_starting(&mut self) -> Result<(), String> {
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
                            return Err("O OpenRGB fechou sozinho ao iniciar.".into());
                        }
                    } else if self.port != DEFAULT_PORT {
                        return Err(format!("Nada respondeu na porta {} ({e}).", self.port));
                    } else {
                        self.child = Some(launch(self.port)?);
                    }
                    if late {
                        return Err("O OpenRGB demorou demais para abrir.".into());
                    }
                }
            }
            return Ok(());
        };
        // Espera a busca por aparelhos terminar: a contagem precisa parar de mudar.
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
            let hint = if cfg!(windows) {
                " Memórias e algumas placas-mãe só aparecem com o PawnIO instalado (pawnio.eu) e o NexRGB aberto como administrador."
            } else {
                ""
            };
            return Err(format!(
                "O OpenRGB abriu, mas não encontrou nenhum aparelho com luz.{hint}"
            ));
        }
        Ok(())
    }

    /// Relê a lista de aparelhos.
    fn refresh(&mut self) -> Result<(), String> {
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

    fn send(&mut self, look: &Look, devs: &[Device], frame: &[Vec<Rgb>]) -> Result<(), String> {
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
            if d.leds.is_empty() && d.zones.iter().all(|z| !z.resizable()) {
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
                    // Esquece os tamanhos antigos para poder voltar a eles depois.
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

    /// Devolve as luzes ao estado de antes e fecha só o que nós abrimos.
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
            // Pede para fechar com calma, para não cortar uma escrita no meio. No Windows não há
            // esse pedido para programas sem janela: só resta esperar a última escrita e encerrar.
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
) -> Result<(), String> {
    match before {
        Some((Some(m), _)) if !m.direct => client.restore_mode(i, m),
        Some((_, colors)) if colors.iter().any(|c| *c != [0; 3]) => client.set_colors(i, colors),
        _ => Ok(()),
    }
}

/// Nomes, em minúsculas, dos programas abertos agora.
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

/// Onde procurar o OpenRGB: dentro do pacote do NexRGB, instalado no sistema e, por fim, no PATH.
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

/// Abre o OpenRGB sem janela, aceitando conexões só deste computador.
fn launch(port: u16) -> Result<Child, String> {
    let names = running();
    // Dois programas mexendo nas luzes ao mesmo tempo atrapalham um ao outro.
    if names.iter().any(|n| n == "openrgb" || n == "openrgb.exe") {
        return Err(
            "O OpenRGB já está aberto, mas sem aceitar conexões. Feche-o e clique em Conectar."
                .into(),
        );
    }
    if names
        .iter()
        .any(|n| n.contains("rgb") && !n.starts_with("nexrgb"))
    {
        return Err("Outro programa de luzes está aberto. Feche-o e clique em Conectar.".into());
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
            Err(e) => return Err(format!("Não consegui abrir o OpenRGB ({e}).")),
        }
    }
    Err(if cfg!(target_os = "linux") {
        "O OpenRGB não está instalado. Ele é gratuito e necessário para falar com as luzes.".into()
    } else {
        "Não encontrei o OpenRGB. Ele é gratuito e necessário para falar com as luzes: instale-o ou coloque \
         a pasta dele ao lado do NexRGB."
            .into()
    })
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

    /// O caminho inteiro, contra um OpenRGB isolado com aparelhos de mentira.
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
        // Um aparelho marcado para não ser controlado fica em paz.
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

    /// O botão Conectar de verdade: abre o OpenRGB, acende e fecha tudo ao sair.
    /// Só roda dentro de uma caixa sem acesso às luzes do PC.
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
