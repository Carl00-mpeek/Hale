<p align="center"><b>English</b> · <a href="README.tr.md">Turkish</a></p>

<h1 align="center">Hale</h1>

<p align="center">
  A small ambilight app that carries the colours at the edges of your screen<br>
  to an LED strip behind the monitor. For Windows, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/Carl00-mpeek/Hale/releases/latest"><b>Download Hale-Setup.exe</b></a>
  &nbsp;·&nbsp; Windows 10 and 11 &nbsp;·&nbsp; no admin rights needed &nbsp;·&nbsp; MIT
</p>

<p align="center"><img src="docs/hale.png" width="760" alt="Hale's main screen, automatic layout and manual layout pages"></p>

The app itself is currently in Turkish only; the names below are translations of its labels.

## What it does

- **Screen:** follows the colours at the screen edges live, and can skip the black bars in films.
- **Colour and Flow:** a single colour, or colours moving along the strip.
- **Automatic layout:** enter the real screen size, the width and height of the rectangle the strip is stuck to, and the LED spacing; the LEDs are placed to match. Hold and drag along the edges to mark where the strip runs.
- **Manual layout:** drag LEDs one by one. The LED you click lights up white on the strip, so you can see which one it is.
- **Depth:** how far into the screen each LED reads, from a thin edge (3%) to the middle (50%).
- **Import from Prismatik:** takes the LED positions you tuned in Prismatik as they are. On first launch the port and colour order come along too.
- The lights go out when the screen locks or turns off, or the computer sleeps.
- Checks GitHub at startup and once a day, and tells you when a new version is out. It never downloads or installs anything by itself.

## Requirements

- Windows 10 or 11, 64-bit
- An addressable LED strip (such as WS2812B) and an Arduino that shows up as a serial port over USB
- A sketch on the Arduino that speaks the **Adalight protocol**. A setup that works with Prismatik's "Adalight" device works with Hale.

The board's driver (such as CH340) must be installed in Windows; Hale talks to the board through its COM port.

## Getting started

1. Download `Hale-Setup.exe` from the [latest release](https://github.com/Carl00-mpeek/Hale/releases/latest) and install it. Hale goes into `%LOCALAPPDATA%\Programs\Hale`; settings are saved there in `hale.ini`.
2. Close Prismatik if it is running: only one program can use the port at a time.
3. Pick the port from the gear icon. If red and green are swapped, change the colour order.
4. From the screen icon, enter the LED count and sizes, drag along the edges where the strip runs, and click the first LED.

Closing the window leaves Hale running in the tray. To quit, right-click the tray icon and choose the last item in the menu, Exit.

The installer is not code-signed, so Windows may warn when you open it. Each release lists the file's SHA-256.

## The Arduino side

Hale uses 115200 baud, 8N1 by default. Change the speed with the `baud=` line in `hale.ini`. Each frame is:

| Byte | Content |
| --- | --- |
| 0–2 | `A` `d` `a` |
| 3–4 | LED count − 1, high byte first |
| 5 | `byte3 ^ byte4 ^ 0x55` |
| 6… | 3 bytes per LED, in the selected colour order |

The LED count and speed in the sketch must match Hale's.

## Building from source

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
powershell -ExecutionPolicy Bypass -File tools\build.ps1
```

This runs the tests and puts `Hale.exe` in the project folder. For the installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run `tools\setup.ps1`.

To publish a version, write `docs\release-notes.md` and run `tools\release.ps1`. GitHub Actions builds and releases the pushed tag.

## License

[MIT](LICENSE)
