# NexRGB

A program to control the LEDs in your PC: motherboard, memory, keyboard, strips and fans.
Written in Rust, with no account, no internet connection and no data collection.

The interface comes in English, Brazilian Portuguese and Spanish. It starts in the first of the system's preferred
languages that it has (English if none is Portuguese or Spanish) and you can change it in Settings, in the
"Language / Idioma" section at the top. The change applies at once, tray menu included. This document quotes button and
screen names as they appear in the English interface.

## What it does

- **Map:** place each device where it really sits, and the effect flows across all of them together.
- **Effects:** 17 effects, all unlocked. Some react to sound, processor usage and processor temperature.
- **Devices:** brightness, effect, color and number of LEDs for each one.
- **Paint LEDs:** a fixed color for each LED or key.
- **Scenes:** save a look and return to it with one click.
- **Background:** when closed with the X, it stays in the system tray with the lights on. You can turn this off in
  Settings; to quit for good, use Quit in the icon's menu.
- **Settings:** language, start with the computer, connect automatically, frames per second and sensors.

## Install

NexRGB uses [OpenRGB](https://openrgb.org) to talk to the lights. **It is already included in all three
packages**: there is nothing to install separately.

| System | File | Requires |
|---|---|---|
| Linux | `NexRGB-<version>-linux-x86_64.AppImage` | Ubuntu 24.04, Debian 13, Fedora 40 or newer (glibc 2.39) |
| Windows | `NexRGB-<version>-windows-x64.exe` (installer) | Windows 10 (1809) or newer, 64-bit |
| macOS | `NexRGB-<version>-macos-arm64.dmg` (Apple chips) or `-intel.dmg` | macOS 15 or newer |

Before opening it, **close other lighting programs** and turn off their automatic startup. Two programs
running at once fight over the LEDs. Then click **Connect to the lights**.

### Linux

1. Make the file executable (Properties > Permissions, or `chmod +x NexRGB-*.AppImage`) and open it.
2. If **Allow access** appears, click it and enter the administrator password. This happens
   only once: it installs the OpenRGB rules in `/etc/udev/rules.d/60-openrgb.rules` and loads the `i2c-dev`
   module, used by memory sticks. If a device is still missing, restart the computer.

### Windows

- The installer is not digitally signed. If SmartScreen warns you, click "More info" and then "Run anyway".
- **RAM and some motherboards** only show up with [PawnIO](https://pawnio.eu) installed and NexRGB opened as
  administrator. Keyboards, mice, strips and USB controllers do not need this.

### macOS

The program is not signed with an Apple account, so macOS blocks it the first time. Drag NexRGB to
Applications, try to open it, then go to System Settings > Privacy & Security > "Open Anyway". If it opens
but does not connect, run this in Terminal:

```sh
xattr -dr com.apple.quarantine /Applications/NexRGB.app
```

## Status on each system

| | Linux | Windows | macOS |
|---|---|---|---|
| Package | tested on CachyOS (KDE, Wayland) and in an Ubuntu 24.04 container | installs and opens on a GitHub machine (Windows Server 2025) | built and opened on GitHub Macs (Apple chip and Intel); installing from the .dmg was not tested |
| Bundled OpenRGB | tested with real LEDs | opens; connecting to LEDs was not tested | not confirmed |
| Processor usage | tested | not confirmed on a real Windows PC | not confirmed |
| System tray | tested | not confirmed | not confirmed |
| Temperature | tested | missing on many PCs; sometimes requires running as administrator | not confirmed |
| Sound effects | uses the `parec` command | not confirmed | not confirmed |

Sending colors to real LEDs was confirmed only on Linux. Without a temperature reading, the Temperature
effect follows processor usage.

The Windows installer, the sound permission text on macOS and the menu entry description on Linux also exist in
the three languages, following the system's language rather than the setting inside the program. The Windows and
macOS parts were not tested on those systems.

## Building the packages

### All three at once, on GitHub

The file `.github/workflows/pacotes.yml` builds everything on GitHub machines, with no need for a Mac or a
Windows PC. The repository must have **this folder** (the one with `Cargo.toml`) as its root.

- **To test:** Actions tab > Pacotes > Run workflow. The files are at the bottom of the run's page.
- **To release:** Actions tab > Lançar versão (release a version) > Run workflow, and choose which part of the
  version goes up (`patch`, `minor` or `major`). It updates `Cargo.toml` and `Cargo.lock` on `main`, pushes the
  tag and starts Pacotes on it. This creates a draft release with the four packages and the OpenRGB source code,
  which only becomes public when you publish it.
- **To release by hand:** set `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock` and push both.
  Then push the tag with the same number (for example, `git tag v1.2.3 && git push origin v1.2.3`).

### One at a time, on your computer

Each package is built on its own system and goes to `dist/`:

| System | Command | Requires |
|---|---|---|
| Linux | `packaging/linux/appimage.sh` | only Docker |
| Windows | `powershell -ExecutionPolicy Bypass -File packaging\windows\instalador.ps1` | Rust, Visual Studio Build Tools (C++) and [Inno Setup 6](https://jrsoftware.org/isdl.php) |
| macOS | `packaging/macos/dmg.sh` | Rust and `xcode-select --install` |

`packaging/linux/testar.sh` tests the AppImage in an isolated container, with simulated devices.

To change the OpenRGB version, update the address, tag, commit and SHA-256 hashes in `packaging/versoes.env`
and the version mentioned in `packaging/licencas/README.txt`. Its license (GPL) requires pointing to the exact
source code.

## Building only the program

This is meant for development. OpenRGB is **not** included this way: install it through your system or from
[openrgb.org](https://openrgb.org).

You need **Rust 1.96 or newer** ([rustup.rs](https://rustup.rs)) and an internet connection the first time, to
download the dependencies. The sensor reader is included: there is nothing to install separately for it.

| System | Also install |
|---|---|
| Linux | a C compiler (`gcc` or `clang`); for the sound effects, `parec` (package `libpulse` or `pulseaudio-utils`) |
| Windows | "Desktop development with C++", from the Visual Studio Build Tools |
| macOS | the command line tools: `xcode-select --install` |

Open a terminal in this folder, the one containing `Cargo.toml`, and run:

```sh
cargo build --release
```

The finished program is at:

- Linux and macOS: `target/release/nexrgb`
- Windows: `target\release\nexrgb.exe`

To build and open it in one step:

```sh
cargo run --release
```

## Tests

```sh
cargo test
```

Some tests show up as ignored on purpose: they require an isolated OpenRGB or change the system's automatic
startup. Do not run them on your everyday PC.

## Command-line options

| Option | Purpose |
|---|---|
| `--tela <name>` | opens on a given screen: `mapa` (map), `efeitos` (effects), `aparelhos` (devices), `pintar` (paint), `cenas` (scenes) or `ajustes` (settings); these names are the same in every language |
| `--porta <number>` | uses an OpenRGB already listening on another port (the default is 6742) |
| `--screenshot <file.png>` | saves a picture of the window and closes, without touching the lights; the sensor numbers are examples |
| `--inicio` | used by the system when the computer starts |

## Where your settings are stored

- Linux: `~/.config/nexrgb/projeto.json`
- Windows: `%APPDATA%\nexrgb\projeto.json`
- macOS: `~/Library/Application Support/nexrgb/projeto.json`

It also keeps your language choice (`language`: `en`, `pt` or `es`; when absent, the system's language is used).
To take your scenes and settings to another installation, copy this file while NexRGB is closed.

## Common problems

- **"Another lights program is open":** close the other program and click Connect to the lights.
- **"OpenRGB is already open but not accepting connections":** close OpenRGB; NexRGB opens it the right way.
- **Part of a strip or fan stays dark:** in Devices, increase "Connected LEDs".
- **It no longer starts with the computer:** if you moved or deleted the program, open it once from its new
  location. If that is not enough, uncheck and check the option again in Settings.
- **The lights stop when the window closes:** in Settings, check "When closing the window with the X, keep
  running in the system tray". On GNOME, the tray only exists with
  the AppIndicator extension; without it, closing the window quits the program.
- **I closed the window and the program disappeared:** it is in the tray, near the clock. On Windows 11, it may
  be behind the "^" arrow. Opening NexRGB again also brings the window back.

The operating rules and chosen values are in `MECHANICS.md`.
