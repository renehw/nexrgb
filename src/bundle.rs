//! O OpenRGB que vem dentro do pacote do NexRGB e, no Linux, a permissão para ele alcançar as luzes.

use std::path::PathBuf;

/// Onde cada pacote guarda o OpenRGB, a partir da pasta do programa.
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

pub fn openrgb() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let here = exe.parent()?;
    PLACES.iter().map(|p| here.join(p)).find(|p| p.is_file())
}

/// Variáveis que o AppImage do NexRGB cria e que não dizem respeito ao OpenRGB.
pub const APPIMAGE_VARS: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

#[cfg(target_os = "linux")]
pub use linux::{allow, needs_permission};

#[cfg(target_os = "linux")]
mod linux {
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

    /// O mesmo que os pacotes oficiais do OpenRGB instalam: as regras e o módulo das memórias.
    /// As regras chegam pela entrada padrão: o administrador não enxerga dentro de um AppImage montado.
    const INSTALL: &str = "set -e
mkdir -p /etc/udev/rules.d /etc/modules-load.d
cat > /etc/udev/rules.d/60-openrgb.rules
chmod 644 /etc/udev/rules.d/60-openrgb.rules
echo i2c-dev > /etc/modules-load.d/openrgb.conf
modprobe i2c-dev || true
udevadm control --reload-rules
udevadm trigger";

    /// Só vale para o OpenRGB embutido: o instalado pelo sistema já traz as regras.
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

    /// Pede a senha de administrador pela janela do sistema e instala as regras. Bloqueia até a resposta.
    pub fn allow() -> Result<(), String> {
        let mut cmd =
            Command::new(super::openrgb().ok_or("o OpenRGB embutido não foi encontrado")?);
        super::APPIMAGE_VARS
            .iter()
            .for_each(|v| _ = cmd.env_remove(v));
        let out = cmd
            .arg("--print-udev-rules")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        let rules = rules(&String::from_utf8_lossy(&out.stdout))
            .ok_or("o OpenRGB não informou as regras de acesso")?;
        let mut child = Command::new("pkexec")
            .args(["/bin/sh", "-c", INSTALL])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    "falta o programa pkexec (pacote polkit)".to_string()
                }
                _ => e.to_string(),
            })?;
        // Se a pessoa cancelar, a escrita falha; o que explica o motivo é o código de saída.
        let sent = child
            .stdin
            .take()
            .map(|mut i| i.write_all(rules.as_bytes()));
        match child.wait().map_err(|e| e.to_string())?.code() {
            Some(0) => sent.unwrap_or(Ok(())).map_err(|e| e.to_string()),
            Some(126 | 127) => Err("a autorização foi cancelada ou negada".into()),
            _ => Err("o sistema recusou a instalação das regras".into()),
        }
    }

    /// Só as regras, sem mensagens que o OpenRGB escreva antes delas.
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

    /// Instala de verdade em /etc: só em uma caixa descartável, como administrador.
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
