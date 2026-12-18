//! Launching the program together with the computer.
//!
//! Linux: a file in the autostart folder. Windows: the user's `Run` list in the registry.
//! macOS: a LaunchAgent. What is stored in the system is the source of truth: if the user turns
//! it off in the system settings, the program shows it as off. It only touches NexRGB's own
//! entry, never the entries of other programs.

use crate::i18n::{Message, Text};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
pub use linux::{heal, is_on, rivals, set};
#[cfg(not(target_os = "linux"))]
pub use others::{heal, is_on, rivals, set};

/// Argument that marks a launch made by the system rather than by the user.
pub const LOGIN_ARG: &str = "--inicio";

/// The error for a program path that cannot be written into the entry.
const BAD_PATH: Text = Text::new(
    "the program's path has invalid characters",
    "o caminho do programa tem caracteres inválidos",
    "la ruta del programa tiene caracteres no válidos",
);

/// Returns the folder that holds the login entry, or `None` when the system has no
/// configuration folder.
pub fn dir() -> Option<PathBuf> {
    crate::model::config_dir().map(|d| d.join("autostart"))
}

/// Returns the path of the program that is running now.
///
/// Inside an AppImage this is the path of the `.AppImage` file, not of the temporary mount. A
/// program that was updated while it was running is reported at its original path.
pub fn this_program() -> Result<PathBuf, Message> {
    let exe = std::env::current_exe()?;
    if cfg!(target_os = "linux")
        && let Some(image) = appimage(
            &exe,
            std::env::var_os("APPDIR"),
            std::env::var_os("APPIMAGE"),
        )
    {
        return Ok(image);
    }
    // Linux appends ` (deleted)` to the path of a program that was updated while it was open.
    if !exe.exists()
        && let Some(clean) = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)"))
        && Path::new(clean).exists()
    {
        return Ok(clean.into());
    }
    Ok(exe)
}

/// Returns the AppImage file to remember instead of the running executable.
///
/// An AppImage runs from a temporary folder that disappears when it closes, so what is worth
/// saving is the `.AppImage` file itself. The variables may belong to another AppImage that
/// launched NexRGB, hence the check that `exe` is inside `dir`. Returns `None` when it is not,
/// or when the image path is not absolute.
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
    use crate::i18n::tr;

    pub const FILE: &str = "nexrgb.desktop";
    /// Key that stores the path without the quoting rules of the `Exec` line, to check later
    /// that it still exists.
    const PATH_KEY: &str = "X-NexRGB-Programa=";

    pub fn entry(exe: &Path) -> Result<String, Message> {
        let path = exe
            .to_str()
            .filter(|p| !p.contains(['\n', '\r']))
            .ok_or(BAD_PATH)?;
        let mut quoted = String::new();
        for c in path.chars() {
            match c {
                '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
                '%' => quoted.push_str("%%"),
                c => quoted.push(c),
            }
        }
        // Two layers: the quoting of `Exec` and, outside it, the backslashes of the file itself.
        let (quoted, plain) = (quoted.replace('\\', "\\\\"), path.replace('\\', "\\\\"));
        Ok(format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Version=1.0\n\
             Name=NexRGB\n\
             Comment=Control your PC's lights\n\
             Comment[pt]=Controle das luzes do PC\n\
             Comment[es]=Control de las luces del PC\n\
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

    /// Whether the entry exists and the system has not disabled it (`Hidden=true` or
    /// `X-GNOME-Autostart-enabled=false`).
    pub fn is_on(dir: &Path) -> bool {
        std::fs::read_to_string(dir.join(FILE)).is_ok_and(|t| active(&t))
    }

    /// Turns the entry on, writing it through a temporary file, or off by removing it. A missing
    /// file is not an error when turning it off.
    pub fn set(dir: &Path, exe: &Path, on: bool) -> Result<(), Message> {
        let file = dir.join(FILE);
        if !on {
            return match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            };
        }
        let text = entry(exe)?;
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.novo"));
        std::fs::write(&tmp, text)?;
        Ok(std::fs::rename(&tmp, &file)?)
    }

    /// Points the entry at `exe` if the program moved and the saved path no longer exists.
    ///
    /// An entry the user has disabled is left alone.
    pub fn heal(dir: &Path, exe: &Path) -> Result<(), Message> {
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

    /// Returns whether the program (not its folder) has "rgb" in its name, as almost all lighting
    /// programs do.
    fn runs_rgb(exec: &str) -> bool {
        let base = |p: &str| p.rsplit('/').next().unwrap_or("").contains("rgb");
        match exec.strip_prefix('"').and_then(|e| e.split_once('"')) {
            Some((program, args)) => base(program) || args.split_whitespace().any(base),
            None => exec.split_whitespace().any(base),
        }
    }

    /// Lists other lighting programs that also start on their own and would compete for the
    /// devices.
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
            // As a server, OpenRGB accepts NexRGB's connection and does not get in the way.
            if !runs_rgb(&exec) || exec.contains("openrgb") && exec.contains("--server") {
                continue;
            }
            let name = Some(key("Name="))
                .filter(|n| !n.is_empty())
                .or(path.file_stem().and_then(|s| s.to_str()))
                .unwrap_or_else(|| tr("Another program", "outro programa", "Otro programa"));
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

    /// Wraps an error of the system's autostart list, whose text is not ours to translate.
    fn system(e: auto_launch::Error) -> Message {
        Message::System(e.to_string())
    }

    fn item(exe: &Path) -> Result<AutoLaunch, Message> {
        AutoLaunchBuilder::new()
            .set_app_name("NexRGB")
            .set_app_path(exe.to_str().ok_or(BAD_PATH)?)
            .set_args(&[LOGIN_ARG])
            .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
            .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
            .build()
            .map_err(system)
    }

    pub fn is_on(_: &Path) -> bool {
        this_program()
            .and_then(|exe| item(&exe)?.is_enabled().map_err(system))
            .unwrap_or(false)
    }

    pub fn set(_: &Path, exe: &Path, on: bool) -> Result<(), Message> {
        let item = item(exe)?;
        if on { item.enable() } else { item.disable() }.map_err(system)
    }

    /// Keeps the login entry pointing at the copy in use, if the user left it on.
    pub fn heal(dir: &Path, exe: &Path) -> Result<(), Message> {
        if is_on(dir) {
            set(dir, exe, true)
        } else {
            Ok(())
        }
    }

    /// Always empty here: the warning only comes when connecting, once the other program is open.
    pub fn rivals(_: &Path) -> Vec<String> {
        vec![]
    }
}

/// Returns an empty folder that belongs to this test alone.
#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nexrgb-teste-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Touches the real login entry, so it only runs on request, on a test Windows or Mac.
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
        let d = root.join("autostart"); // does not exist yet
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

    /// The entry is the same whatever language the program is in: the file carries all three.
    #[test]
    fn entrada_tem_o_comentario_nos_tres_idiomas() {
        use crate::i18n::{Lang, set};
        let exe = Path::new("/a/nexrgb");
        set(Some(Lang::Pt));
        let pt = entry(exe).unwrap();
        set(Some(Lang::En));
        let en = entry(exe).unwrap();
        assert_eq!(pt, en);
        for line in [
            "\nComment=Control your PC's lights\n",
            "\nComment[pt]=Controle das luzes do PC\n",
            "\nComment[es]=Control de las luces del PC\n",
        ] {
            assert!(en.contains(line), "{en}");
        }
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

    /// Writes a program's entry, to check it with the system's own tools.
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
