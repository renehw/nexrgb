# Technical notes

How NexRGB works inside, and the values we chose. The main numbers are also in `mechanics.json`.

Names in quotes are shown as they appear in the program, whose interface is in Brazilian Portuguese.

## Starting with the computer

- The option is **off** by default: only the user turns it on. Turning it off deletes the entry.
- Linux: `nexrgb.desktop`, in the user's autostart folder, with the path in quotes and the `--inicio`
  argument. Windows: the user's "Run" list. macOS: a LaunchAgent.
- The state shown comes from the system, so turning it off in the system settings also applies here.
- Turning the option on also checks "Conectar sozinho" (connect automatically); otherwise the program would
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

## Chosen values

Chosen by us: frames per second (30, from 10 to 60), the 17 effects and their formulas, the 320 × 180 map, the
10 sound bands from 55 to 8000 Hz and the waiting times.
