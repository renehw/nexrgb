//! Abrir junto com o computador.
//!
//! Linux: um arquivo na pasta de início automático. Windows: a lista "Run" da pessoa no
//! registro. macOS: um LaunchAgent. O que está guardado no sistema é a verdade: se a pessoa
//! desligar nas configurações do sistema, o programa mostra desligado. Só mexe na entrada do
//! NexRGB, nunca na de outros programas.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
pub use linux::{heal, is_on, rivals, set};
#[cfg(not(target_os = "linux"))]
pub use others::{heal, is_on, rivals, set};

/// Argumento que marca uma abertura feita pelo sistema, não pela pessoa.
pub const LOGIN_ARG: &str = "--inicio";

pub fn dir() -> Option<PathBuf> {
    crate::model::config_dir().map(|d| d.join("autostart"))
}

/// O programa que está rodando agora.
pub fn this_program() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if cfg!(target_os = "linux")
        && let Some(image) = appimage(
            &exe,
            std::env::var_os("APPDIR"),
            std::env::var_os("APPIMAGE"),
        )
    {
        return Ok(image);
    }
    // O Linux marca assim um programa que foi atualizado enquanto estava aberto.
    if !exe.exists()
        && let Some(clean) = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)"))
        && Path::new(clean).exists()
    {
        return Ok(clean.into());
    }
    Ok(exe)
}

/// Um AppImage roda de uma pasta temporária, que some ao fechar: o que vale guardar é o arquivo dele.
/// As variáveis podem ser de outro AppImage que abriu o NexRGB, por isso a conferência da pasta.
fn appimage(exe: &Path, dir: Option<OsString>, image: Option<OsString>) -> Option<PathBuf> {
    let dir = dir.filter(|d| !d.is_empty())?;
    exe.starts_with(dir)
        .then_some(image?)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    pub const FILE: &str = "nexrgb.desktop";
    /// Guarda o caminho sem as regras de aspas da linha Exec, para conferir se ainda existe.
    const PATH_KEY: &str = "X-NexRGB-Programa=";

    pub fn entry(exe: &Path) -> Result<String, String> {
        let path = exe
            .to_str()
            .filter(|p| !p.contains(['\n', '\r']))
            .ok_or("o caminho do programa tem caracteres inválidos")?;
        let mut quoted = String::new();
        for c in path.chars() {
            match c {
                '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
                '%' => quoted.push_str("%%"),
                c => quoted.push(c),
            }
        }
        // Duas camadas: as aspas do Exec e, por fora, as barras do próprio arquivo.
        let (quoted, plain) = (quoted.replace('\\', "\\\\"), path.replace('\\', "\\\\"));
        Ok(format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Version=1.0\n\
             Name=NexRGB\n\
             Comment=Controle das luzes do PC\n\
             Exec=\"{quoted}\" {LOGIN_ARG}\n\
             Terminal=false\n\
             Categories=Utility;\n\
             X-GNOME-Autostart-enabled=true\n\
             {PATH_KEY}{plain}\n"
        ))
    }

    fn active(text: &str) -> bool {
        !text
            .lines()
            .map(|l| l.replace(' ', "").to_lowercase())
            .any(|l| l == "hidden=true" || l == "x-gnome-autostart-enabled=false")
    }

    pub fn is_on(dir: &Path) -> bool {
        std::fs::read_to_string(dir.join(FILE)).is_ok_and(|t| active(&t))
    }

    pub fn set(dir: &Path, exe: &Path, on: bool) -> Result<(), String> {
        let file = dir.join(FILE);
        if !on {
            return match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let text = entry(exe)?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!("{FILE}.novo"));
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &file).map_err(|e| e.to_string())
    }

    /// Se o programa mudou de lugar e o caminho guardado não existe mais, aponta para este.
    pub fn heal(dir: &Path, exe: &Path) -> Result<(), String> {
        let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
            return Ok(());
        };
        let saved = text
            .lines()
            .find_map(|l| l.strip_prefix(PATH_KEY))
            .map(|p| p.replace("\\\\", "\\"));
        if active(&text) && saved.is_some_and(|p| !Path::new(&p).exists()) {
            return set(dir, exe, true);
        }
        Ok(())
    }

    /// O programa (não a pasta dele) tem "rgb" no nome, como quase todos os de luzes?
    fn runs_rgb(exec: &str) -> bool {
        let base = |p: &str| p.rsplit('/').next().unwrap_or("").contains("rgb");
        match exec.strip_prefix('"').and_then(|e| e.split_once('"')) {
            Some((program, args)) => base(program) || args.split_whitespace().any(base),
            None => exec.split_whitespace().any(base),
        }
    }

    /// Outros programas de luzes que também abrem sozinhos e disputariam os aparelhos.
    pub fn rivals(dir: &Path) -> Vec<String> {
        let mut found: Vec<String> = vec![];
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "desktop")
                || path.file_name().is_some_and(|n| n == FILE)
            {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let key = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("");
            let exec = key("Exec=").to_lowercase();
            // Como servidor, o OpenRGB aceita a conexão do NexRGB e não atrapalha.
            if !runs_rgb(&exec) || exec.contains("openrgb") && exec.contains("--server") {
                continue;
            }
            let name = Some(key("Name="))
                .filter(|n| !n.is_empty())
                .or(path.file_stem().and_then(|s| s.to_str()))
                .unwrap_or("outro programa");
            if active(&text) && !found.iter().any(|f| f == name) {
                found.push(name.into());
            }
        }
        found.sort();
        found
    }
}

