<div align="center">

<img src="assets/logo.png" width="128" alt="KilJoy logo"/>

# KilJoy

**A lightweight, native control center for HP Victus gaming laptops.**

Performance modes, fan curves, GPU power, keyboard lighting and live telemetry: one small Rust binary instead of a heavyweight OEM suite.

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows&logoColor=white)](#requirements)
[![License: MIT](https://img.shields.io/badge/License-MIT-00E5FF.svg)](LICENSE)
[![HP Victus](https://img.shields.io/badge/HP-Victus%20%7C%20OMEN-7C4DFF)](#supported-devices)

<img src="docs/dashboard.png" width="860" alt="KilJoy dashboard"/>

</div>

---

## Highlights

- **Works across the Victus lineup.** No hard-coded specs. KilJoy reads the model, board ID, CPU, GPU, fan count and firmware thermal-policy version at startup and adapts to whatever it finds.
- **Native and lean.** Talks to the HP BIOS directly over WMI/COM with no PowerShell scripts or helper processes. Single ~5 MB executable, no installer, no telemetry.
- **Honest readings.** Real CPU temperature, real fan RPM from the embedded controller, real service memory usage. If a sensor is unavailable, KilJoy says so instead of guessing.
- **Your OMEN key, your app.** Pressing the OMEN key on the keyboard opens KilJoy instead of OMEN Gaming Hub.
- **Safe by default.** Thermal guard, fans handed back to the BIOS on exit, and a one-click "hand back to HP" that restores firmware defaults.

## Features

| | |
|---|---|
| ⚡ **Performance modes** | Eco · Quiet · Balanced · Performance. Each mode sets the HP firmware thermal profile, the Windows power mode and the CPU turbo policy together. |
| 🌀 **Fan control** | BIOS Auto, Max, fixed Manual speed, or a **custom curve** you shape by dragging points on a live graph. Includes four presets. |
| 🛡 **Thermal guard** | Forces max fans when the CPU or GPU crosses your limit and restores your mode once things cool down. |
| 🎮 **GPU power** | Switch between base TGP, configurable TGP, and cTGP with Dynamic Boost on supported NVIDIA models. |
| ⌨ **Keyboard lighting** | Backlight on/off, plus per-zone RGB colours on 4-zone keyboards. |
| 📈 **Monitor** | Per-core load and clocks, CPU/GPU temperatures, GPU power, clocks and VRAM, memory, battery, and two-minute history graphs. |
| 🔧 **HP services** | See which optional HP background services are running and how much memory they use, then stop or start them individually or all at once. |
| ⌨ **Console** | Activity log plus quick commands (`mode perf`, `fan curve`, `gpu max`, `status`, and more). |
| 🔑 **OMEN key** | Remap the keyboard's OMEN key to open KilJoy, and optionally close OMEN Gaming Hub if HP's handler still launches it. |
| ⚙ **Start with Windows** | Optional elevated sign-in task, so it starts minimized with full control and no UAC prompt. |

<div align="center">
<img src="docs/fans.png" width="49%" alt="Fan curve editor"/>
<img src="docs/monitor.png" width="49%" alt="Monitor page"/>
</div>

## Supported devices

KilJoy targets **HP Victus** laptops (Victus 15 and 16, Intel and AMD, NVIDIA and AMD graphics). OMEN laptops expose the same firmware interface and generally work too.

Every feature is detected at runtime, and **Settings → Detected capabilities** shows what your machine supports:

| Capability | How it is detected |
|---|---|
| Fan control & RPM | `hpqBIntM` BIOS interface, fan count query, per-fan speed query |
| Firmware performance modes | System design data, thermal-policy v0 / v1 codes |
| GPU power (cTGP / Dynamic Boost) | GPU power-state query |
| Keyboard backlight / RGB zones | Backlight and colour-table queries |
| GPU telemetry | NVIDIA NVML. On AMD/Intel-only systems the GPU is listed without live stats. |
| CPU temperature | HP BIOS sensor, falling back to the ACPI thermal zone |

On non-HP hardware the monitoring features still work, and the controls simply stay disabled.

## Requirements

- Windows 10 or 11 (64-bit)
- **Administrator rights.** Windows only allows access to the HP BIOS interface from an elevated process, so `kiljoy.exe` carries a manifest that always launches it as administrator. Expect a UAC prompt on launch, or enable *Start with Windows* / *OMEN key* to launch without one.

## Getting started

### Run

1. Build the release binary (see below) or grab `kiljoy.exe` from a release.
2. Run `kiljoy.exe` (or `launch.bat`) and accept the UAC prompt. KilJoy always runs as administrator.
3. The **OMEN key** is remapped to KilJoy automatically on first launch. Optionally turn on **Start with Windows** in **Settings**. Both launch KilJoy elevated with no UAC prompt.

### Build from source

```powershell
git clone https://github.com/Tony-Stank123/KilJoy.git
cd KilJoy
cargo build --release
```

The binary is written to `target\release\kiljoy.exe`. It needs the MSVC Rust toolchain plus the Windows SDK resource compiler, which embeds the icon and the run-as-administrator manifest. Because of that manifest, `cargo run` must be started from an elevated terminal.

## OMEN key

The OMEN key opens KilJoy out of the box. It is hooked the first time KilJoy runs, and checked again on every launch. The key then:

- opens KilJoy in about a second, on AC or battery, or brings it to the front if it is already running, and
- closes OMEN Gaming Hub if HP's own handler opens it at the same time (optional, on by default).

Under the hood, the key press is a firmware WMI event (`hpqBEvnt`, id `29`, data `0x21A5`). KilJoy registers a permanent WMI event subscription for it, which runs an on-demand scheduled task that launches KilJoy elevated on your desktop. Nothing stays resident in the background.

Turn off **Settings → OMEN key opens KilJoy** (or run `kiljoy.exe --omen-key-off` as admin) to remove both and give the key back to HP. If you move `kiljoy.exe`, just run it once from the new location and the hook follows it.

## Console commands

```text
mode <eco|quiet|balanced|perf>   switch performance mode
fan  <auto|max|curve|20-100>     fan behaviour or a fixed speed
gpu  <base|ctgp|max>             GPU power level
kbd  <on|off>                    keyboard backlight
guard <on|off|75-100>            thermal guard and its limit
services <stop|start|list>       HP background services
omenkey <on|off>                 OMEN key opens KilJoy
status                           live readings
info                             device and capability report
clear | exit
```

Use ↑ / ↓ to recall previous commands.

## How it works

```
┌──────────── UI thread (egui) ────────────┐      ┌──────── hardware thread ────────┐
│ Dashboard · Fans · Monitor · GPU & Kbd   │ cmd  │ HP BIOS (WMI/COM, hpqBIntM)     │
│ Services · Console · Settings            │ ───▶ │ sysinfo · NVML · ACPI thermal   │
│                                          │ ◀─── │ fan curve loop + thermal guard  │
└──────────────────────────────────────────┘ snap └─────────────────────────────────┘
```

- **`hp_bios.rs`** implements the HP BIOS mailbox (`hpqBIOSInt*` with the `SECU` signature) for fan, thermal, GPU and keyboard commands, with capability probing.
- **`hardware.rs`** is a single worker thread that owns every sensor and the BIOS connection. It samples once a second, drives custom fan curves, and re-asserts fan levels before the firmware's watchdog resets them.
- **`platform.rs`** holds Win32 helpers: elevation, single-instance handling, the Windows power-mode overlay, CPU turbo policy, battery status and the autostart task.
- **`omen_key.rs`** remaps the OMEN key through a WMI event subscription and a scheduled task.
- **`services.rs`** uses the Service Control Manager directly and reads real per-process memory.
- Settings live in `%APPDATA%\KilJoy\config.json`.

## Safety notes

- Fan and power changes go through HP's own firmware interface, the same one OMEN Gaming Hub uses. The firmware enforces its own thermal limits.
- By default KilJoy returns fans to BIOS control when it closes. **Hand back to HP & quit** also restores the default firmware profile, the balanced Windows power mode and the HP services.
- Stopped HP services come back at the next reboot. KilJoy never disables or deletes them.
- Uninstalling OMEN Gaming Hub is not required. KilJoy only closes its window when the OMEN key is used to open KilJoy.
- Avoid running OMEN Gaming Hub's fan control at the same time. Use **Settings → Monitor-only mode** if you want both open.

## Project layout

```
src/
├── main.rs        entry point: single instance, OMEN key launch, window
├── lib.rs         module tree (tests run here)
├── app.rs         state, actions, console commands
├── app/pages.rs   all pages
├── theme.rs       palette, gauges, cards, controls
├── hardware.rs    sensor + fan-control worker
├── hp_bios.rs     HP BIOS WMI protocol
├── omen_key.rs    OMEN key remapping
├── platform.rs    Win32 helpers
├── services.rs    HP service manager
├── fans.rs        fan modes, curves, presets
├── modes.rs       performance modes
├── config.rs      persisted settings
└── console.rs     activity log
assets/            logo (SVG, PNG, ICO)
```

## Disclaimer

KilJoy is an independent project and is not affiliated with, endorsed by, or supported by HP Inc. "HP", "Victus" and "OMEN" are trademarks of HP Inc. Use at your own risk.

## License

[MIT](LICENSE)
