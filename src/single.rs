//! Uma cópia por vez: duas enviariam cores diferentes aos mesmos LEDs.
//!
//! Abrir de novo não some em silêncio: a cópia antiga fecha com calma e a nova assume.
//! (No Wayland um programa não pode trazer a própria janela de volta para a frente.)
//! As cópias conversam por arquivos pequenos, que funcionam igual nos três sistemas.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Tempo para a cópia antiga devolver as luzes e fechar o OpenRGB.
const HANDOVER: Duration = Duration::from_secs(20);

/// Enquanto existir, esta é a única cópia.
pub struct Only {
    dir: PathBuf,
    _lock: File,
}

pub enum Claim {
    /// Pode abrir. `reconnect`: a cópia anterior estava controlando as luzes.
    Open {
        only: Only,
        reconnect: bool,
    },
    AlreadyOpen,
}

/// O que a cópia aberta faz quando outra é aberta.
#[derive(Clone, Copy, PartialEq)]
pub enum Reply {
    /// Estava só na bandeja: ela mesma mostra a janela.
    Show,
    /// Fecha e passa a vez. `controlling`: estava controlando as luzes.
    Leave { controlling: bool },
}

const SHOWING: &[u8] = b"2";

fn request(dir: &Path) -> PathBuf {
    dir.join("nexrgb.pedido")
}

fn reply(dir: &Path) -> PathBuf {
    dir.join("nexrgb.resposta")
}

/// Pasta só desta pessoa, para a trava e os recados.
pub fn dir() -> Option<PathBuf> {
    if cfg!(target_os = "linux")
        && let Some(d) = std::env::var_os("XDG_RUNTIME_DIR")
    {
        return Some(d.into());
    }
    let d = crate::model::config_dir()?.join("nexrgb");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// `login`: aberto pelo sistema; nesse caso nunca toma o lugar de quem já está aberto.
pub fn claim(dir: &Path, login: bool) -> Result<Claim, String> {
    let err = |e: std::io::Error| e.to_string();
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("nexrgb.lock"))
        .map_err(err)?;
    let began = Instant::now();
    let mut asked = false;
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(TryLockError::Error(e)) => return Err(e.to_string()),
            Err(TryLockError::WouldBlock) if login => return Ok(Claim::AlreadyOpen),
            Err(TryLockError::WouldBlock) => {}
        }
        if asked && std::fs::read(reply(dir)).is_ok_and(|r| r == SHOWING) {
            let _ = std::fs::remove_file(reply(dir));
            return Ok(Claim::AlreadyOpen);
        }
        if began.elapsed() > HANDOVER {
            let _ = std::fs::remove_file(request(dir));
            return Err("outra cópia do NexRGB está aberta e não respondeu".into());
        }
        if !asked {
            let _ = std::fs::remove_file(reply(dir));
            std::fs::write(request(dir), "").map_err(err)?;
            asked = true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Sem pedido, uma resposta achada aqui é resto de outra vez.
    let reconnect = asked && std::fs::read(reply(dir)).is_ok_and(|r| r == b"1");
    let _ = std::fs::remove_file(reply(dir));
    let _ = std::fs::remove_file(request(dir));
    Ok(Claim::Open {
        only: Only {
            dir: dir.into(),
            _lock: lock,
        },
        reconnect,
    })
}

impl Only {
    /// Espera outra cópia ser aberta. `answer` decide na hora; `act` cumpre o que foi respondido.
    pub fn listen(
        self,
        answer: impl Fn() -> Reply + Send + 'static,
        act: impl Fn(Reply) + Send + 'static,
    ) {
        std::thread::spawn(move || {
            // `self` fica vivo aqui: a trava só cai quando o programa termina.
            loop {
                act(self.wait_turn(&answer));
            }
        });
    }

    fn wait_turn(&self, answer: &impl Fn() -> Reply) -> Reply {
        while std::fs::remove_file(request(&self.dir)).is_err() {
            std::thread::sleep(Duration::from_millis(250));
        }
        let r = answer();
        let text = match r {
            Reply::Show => SHOWING,
            Reply::Leave { controlling: true } => b"1",
            Reply::Leave { controlling: false } => b"0",
        };
        let _ = std::fs::write(reply(&self.dir), text);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segunda_copia_pede_a_vez() {
        let d = crate::autostart::test_dir("unica");
        std::fs::write(reply(&d), "1").unwrap(); // resto antigo
        let Claim::Open { only, reconnect } = claim(&d, true).unwrap() else {
            panic!("ninguém estava aberto")
        };
        assert!(!reconnect);
        assert!(
            matches!(claim(&d, true).unwrap(), Claim::AlreadyOpen),
            "o início do sistema não toma a vez"
        );
        assert!(!request(&d).exists(), "nem pede");
        // A primeira responde e só depois solta a trava, como ao fechar o programa.
        let first = std::thread::spawn(move || {
            only.wait_turn(&|| Reply::Show);
            only.wait_turn(&|| Reply::Leave { controlling: true });
            std::thread::sleep(Duration::from_millis(400));
            drop(only);
        });
        assert!(
            matches!(claim(&d, false).unwrap(), Claim::AlreadyOpen),
            "a que estava na bandeja mostra a janela"
        );
        assert!(!reply(&d).exists());
        let t = Instant::now();
        let Claim::Open { reconnect, .. } = claim(&d, false).unwrap() else {
            panic!("devia assumir")
        };
        assert!(reconnect, "continua controlando as luzes");
        assert!(
            t.elapsed() >= Duration::from_millis(400),
            "esperou a primeira sair"
        );
        first.join().unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }
}