#[cfg(not(target_os = "linux"))]
mod others {
    use super::*;
    use auto_launch::{AutoLaunch, AutoLaunchBuilder, MacOSLaunchMode, WindowsEnableMode};

    fn item(exe: &Path) -> Result<AutoLaunch, String> {
        AutoLaunchBuilder::new()
            .set_app_name("NexRGB")
            .set_app_path(
                exe.to_str()
                    .ok_or("o caminho do programa tem caracteres inválidos")?,
            )
            .set_args(&[LOGIN_ARG])
            .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
            .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
            .build()
            .map_err(|e| e.to_string())
    }

    pub fn is_on(_: &Path) -> bool {
        this_program()
            .and_then(|exe| item(&exe)?.is_enabled().map_err(|e| e.to_string()))
            .unwrap_or(false)
    }

    pub fn set(_: &Path, exe: &Path, on: bool) -> Result<(), String> {
        let item = item(exe)?;
        if on { item.enable() } else { item.disable() }.map_err(|e| e.to_string())
    }

    /// Mantém o início apontando para a cópia em uso, se a pessoa o deixou ligado.
    pub fn heal(dir: &Path, exe: &Path) -> Result<(), String> {
        if is_on(dir) {
            set(dir, exe, true)
        } else {
            Ok(())
        }
    }

    /// Aqui o aviso vem só na hora de conectar, quando o outro programa está aberto.
    pub fn rivals(_: &Path) -> Vec<String> {
        vec![]
    }
}

