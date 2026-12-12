<div align="center">

<img src="docs/banner.png" width="100%" alt="KilJoy, the lean control center for HP Victus laptops"/>

<br/>

[![Rust](https://img.shields.io/badge/Rust-2021-FF2A6D?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-05D9E8?style=flat-square&logo=windows&logoColor=white)](#requirements)
[![License: MIT](https://img.shields.io/badge/License-MIT-7B2FFF?style=flat-square)](LICENSE)
[![HP Victus](https://img.shields.io/badge/HP-Victus%20%7C%20OMEN-00FF9F?style=flat-square)](#supported-devices)

**Performance modes, fan curves, GPU power, keyboard lighting and live telemetry.**<br/>
One ~5 MB native binary instead of a heavyweight OEM suite.

[Features](#features) | [Screenshots](#screenshots) | [Install](#install) | [OMEN key](#omen-key) | [How it works](#how-it-works) | [FAQ](#faq)

<br/>

<img src="docs/dashboard.png" width="900" alt="KilJoy dashboard with live temperature and load gauges"/>

</div>

## Why KilJoy

- **Fast and light.** Starts instantly, idles at a fraction of a percent of CPU, and never installs background services of its own.
- **Talks to the hardware directly.** Fan, thermal, GPU and keyboard commands go straight to the HP BIOS over WMI. No helper processes, no scripts, no telemetry.
- **Works across the Victus lineup.** Nothing is hard-coded. KilJoy reads the model, board, fan count and firmware thermal-policy version at startup and adapts to what it finds.
- **Honest readings.** Real CPU temperature, real fan RPM from the embedded controller, real memory use. If a sensor isn't available, KilJoy tells you instead of guessing.
- **Your OMEN key, your app.** The keyboard's OMEN key opens KilJoy, on AC or battery, in about a second.
- **Safe by default.** A thermal guard, fans returned to the BIOS on exit, and one click to hand everything back to HP.

## Features

| | |
|---|---|
| **Performance modes** | Eco, Quiet, Balanced and Performance. Each mode sets the HP firmware thermal profile, the Windows power mode and the CPU turbo policy together. |
| **Fan control** | BIOS auto, max, a fixed speed, or a custom curve you shape by dragging points on a live graph. Four presets included. |
| **Thermal guard** | Forces max fans when the CPU or GPU crosses your limit, then restores your mode once things cool down. |
| **GPU power** | Switch between base TGP, configurable TGP, and cTGP with Dynamic Boost on supported NVIDIA models. |
| **Keyboard lighting** | Backlight on or off, plus per-zone colours on 4-zone RGB keyboards. |
| **Monitor** | Per-core load and clocks, CPU and GPU temperatures, GPU power, clocks and VRAM, memory and battery, with two minutes of history. |
| **HP services** | See which optional HP background services are running and how much memory they use, then stop or start them individually or all at once. |
| **Console** | An activity log plus quick commands such as `mode perf`, `fan curve`, `gpu max` and `status`. |
| **OMEN key** | The OMEN key opens KilJoy instead of OMEN Gaming Hub. Set up automatically on first launch. |
| **Start with Windows** | Optional sign-in task that starts KilJoy minimized with full control and no UAC prompt. |

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/fans.png" alt="Fan modes and the draggable fan curve editor"/><br/><sub><b>Fans & cooling.</b> Pick who controls the fans, or drag the curve.</sub></td>
    <td width="50%"><img src="docs/monitor.png" alt="Per-core load, GPU telemetry and history graphs"/><br/><sub><b>Monitor.</b> Every core, the GPU, memory and power at a glance.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/tuning.png" alt="GPU power levels and keyboard lighting"/><br/><sub><b>GPU & keyboard.</b> Firmware GPU power and lighting.</sub></td>
    <td width="50%"><img src="docs/settings.png" alt="Device details, detected capabilities and behaviour settings"/><br/><sub><b>Settings.</b> What your laptop supports, and how KilJoy behaves.</sub></td>
  </tr>
</table>

## Supported devices

KilJoy targets **HP Victus** laptops: Victus 15 and 16, Intel and AMD, with NVIDIA or AMD graphics. OMEN laptops use the same firmware interface and generally work too.

Every feature is detected at runtime. **Settings → Detected capabilities** shows what your machine supports:

| Capability | How it is detected |
|---|---|
| Fan control and RPM | `hpqBIntM` BIOS interface, fan count query, per-fan speed query |
| Firmware performance modes | System design data, thermal-policy v0 / v1 codes |
| GPU power (cTGP / Dynamic Boost) | GPU power-state query |
| Keyboard backlight and RGB zones | Backlight and colour-table queries |
| GPU telemetry | NVIDIA NVML. On AMD or Intel-only systems the GPU is listed without live stats. |
| CPU temperature | HP BIOS sensor, falling back to the ACPI thermal zone |

On non-HP hardware the monitoring features still work and the controls stay disabled.

## Install

### Requirements

- Windows 10 or 11, 64-bit
- **Administrator rights.** Windows only allows the HP BIOS interface from an elevated process, so `kiljoy.exe` always asks to run as administrator. The OMEN key and *Start with Windows* launch it without a UAC prompt.

### Build and run

```powershell
git clone https://github.com/Tony-Stank123/KilJoy.git
cd KilJoy
cargo build --release
.\target\release\kiljoy.exe
```

You need the MSVC Rust toolchain and the Windows SDK resource compiler, which embeds the icon and the run-as-administrator manifest. `launch.bat` builds on first use and starts the app. Because of the manifest, `cargo run` must be started from an elevated terminal.

On first launch KilJoy hooks the OMEN key. Turn on **Start with Windows** in Settings if you want it at sign-in.

### Command-line options

| Option | What it does |
|---|---|
| `--minimized` | Start minimized (used by the sign-in task) |
| `--page <name>` | Open on a page: `dashboard`, `fans`, `monitor`, `gpu`, `services`, `console` or `settings` |
| `--omen-key-on` / `--omen-key-off` | Hook or release the OMEN key without opening the window |

## OMEN key

The OMEN key opens KilJoy out of the box. The hook is registered the first time KilJoy runs and checked again on every launch. Pressing the key:

- opens KilJoy in about a second, on AC or battery, or brings it to the front if it is already open, and
- closes OMEN Gaming Hub if HP's own handler opens it at the same time (optional, on by default).

Under the hood the key is a firmware WMI event (`hpqBEvnt`, id `29`, data `0x21A5`). KilJoy registers a permanent WMI event subscription for it, which starts an on-demand scheduled task that launches KilJoy elevated on your desktop. Nothing stays resident in the background.

Turn off **Settings → OMEN key opens KilJoy**, or run `kiljoy.exe --omen-key-off` as admin, to give the key back to HP. If you move `kiljoy.exe`, run it once from the new location and the hook follows it.

## Console commands

```text
mode <eco|quiet|balanced|perf>   switch performance mode
fan  <auto|max|curve|20-100>     fan behaviour or a fixed speed
gpu  <base|ctgp|max>             GPU power level
kbd  <on|off>                    keyboard backlight
guard <on|off|75-100>            thermal guard and its limit
services <stop|start>            HP background services
omenkey <on|off>                 OMEN key opens KilJoy
status                           live readings
info                             device and capability report
clear | exit
```

Use ↑ and ↓ to recall previous commands.

## How it works

```
┌──────────── UI thread (egui) ────────────┐      ┌──────── hardware thread ────────┐
│ Dashboard, Fans, Monitor, GPU & Keyboard │ cmd  │ HP BIOS (WMI/COM, hpqBIntM)     │
│ Services, Console, Settings              │ ───▶ │ sysinfo, NVML, ACPI thermal     │
│                                          │ ◀─── │ fan curve loop + thermal guard  │
└──────────────────────────────────────────┘ snap └─────────────────────────────────┘
```

- **`hp_bios.rs`** implements the HP BIOS mailbox (`hpqBIOSInt*` with the `SECU` signature) for fan, thermal, GPU and keyboard commands, with capability probing.
- **`hardware.rs`** is a single worker thread that owns every sensor and the BIOS connection. It samples once a second, drives custom fan curves, and re-asserts fan levels before the firmware's watchdog resets them.
- **`platform.rs`** holds the Win32 helpers: elevation, single instance, the Windows power-mode overlay, CPU turbo policy, battery status and scheduled tasks.
- **`omen_key.rs`** remaps the OMEN key through a WMI event subscription and a scheduled task.
- **`services.rs`** uses the Service Control Manager directly and reads real per-process memory.
- **`theme.rs`** draws the interface: clipped-corner panels, segmented gauges and the controls.
- Settings live in `%APPDATA%\KilJoy\config.json`.

## Safety

- Fan and power changes go through HP's own firmware interface, the same one OMEN Gaming Hub uses. The firmware enforces its own thermal limits.
- By default KilJoy returns the fans to BIOS control when it closes. **Hand back to HP & quit** also restores the default firmware profile, the balanced Windows power mode and the HP services.
- Stopped HP services come back at the next reboot. KilJoy never disables or deletes them.
- You don't need to uninstall OMEN Gaming Hub. Avoid running its fan control at the same time as KilJoy's; **Settings → Monitor-only mode** lets both stay open.

## FAQ

**Why does KilJoy need administrator rights?**
Windows only lets elevated processes call the HP BIOS interface that controls fans, firmware profiles, GPU power and lighting. Without it, KilJoy can still monitor.

**Does it replace OMEN Gaming Hub?**
For performance modes, fans, GPU power, lighting and monitoring, yes. You can keep Gaming Hub installed for anything else it does.

**My CPU temperature shows a dash.**
The CPU sensor needs administrator rights. Restart KilJoy as admin from the sidebar.

**How do I undo everything?**
Use **Hand back to HP & quit** in the sidebar, then turn off the OMEN key and *Start with Windows* in Settings if you set them up.

## Project layout

```
src/
├── main.rs        entry point: single instance, OMEN key launch, window
├── lib.rs         module tree (tests run here)
├── app.rs         state, actions, console commands, window chrome
├── app/pages.rs   all pages
├── theme.rs       palette, panels, gauges, controls
├── hardware.rs    sensor + fan-control worker
├── hp_bios.rs     HP BIOS WMI protocol
├── omen_key.rs    OMEN key remapping
├── platform.rs    Win32 helpers and scheduled tasks
├── services.rs    HP service manager
├── fans.rs        fan modes, curves, presets
├── modes.rs       performance modes
├── config.rs      persisted settings
└── console.rs     activity log
assets/            logo (SVG, PNG, ICO)
docs/              banner and screenshots
```

## Disclaimer

KilJoy is an independent project. It is not affiliated with, endorsed by, or supported by HP Inc. "HP", "Victus" and "OMEN" are trademarks of HP Inc. Use at your own risk.

## License

[MIT](LICENSE)
