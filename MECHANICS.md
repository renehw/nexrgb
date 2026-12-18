# Technical notes

How NexRGB works inside, and the values we chose. The main numbers are also in `mechanics.json`.

Names in quotes are shown as they appear in the English interface (see "Languages" at the end).

## Starting with the computer

- The option is **off** by default: only the user turns it on. Turning it off deletes the entry.
- Linux: `nexrgb.desktop`, in the user's autostart folder, with the path in quotes and the `--inicio`
  argument. Windows: the user's "Run" list. macOS: a LaunchAgent.
- The state shown comes from the system, so turning it off in the system settings also applies here.
- Turning the option on also checks "Connect automatically"; otherwise the program would
  open without lighting anything.
- With `--inicio`, the program goes straight to the tray (this can be unchecked). If there is no tray within
  15 s, or if the tray option is off, the window opens minimized.
- If another lighting program also starts with the computer, the screen shows a warning. It is recognized by
  having "rgb" in its name. NexRGB does not touch its file.

## Background

- Closing with the X leaves the program in the tray (the default; it can be turned off). The lights do not
  depend on the window: they run in a separate part of the program.
- On Windows and macOS the window is hidden. On Linux it closes and a new one is created when you return,
  because on Wayland a program cannot hide its own window.
- Without a working tray, closing with the X quits the program, so it is not left running and unreachable.
- Only one copy runs at a time. Opening it again while the first is in the tray brings its window back; if the
  window is visible, the old copy gives the lights back and closes, and the new one takes over. An automatic
  start never takes over.

## Sensors

Read by a bundled package (`sysinfo`) every 0.7 s, with a smoothing factor of 0.6 per processor usage reading.

| System | Processor usage | Temperature |
|---|---|---|
| Linux | yes | yes (tested: k10temp) |
| macOS | yes (not tested on a Mac) | chip sensors (not tested on a Mac) |
| Windows | yes (not seen on a real Windows PC) | only the general thermal zone; it usually requires administrator rights and is missing on many PCs |

What was tested: on Linux, everything. The Windows version ran on Wine (screens, tests, starting with the
system, one copy at a time), but Wine provides neither the processor usage counter nor the temperature, so
those readings and the sound were not seen on a real Windows PC. The macOS version was built and opened on
GitHub Macs (Apple and Intel chips), but the sensors, sound and lights were not checked on them. Sound uses
`cpal` on these two systems and `parec` on Linux.

The lights depend on OpenRGB on all three systems. It is looked for first inside the NexRGB package, then in
the programs folder (Windows and macOS) and in the PATH.

Without a temperature reading, the effect uses `35 + 50 × usage` °C, the same 35 to 85 °C range as its colors.

## Languages

- The interface exists in English, Brazilian Portuguese and Spanish. At startup the language is the system's: its
  preferred languages are read in order and the first one that is Portuguese, Spanish or English wins; if none
  is, the interface is in English. Only the language part of a tag counts (`pt*`, `es*`, `en*`, so `est` is not
  Spanish), and `C` and `POSIX` mean English, so they stop the search too.
- The choice is in Settings, in the "Language / Idioma" section, the first one. It applies at once to the whole
  window, to the tray menu and to an error already on screen; the first option, "System language", goes back to
  following the system.
- It is saved in `projeto.json` as `language` (`en`, `pt` or `es`). When there is no `language`, the system's is
  used. An unknown or malformed value counts as absent and does not stop the rest of the file from loading.
- What is saved never depends on the language: effect ids, device keys (built from the name the hardware
  reports) and the screen names of `--tela` (`mapa`, `efeitos`, ...) are the same in all of them, so changing
  language loses no scene or setting.
- The Windows installer, the macOS sound permission text and the Linux menu entry description also exist in the
  three languages, but they follow the system, not this setting. The Windows and macOS ones were not tested on
  those systems.

To add a text, write it in all three languages where it is used, with the helpers of `src/i18n.rs`:
`Text::new(en, pt, es)` for constant tables, `tr(en, pt, es)` for plain strings and `trf!(en, pt, es, args)` for
formatted ones. Each takes the three versions as required arguments, so a missing translation does not compile.
When a text quotes a label (such as "Connect to the lights"), it uses the shared constant in `src/i18n.rs` so the
two stay in step (a few Portuguese texts shorten the quoted label by hand instead, such as "Conectar" and
"Conectar sozinho", so they must be checked too). An error that is kept and shown later (OpenRGB, the permission,
the automatic start) is a `Message`: build it from a `Text`, or write `Message::System(..)` for the system's own
error, never from `tr` or `trf!`, so it is written in the language current when it is shown, not when it happened.

Adding a language means: a new variant in `Lang`, in `Lang::ALL`, in `name()` and in `from_tag()`; a new field in
`Text` and in `in_lang()`, a new parameter in `tr` and a new arm in `trf!`. After that, the compiler points to
every text that still lacks the new version. The few `match`es on the current language in `src/ui.rs` (the plural
of "devices", "painted") and `leds()` in `src/i18n.rs` (it compares with Spanish) must be checked by hand, because
the compiler will not flag them. The `Comment[...]` lines in `src/autostart.rs`, the installer (`[Languages]` in
`packaging/windows/nexrgb.iss`), the macOS `*.lproj` folders with `CFBundleLocalizations` in `Info.plist`, and the
`Comment[...]` line of `packaging/linux/nexrgb.desktop` are separate and the compiler does not report them.

On Linux the `LANGUAGE` variable is read before the locale, so it wins even when the locale is `C`.

## Chosen values

Chosen by us: frames per second (30, from 10 to 60), the 17 effects and their formulas, the 320 × 180 map, the
10 sound bands from 55 to 8000 Hz and the waiting times.
