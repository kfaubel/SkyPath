<p align="center">
  <img src="assets/skypath.png" alt="SkyPath Icon" width="128" />
</p>

<h1 align="center">SkyPath</h1>

<p align="center">
  <strong>All-Sky Deep Sky Object Night Path Planner for Windows</strong><br/>
  Built in pure Rust with <code>eframe</code> / <code>egui</code>
</p>

---

## Overview

**SkyPath** is a fast, standalone Windows desktop application for visual observers and astrophotographers. It renders an interactive all-sky dome chart (sky-view orientation: **N** top, **E** left, **S** bottom, **W** right) showing the complete nighttime paths of deep sky objects and the Moon for any date and observing location.

## Key Features

- **All-Sky Polar Chart (Sky View):**
  - Full-height circular horizon projection (`0°` rim to `90°` zenith) with 8-point compass labels (**N, NE, E, SE, S, SW, W, NW**) and 15° azimuth ticks.
  - Concentric **30° and 60° altitude rings**, **N–S meridian line**, and a **Polaris** reference marker (precessed to JNow).
  - **Dynamic Sky Brightness Background:** Smoothly transitions the sky dome and timeline gradient from **Daytime → Civil/Nautical/Astronomical Twilight → Astronomical Darkness → Dawn → Sunrise**.
  - **Per-Object Colored Tracks:** Solid glowing lines during astronomical darkness (Sun ≤ −18°), dashed lines during twilight, direction arrows, hourly time markers, meridian-transit diamonds (`◆`), and interactive hover tooltips (time, Alt/Az, compass direction, airmass, sky state, horizon blockage).
  - **Moon Overlay:** Solid white Moon path across the sky dome, live lunar disc with illumination %, and a pinned **Moon** row at the top of the object table (with Moonrise, Moonset, phase, and optional **Moon angle** separation per target).
- **Hybrid Offline + Online Deep Sky Object Lookup:**
  - Bundled **OpenNGC** offline catalog (**13,372** Messier, NGC, IC, and addendum objects with enriched common names) for instant autocomplete with zero internet required.
  - Automatic background **CDS Sesame / SIMBAD** fallback for unlisted catalogs (e.g., Sharpless `Sh2-`, Barnard, Abell, Arp, LDN) with local disk caching.
  - Supports comma-separated batch entry (e.g., `M31, M42, NGC 7000`).
- **Observing Locations & Custom Horizons:**
  - Manage multiple named sites and remote observatories with per-site latitude, longitude, UTC timezone offset, and notes.
  - Automatic North American DST-aware timezone abbreviations (`EST`/`EDT`, `CST`/`CDT`, `MST`/`MDT`, `PST`/`PDT`, `AKST`/`AKDT`, `HST`) with `UTC±X` fallback for international observatories.
  - Per-location **Local Horizon** profiles: **Flat (0°)**, **Uniform** (e.g., `10°` or `20°` all around), **36-point manual entry (`0°..350°` every 10°)**, or **`.hrz` file import** (N.I.N.A. / Stellarium format via file picker or drag-and-drop).
  - Renders the obstructed region between the custom horizon and `0°` with adjustable **Shade opacity**, dims blocked path segments, and computes Rise/Set and Dark Hours against the local horizon.
- **Ergonomic Night-Sky UI:**
  - Left-edge expandable vertical tabs for **Locations**, **Options**, and **About**.
  - Interactive **Calendar Date Picker** (with 1-click **Tonight** jump), **Time Scrubber** with **Play/Pause** animation and exact **Clock Midnight (`00:00`)** jump.
  - Compact auto-sized object table with customizable columns (`Moon angle`, `Transit`, `At Time`, `Dark h`), adjustable **Text size (85%–160%)**, and **Red Night-Vision Mode**.
  - Built-in **GitHub Releases update checker** (manual and optional on startup).

---

## Toolchain & Stack

| Component | Details |
|---|---|
| **Language** | Rust (Edition 2021, tested with `rustc 1.100+` / `cargo 1.100+`) |
| **Target Platform** | Windows (`x86_64-pc-windows-msvc`) |
| **GUI Framework** | `eframe` + `egui` + `egui_extras` (`0.31`) |
| **Astronomy Engine** | Pure Rust (`src/astro/`): Julian Date, GMST/LMST, Meeus J2000→JNow precession, Alt/Az, Pickering airmass, solar twilight solver, truncated ELP-2000 lunar ephemeris, custom `.hrz` horizon interpolation |
| **Catalog & Networking** | Embedded OpenNGC CSV (`data/dso_catalog.csv`) + `ureq` (TLS) for CDS Sesame/SIMBAD and GitHub Releases API |
| **Persistence** | `serde` / `serde_json` + `directories` (`%APPDATA%\SkyPath\config\config.json` & `%LOCALAPPDATA%\SkyPath\cache\sesame_cache.json`) |
| **Windows Build Tools** | Visual Studio Build Tools (`MSVC` C++ linker `link.exe` & Windows SDK `rc.exe` for embedding `assets/skypath.ico`) |

