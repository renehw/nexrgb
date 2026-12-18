//! The OpenRGB that ships inside the NexRGB package and, on Linux, the permission for it to reach
//! the lights.

use std::path::PathBuf;

/// Where each package keeps OpenRGB, relative to the program's folder.
#[cfg(target_os = "linux")]
const PLACES: &[&str] = &["../lib/nexrgb/openrgb/bin/OpenRGB"];
#[cfg(windows)]
const PLACES: &[&str] = &["OpenRGB/OpenRGB.exe", "OpenRGB.exe"];
#[cfg(target_os = "macos")]
const PLACES: &[&str] = &[
    "../Helpers/OpenRGB.app/Contents/MacOS/OpenRGB",
    "OpenRGB.app/Contents/MacOS/OpenRGB",
    "OpenRGB/OpenRGB.app/Contents/MacOS/OpenRGB",
];

/// Returns the path of the OpenRGB bundled with this package, if there is one.
pub fn openrgb() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let here = exe.parent()?;
    PLACES.iter().map(|p| here.join(p)).find(|p| p.is_file())
}

/// Variables that the NexRGB AppImage creates and that have nothing to do with OpenRGB.
pub const APPIMAGE_VARS: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

#[cfg(target_os = "linux")]
pub use linux::{allow, needs_permission};

#[cfg(target_os = "linux")]
mod linux {
    use crate::i18n::{Message, Text};
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    const FOLDERS: [&str; 5] = [
        "/etc/udev/rules.d",
        "/run/udev/rules.d",
        "/usr/local/lib/udev/rules.d",
        "/usr/lib/udev/rules.d",
        "/lib/udev/rules.d",
    ];

    /// The same as the official OpenRGB packages install: the rules and the module for the memory
    /// sticks. The rules arrive through standard input: the administrator cannot see inside a
    /// mounted AppImage.
    const INSTALL: &str = "set -e
mkdir -p /etc/udev/rules.d /etc/modules-load.d
cat > /etc/udev/rules.d/60-openrgb.rules
chmod 644 /etc/udev/rules.d/60-openrgb.rules
echo i2c-dev > /etc/modules-load.d/openrgb.conf
modprobe i2c-dev || true
udevadm control --reload-rules
udevadm trigger";

    /// Returns whether the bundled OpenRGB still needs the permission.
    ///
    /// It only matters for the bundled OpenRGB: the one installed by the system already brings the
    /// rules.
    pub fn needs_permission() -> bool {
        super::openrgb().is_some() && !has_rules(&FOLDERS.map(Path::new))
    }

    pub fn has_rules(folders: &[&Path]) -> bool {
        folders
            .iter()
            .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
            .any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.to_lowercase().contains("openrgb") && n.ends_with(".rules"))
            })
    }

    /// Asks for the administrator password through the system's window and installs the rules.
    /// Blocks until the answer.
    pub fn allow() -> Result<(), Message> {
        let mut cmd = Command::new(super::openrgb().ok_or(Text::new(
            "the bundled OpenRGB was not found",
            "o OpenRGB embutido não foi encontrado",
            "no se encontró el OpenRGB incluido",
        ))?);
        super::APPIMAGE_VARS
            .iter()
            .for_each(|v| _ = cmd.env_remove(v));
        let out = cmd
            .arg("--print-udev-rules")
            .stdin(Stdio::null())
            .output()?;
        let rules = rules(&String::from_utf8_lossy(&out.stdout)).ok_or(Text::new(
            "OpenRGB did not provide the access rules",
            "o OpenRGB não informou as regras de acesso",
            "OpenRGB no informó las reglas de acceso",
        ))?;
        let mut child = Command::new("pkexec")
            .args(["/bin/sh", "-c", INSTALL])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Message::from(Text::new(
                    "the pkexec program is missing (polkit package)",
                    "falta o programa pkexec (pacote polkit)",
                    "falta el programa pkexec (paquete polkit)",
                )),
                _ => e.into(),
            })?;
        // If the user cancels, the write fails; what explains the reason is the exit code.
        let sent = child
            .stdin
            .take()
            .map(|mut i| i.write_all(rules.as_bytes()));
        match child.wait()?.code() {
            Some(0) => Ok(sent.unwrap_or(Ok(()))?),
            Some(126 | 127) => Err(Text::new(
                "the authorization was canceled or denied",
                "a autorização foi cancelada ou negada",
                "la autorización fue cancelada o denegada",
            )
            .into()),
            _ => Err(Text::new(
                "the system refused to install the rules",
                "o sistema recusou a instalação das regras",
                "el sistema rechazó la instalación de las reglas",
            )
            .into()),
        }
    }

    /// Returns only the rules, without any messages that OpenRGB writes before them.
    pub fn rules(text: &str) -> Option<String> {
        let start = text.find("#--")?;
        let rules = &text[start..];
        rules
            .contains("TAG+=\"uaccess\"")
            .then(|| rules.to_string())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::linux::*;

    #[test]
    fn encontra_as_regras_do_openrgb() {
        let d = crate::autostart::test_dir("regras");
        let missing = d.join("nao-existe");
        assert!(!has_rules(&[&missing, &d]));
        std::fs::write(d.join("60-openrgb.rules.bak"), "").unwrap();
        std::fs::write(d.join("72-outrorgb.rules"), "").unwrap();
        assert!(!has_rules(&[&d]), "regras de outro programa não servem");
        std::fs::write(d.join("60-openrgb.rules"), "").unwrap();
        assert!(has_rules(&[&missing, &d]));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn so_instala_regras_de_verdade() {
        let good = "#---#\nKERNEL==\"i2c-[0-99]*\", TAG+=\"uaccess\"\n";
        assert_eq!(
            rules(&format!("aviso qualquer\n{good}")).as_deref(),
            Some(good)
        );
        assert_eq!(rules(""), None);
        assert_eq!(rules("#--- erro"), None);
    }

    /// Really installs into `/etc`: only in a disposable sandbox, as administrator.
    #[test]
    #[ignore]
    fn instala_as_regras_na_caixa() {
        if std::env::var_os("NEXRGB_TESTE_CAIXA").is_none() {
            return;
        }
        assert!(needs_permission());
        allow().unwrap();
        assert!(!needs_permission());
    }
}
