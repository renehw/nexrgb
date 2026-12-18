//! One copy at a time: two would send different colors to the same LEDs.
//!
//! Opening the program again is not silently ignored: the old copy closes gracefully and the new
//! one takes over. (On Wayland a program cannot bring its own window back to the front.) The
//! copies talk through small files, which work the same on all three systems.

use crate::i18n::tr;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the old copy has to give the lights back and close OpenRGB.
const HANDOVER: Duration = Duration::from_secs(20);

/// While this value exists, this is the only copy.
pub struct Only {
    dir: PathBuf,
    _lock: File,
}

/// Outcome of [`claim`].
///
/// `AlreadyOpen` means another copy stays in charge: the program was opened by the system, or the
/// other copy showed its own window.
pub enum Claim {
    /// May open. `reconnect`: the previous copy was controlling the lights.
    Open {
        only: Only,
        reconnect: bool,
    },
    AlreadyOpen,
}

/// What the open copy does when another one is opened.
#[derive(Clone, Copy, PartialEq)]
pub enum Reply {
    /// It was only in the tray: it shows the window itself.
    Show,
    /// Closes and hands over. `controlling`: it was controlling the lights.
    Leave { controlling: bool },
}

const SHOWING: &[u8] = b"2";

fn request(dir: &Path) -> PathBuf {
    dir.join("nexrgb.pedido")
}

fn reply(dir: &Path) -> PathBuf {
    dir.join("nexrgb.resposta")
}

/// Returns the folder that belongs to this user alone, for the lock and the notes.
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

/// Tries to become the only copy, asking an open one to hand over if there is one.
///
/// `login`: opened by the system; in that case it never takes the place of one that is already
/// open.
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
            return Err(tr(
                "another copy of NexRGB is open and did not respond",
                "outra cópia do NexRGB está aberta e não respondeu",
                "otra copia de NexRGB está abierta y no respondió",
            )
            .into());
        }
        if !asked {
            let _ = std::fs::remove_file(reply(dir));
            std::fs::write(request(dir), "").map_err(err)?;
            asked = true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Without a request, a reply found here is left over from another time.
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
    /// Waits for another copy to be opened. `answer` decides on the spot; `act` carries out what
    /// was answered.
    pub fn listen(
        self,
        answer: impl Fn() -> Reply + Send + 'static,
        act: impl Fn(Reply) + Send + 'static,
    ) {
        std::thread::spawn(move || {
            // `self` stays alive here: the lock is only released when the program ends.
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
        std::fs::write(reply(&d), "1").unwrap(); // old leftover
        let Claim::Open { only, reconnect } = claim(&d, true).unwrap() else {
            panic!("ninguém estava aberto")
        };
        assert!(!reconnect);
        assert!(
            matches!(claim(&d, true).unwrap(), Claim::AlreadyOpen),
            "o início do sistema não toma a vez"
        );
        assert!(!request(&d).exists(), "nem pede");
        // The first one answers and only then releases the lock, as when closing the program.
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