---

## Build & Run Instructions

### Prerequisites

1. Install **Rust** via [rustup.rs](https://rustup.rs/) (using the default `x86_64-pc-windows-msvc` toolchain).
2. Install **Visual Studio 2022** or **Build Tools for Visual Studio** with the **Desktop development with C++** workload (provides `link.exe` and Windows SDK `rc.exe`).

### Build & Run from Terminal

```powershell
# Clone the repository
git clone https://github.com/kfaubel/SkyPath.git
cd SkyPath

# Run unit tests
cargo test

# Run in release mode (recommended for smooth rendering)
cargo run --release

# Build standalone Windows executable (target\release\sky_path.exe)
cargo build --release

# (Optional) Build the per-user Windows installer with Inno Setup 6
iscc /DMyAppVersion=0.1.0 installer.iss
```

### Installation (End Users)

Download the latest release from the [GitHub Releases](https://github.com/kfaubel/SkyPath/releases) page:

- **Windows Installer (`SkyPath-Setup-vX.Y.Z.exe`):** Installs per-user to `%LOCALAPPDATA%\Programs\SkyPath` (no admin prompt required), adds a Start Menu shortcut (and optional Desktop shortcut), and registers clean uninstall via Windows Settings.
- **Portable (`SkyPath.exe` or `SkyPath-vX.Y.Z-windows-x64.zip`):** Single self-contained executable—run from anywhere with no installation required.

### Working in VS Code

- Open the `SkyPath` folder in VS Code and install the recommended **rust-analyzer** extension (`.vscode/extensions.json`).
- Press **`Ctrl+Shift+B`** to run the default build task (`cargo run --release` configured in `.vscode/tasks.json`).
- Run `cargo test` from the integrated terminal or via VS Code's test tasks.

### Regenerating Icon Assets (Optional)

The procedural icon renderer lives in `src/icon.rs`. To regenerate `assets/skypath.png` (512×512) and `assets/skypath.ico` (multi-resolution 16/32/48/256):

```powershell
cargo test export_icon_assets -- --ignored
```

---

## GitHub Release Process

SkyPath uses **GitHub Actions** (`.github/workflows/release.yml`) to automatically test, build, package, and publish Windows releases whenever a version tag is pushed.

### Publishing a New Release

1. **Bump the version** in `Cargo.toml` (e.g., `version = "0.2.0"`).
   - `src/app_info.rs` reads `env!("CARGO_PKG_VERSION")` automatically, so the About dialog and in-app update checker pick up the new version with no extra edits.
2. **Verify locally:**
   ```powershell
   cargo test
   cargo build --release
   ```
3. **Commit the version bump and push:**
   ```powershell
   git add Cargo.toml Cargo.lock
   git commit -m "Release v0.2.0"
   git push origin main
   ```
4. **Create and push an annotated version tag (`vX.Y.Z`):**
   ```powershell
   git tag -a v0.2.0 -m "SkyPath v0.2.0"
   git push origin v0.2.0
   ```
5. **Automated GitHub Release:**
   - The `Release` workflow runs automatically on `windows-latest`, executes `cargo test`, builds `sky_path.exe` in release mode with the embedded Windows icon, compiles the per-user Inno Setup installer (`SkyPath-Setup-v0.2.0.exe`), packages portable `SkyPath.exe` and `SkyPath-v0.2.0-windows-x64.zip` along with `SHA256SUMS.txt`, and publishes them to:
     `https://github.com/kfaubel/SkyPath/releases`
   - Existing installations of SkyPath automatically detect the new release via **About → Check for Updates** or on startup.

---

## Acknowledgments & Data Sources

- Offline deep sky object catalog derived from **[OpenNGC](https://github.com/mattiaverga/OpenNGC)** (CC-BY-SA-4.0) by Mattia Verga.
- Online name resolution powered by the **[CDS Sesame](https://cdsweb.u-strasbg.fr/doc/sesame.htx)** / SIMBAD name resolver service.

---

## License, Copyright & Author

- **Author:** Ken Faubel
- **Copyright:** Copyright © 2026 Ken Faubel
- **License:** [MIT License](LICENSE)
