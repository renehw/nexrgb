//! Cliente do protocolo de rede do OpenRGB (só neste computador, 127.0.0.1).
//!
//! Usa somente o modo direto, que é temporário: nunca pede para gravar nada na
//! memória permanente dos aparelhos.

use crate::model::{Device, Kind, Rgb, Zone, finish_devices};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const COUNT: u32 = 0;
const DATA: u32 = 1;
const PROTOCOL: u32 = 40;
const CLIENT_NAME: u32 = 50;
const LIST_UPDATED: u32 = 100;
const RESIZE_ZONE: u32 = 1000;
const UPDATE_LEDS: u32 = 1050;
const CUSTOM_MODE: u32 = 1100;
const UPDATE_MODE: u32 = 1101;

const MAX_PACKET: usize = 16 * 1024 * 1024;
const OUR_PROTOCOL: u32 = 4;

pub struct Client {
    stream: TcpStream,
    protocol: u32,
    pub list_changed: bool,
}

/// Modo em que o aparelho estava antes, para devolver ao sair.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedMode {
    pub index: u32,
    pub raw: Vec<u8>,
    pub direct: bool,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub device: Device,
    pub mode: Option<SavedMode>,
    pub colors: Vec<Rgb>,
}

type Res<T> = Result<T, String>;

impl Client {
    pub fn connect(port: u16) -> Res<Self> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300))
            .map_err(|e| e.to_string())?;
        stream.set_nodelay(true).ok();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(Duration::from_secs(4)))
            .map_err(|e| e.to_string())?;
        let mut c = Self {
            stream,
            protocol: 0,
            list_changed: false,
        };
        let reply = c.ask(0, PROTOCOL, &OUR_PROTOCOL.to_le_bytes())?;
        c.protocol = Reader::new(&reply).u32()?.min(OUR_PROTOCOL);
        c.send(0, CLIENT_NAME, b"NexRGB\0")?;
        Ok(c)
    }

    fn send(&mut self, dev: u32, id: u32, body: &[u8]) -> Res<()> {
        let mut p = Vec::with_capacity(16 + body.len());
        p.extend_from_slice(b"ORGB");
        for v in [dev, id, body.len() as u32] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(body);
        self.stream.write_all(&p).map_err(|e| e.to_string())
    }

    fn receive(&mut self) -> Res<(u32, u32, Vec<u8>)> {
        let mut h = [0u8; 16];
        self.stream.read_exact(&mut h).map_err(|e| e.to_string())?;
        if &h[..4] != b"ORGB" {
            return Err("resposta desconhecida".into());
        }
        let f = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        let len = f(12) as usize;
        if len > MAX_PACKET {
            return Err("resposta grande demais".into());
        }
        let mut body = vec![0; len];
        self.stream
            .read_exact(&mut body)
            .map_err(|e| e.to_string())?;
        Ok((f(4), f(8), body))
    }

    fn ask(&mut self, dev: u32, id: u32, body: &[u8]) -> Res<Vec<u8>> {
        self.send(dev, id, body)?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            let (d, i, b) = self.receive()?;
            if i == id && d == dev {
                return Ok(b);
            }
            self.list_changed |= i == LIST_UPDATED;
        }
        Err("o OpenRGB demorou demais para responder".into())
    }

    /// Lê avisos pendentes sem travar.
    pub fn poll(&mut self) -> Res<()> {
        loop {
            self.stream
                .set_nonblocking(true)
                .map_err(|e| e.to_string())?;
            let r = self.stream.peek(&mut [0u8; 1]);
            self.stream
                .set_nonblocking(false)
                .map_err(|e| e.to_string())?;
            match r {
                Ok(0) => return Err("o OpenRGB foi fechado".into()),
                Ok(_) => {
                    let (_, id, _) = self.receive()?;
                    self.list_changed |= id == LIST_UPDATED;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    pub fn count(&mut self) -> Res<usize> {
        let b = self.ask(0, COUNT, &[])?;
        Ok(Reader::new(&b).u32()? as usize)
    }

    /// Índice no OpenRGB = posição na lista devolvida.
    pub fn devices(&mut self) -> Res<Vec<Found>> {
        self.list_changed = false;
        let n = self.count()?.min(256);
        let version = self.protocol;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let b = self.ask(i as u32, DATA, &version.to_le_bytes())?;
            out.push(parse_controller(&b, version)?);
        }
        let mut devs: Vec<Device> = out.iter().map(|f| f.device.clone()).collect();
        finish_devices(&mut devs);
        for (f, d) in out.iter_mut().zip(devs) {
            f.device = d;
        }
        Ok(out)
    }

    pub fn direct_mode(&mut self, dev: usize) -> Res<()> {
        self.send(dev as u32, CUSTOM_MODE, &[])
    }

    pub fn restore_mode(&mut self, dev: usize, m: &SavedMode) -> Res<()> {
        let mut b = Vec::with_capacity(8 + m.raw.len());
        b.extend_from_slice(&((8 + m.raw.len()) as u32).to_le_bytes());
        b.extend_from_slice(&m.index.to_le_bytes());
        b.extend_from_slice(&m.raw);
        self.send(dev as u32, UPDATE_MODE, &b)
    }

    pub fn set_colors(&mut self, dev: usize, colors: &[Rgb]) -> Res<()> {
        let size = 4 + 2 + colors.len() * 4;
        let mut b = Vec::with_capacity(size);
        b.extend_from_slice(&(size as u32).to_le_bytes());
        b.extend_from_slice(&(colors.len() as u16).to_le_bytes());
        for c in colors {
            b.extend_from_slice(&[c[0], c[1], c[2], 0]);
        }
        self.send(dev as u32, UPDATE_LEDS, &b)
    }

    pub fn resize_zone(&mut self, dev: usize, zone: usize, leds: usize) -> Res<()> {
        let mut b = (zone as u32).to_le_bytes().to_vec();
        b.extend_from_slice(&(leds as u32).to_le_bytes());
        self.send(dev as u32, RESIZE_ZONE, &b)
    }
}

// ---------- leitura dos dados ----------

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, at: 0 }
    }
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let s = self
            .b
            .get(self.at..self.at + n)
            .ok_or("dados incompletos do OpenRGB")?;
        self.at += n;
        Ok(s)
    }
    fn u16(&mut self) -> Res<usize> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]) as usize)
    }
    fn u32(&mut self) -> Res<u32> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn text(&mut self) -> Res<String> {
        let n = self.u16()?;
        let s = self.take(n)?;
        Ok(String::from_utf8_lossy(s)
            .trim_end_matches('\0')
            .to_string())
    }
    fn colors(&mut self) -> Res<Vec<Rgb>> {
        let n = self.u16()?;
        Ok(self
            .take(n * 4)?
            .chunks(4)
            .map(|c| [c[0], c[1], c[2]])
            .collect())
    }
}

