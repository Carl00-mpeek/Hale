<p align="center"><b>English</b> · <a href="README.tr.md">Türkçe</a></p>

<h1 align="center">Hale</h1>

<p align="center">
  A small ambilight app that carries the colours at the edges of your screen<br>
  to an LED strip behind the monitor. For Windows, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/Carl00-mpeek/Hale/releases/latest"><b>Download Hale.exe</b></a>
  &nbsp;·&nbsp; single file &nbsp;·&nbsp; no installer &nbsp;·&nbsp; MIT
</p>

<p align="center"><img src="docs/hale.png" width="760" alt="Hale's main screen, automatic layout and manual layout pages"></p>

The interface is in Turkish. The Turkish label is given in brackets below.

## What it does

- **Screen (Ekran):** follows the colours at the screen edges live, and can skip the black bars in films.
- **Colour and Flow (Renk, Akış):** a single colour, or colours moving along the strip.
- **Automatic layout (Hazır dizilim):** enter the real screen size, the width and height of the rectangle the strip is stuck to, and the LED spacing; the LEDs are placed to match. Hold and drag along the edges to mark where the strip runs.
- **Manual layout (Elle diz):** drag LEDs one by one. The LED you click lights up white on the strip, so you can see which one it is.
- **Depth (Derinlik):** how far into the screen each LED reads, from a thin edge (3%) to the middle (50%).
- **Import from Prismatik (Prismatik'ten al):** takes the LED positions you tuned in Prismatik as they are. On first launch the port and colour order come along too.
- The lights go out when the screen locks or turns off, or the computer sleeps.

## Requirements

- Windows 10 or 11, 64-bit
- An addressable LED strip (such as WS2812B) and an Arduino that shows up as a serial port over USB
- A sketch on the Arduino that speaks the **Adalight protocol**. A setup that works with Prismatik's "Adalight" device works with Hale.

The board's driver (such as CH340) must be installed in Windows; Hale talks to the board through its COM port.

## Getting started

1. Download `Hale.exe` from the [latest release](https://github.com/Carl00-mpeek/Hale/releases/latest), put it in its own folder and run it. Settings are saved next to it in `hale.ini`.
2. Close Prismatik if it is running: only one program can use the port at a time.
3. Pick the port from the gear icon. If red and green are swapped, change the colour order (Renk sırası).
4. From the screen icon, enter the LED count and sizes, drag along the edges where the strip runs, and click the first LED.

Closing the window leaves Hale running in the tray. To quit, right-click the tray icon and choose **Çıkış**.

The exe is not code-signed, so Windows may warn on first launch. Each release lists the file's SHA-256.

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

This runs the tests and puts `Hale.exe` in the project folder.

To publish a version, write `docs\release-notes.md` and run `tools\release.ps1`. GitHub Actions builds and releases the pushed tag.

## License

[MIT](LICENSE)