/// Pasta vazia e só deste teste.
#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nexrgb-teste-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Mexe no início automático de verdade, então só roda a pedido, em um Windows ou Mac de teste.
#[cfg(all(test, not(target_os = "linux")))]
#[test]
#[ignore]
fn inicio_do_windows_e_do_mac() {
    let (d, exe) = (dir().unwrap(), this_program().unwrap());
    assert!(!is_on(&d), "já está ligado: não é um sistema de teste");
    set(&d, &exe, true).unwrap();
    assert!(is_on(&d));
    heal(&d, &exe).unwrap();
    assert!(is_on(&d));
    #[cfg(windows)]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let out = std::process::Command::new("reg")
            .args(["query", key, "/v", "NexRGB"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        println!("{}", text.trim());
        assert!(text.contains(LOGIN_ARG) && text.contains(exe.to_str().unwrap()));
    }
    set(&d, &exe, false).unwrap();
    assert!(!is_on(&d));
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::linux::*;
    use super::*;

    #[test]
    fn liga_desliga_e_respeita_o_sistema() {
        let root = test_dir("liga");
        let d = root.join("autostart"); // ainda não existe
        let exe = Path::new("/casa/Craft Anything/nexrgb");
        assert!(!is_on(&d));
        set(&d, exe, false).unwrap();
        set(&d, exe, true).unwrap();
        assert!(is_on(&d));
        let text = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(
            text.contains("\nExec=\"/casa/Craft Anything/nexrgb\" --inicio\n"),
            "{text}"
        );
        std::fs::write(d.join(FILE), format!("{text}Hidden=true\n")).unwrap();
        assert!(!is_on(&d), "desligado nas configurações do sistema");
        set(&d, exe, true).unwrap();
        assert!(is_on(&d));
        set(&d, exe, false).unwrap();
        assert!(!is_on(&d) && !d.join(FILE).exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn appimage_guarda_o_arquivo_e_nao_a_pasta_temporaria() {
        let exe = Path::new("/tmp/.mount_NexX/usr/bin/nexrgb");
        let var = |s: &str| Some(OsString::from(s));
        let file = || var("/casa/NexRGB.AppImage");
        assert_eq!(
            appimage(exe, var("/tmp/.mount_NexX"), file()),
            Some("/casa/NexRGB.AppImage".into())
        );
        assert_eq!(
            appimage(exe, var("/tmp/.mount_Outro"), file()),
            None,
            "outro AppImage abriu o NexRGB"
        );
        assert_eq!(appimage(exe, var(""), file()), None);
        assert_eq!(appimage(exe, None, None), None);
    }

    #[test]
    fn caminho_com_simbolos() {
        let t = entry(Path::new(r#"/a b/c"d$e%f\g"#)).unwrap();
        assert!(
            t.contains(r#"Exec="/a b/c\\"d\\$e%%f\\\\g" --inicio"#),
            "{t}"
        );
        assert!(entry(Path::new("/a\nExec=mal")).is_err());
    }

    /// Grava a entrada de um programa, para conferir com as ferramentas do próprio sistema.
    #[test]
    #[ignore]
    fn entrada_para_o_sistema() {
        let var =
            |n: &str| PathBuf::from(std::env::var_os(n).unwrap_or_else(|| panic!("defina {n}")));
        set(
            &var("NEXRGB_TESTE_PASTA"),
            &var("NEXRGB_TESTE_PROGRAMA"),
            true,
        )
        .unwrap();
    }

    #[test]
    fn conserta_so_quando_o_programa_sumiu() {
        let d = test_dir("conserta");
        let (old, new) = (d.join("velho"), d.join("novo"));
        std::fs::write(&old, "").unwrap();
        heal(&d, &new).unwrap();
        assert!(!is_on(&d), "nunca liga sozinho");
        set(&d, &old, true).unwrap();
        let read = || std::fs::read_to_string(d.join(FILE)).unwrap();
        let before = read();
        heal(&d, &new).unwrap();
        assert_eq!(read(), before);
        std::fs::remove_file(&old).unwrap();
        heal(&d, &new).unwrap();
        assert_eq!(read(), entry(&new).unwrap());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn reconhece_concorrentes_sem_tocar_neles() {
        let d = test_dir("concorrentes");
        let put = |n: &str, t: &str| std::fs::write(d.join(n), t).unwrap();
        put(
            "a.desktop",
            "[Desktop Entry]\nName=Outro RGB\nExec=/opt/outro/OutroRgb --silent\n",
        );
        put(
            "b.desktop",
            "[Desktop Entry]\nName=Outro RGB\nExec=\"/opt/com espaço/outrorgb\" %U\n",
        );
        put("c.desktop", "[Desktop Entry]\nExec=openrgb --server\n");
        put(
            "d.desktop",
            "[Desktop Entry]\nExec=openrgb --startminimized\nHidden=true\n",
        );
        put(
            "e.desktop",
            "[Desktop Entry]\nExec=\"/casa/projetos rgb/editor\" --novo\n",
        );
        assert_eq!(rivals(&d), ["Outro RGB"]);
        std::fs::remove_dir_all(d).unwrap();
    }
}