fn parse_controller(b: &[u8], v: u32) -> Res<Found> {
    let mut r = Reader::new(b);
    r.u32()?; // tamanho total
    let kind = Kind::from_type(r.u32()? as i32 as i64);
    let name = r.text()?;
    if v >= 1 {
        r.text()?; // fabricante
    }
    for _ in 0..3 {
        r.text()?; // descrição, versão, número de série
    }
    let location = r.text()?;
    let n_modes = r.u16()?;
    let active = r.u32()?;
    let mut mode = None;
    for i in 0..n_modes {
        let start = r.at;
        let mode_name = r.text()?;
        // valor, flags, velocidade mín./máx., [brilho mín./máx.], cores mín./máx.,
        // velocidade, [brilho], direção, modo de cor
        let words = if v >= 3 { 12 } else { 9 };
        r.take(words * 4)?;
        r.colors()?;
        if i as u32 == active {
            let direct = mode_name.eq_ignore_ascii_case("direct");
            mode = Some(SavedMode {
                index: active,
                raw: b[start..r.at].to_vec(),
                direct,
            });
        }
    }
    let n_zones = r.u16()?;
    let mut zones = vec![];
    let mut start = 0;
    for _ in 0..n_zones {
        let name = r.text()?;
        r.u32()?; // tipo
        let (min, max, count) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
        let bytes = r.u16()?;
        let mut matrix = None;
        if bytes >= 8 {
            let mut m = Reader::new(r.take(bytes)?);
            let (h, w) = (m.u32()? as usize, m.u32()? as usize);
            let map: Vec<u32> = m.b[8..]
                .as_chunks()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect();
            if w > 0 && h > 0 && w.checked_mul(h) == Some(map.len()) {
                matrix = Some((w, h, map));
            }
        }
        if v >= 4 {
            for _ in 0..r.u16()? {
                r.text()?;
                r.take(12)?;
            }
        }
        zones.push(Zone {
            name,
            start,
            count,
            min,
            max,
            matrix,
        });
        start += count;
    }
    let mut leds = vec![];
    for _ in 0..r.u16()? {
        leds.push(r.text()?);
        r.u32()?;
    }
    let colors = r.colors()?;
    // Uma zona nunca pode apontar para LEDs que não existem.
    for z in &mut zones {
        z.start = z.start.min(leds.len());
        z.count = z.count.min(leds.len() - z.start);
    }
    Ok(Found {
        device: Device {
            key: String::new(),
            name,
            kind,
            location,
            zones,
            leds,
        },
        mode,
        colors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Roda só contra um OpenRGB isolado com aparelhos de mentira:
    /// NEXRGB_TESTE_PORTA=6799 cargo test -- --ignored
    #[test]
    #[ignore]
    fn conversa_com_servidor_isolado() {
        let port: u16 = std::env::var("NEXRGB_TESTE_PORTA")
            .expect("defina NEXRGB_TESTE_PORTA")
            .parse()
            .unwrap();
        assert_ne!(
            port, 6742,
            "nunca testar na porta padrão, que controla luzes reais"
        );
        let mut c = Client::connect(port).unwrap();
        let found = c.devices().unwrap();
        assert!(!found.is_empty());
        for (i, f) in found.iter().enumerate() {
            let n = f.device.leds.len();
            println!(
                "{} | {:?} | {} LEDs | {} zonas",
                f.device.name,
                f.device.kind,
                n,
                f.device.zones.len()
            );
            assert!(
                f.device.name.starts_with("Debug") || f.device.name.trim().is_empty(),
                "só aparelhos de mentira"
            );
            assert_eq!(f.device.zones.iter().map(|z| z.count).sum::<usize>(), n);
            let want: Vec<Rgb> = (0..n).map(|k| [k as u8, 200, 255 - k as u8]).collect();
            c.direct_mode(i).unwrap();
            c.set_colors(i, &want).unwrap();
            let mut got = vec![];
            for _ in 0..40 {
                got = c.devices().unwrap()[i].colors.clone();
                if got == want {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            assert_eq!(got, want, "cores de {}", f.device.name);
            if let Some(m) = &f.mode {
                c.restore_mode(i, m).unwrap();
            }
        }
        assert_eq!(c.count().unwrap(), found.len(), "a conexão continua viva");
    }
}
