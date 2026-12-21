<div align="center">

<img src="assets/icons/rostudio-512.png" alt="Ro-Studio Logo" width="128" height="128" />

# Ro-Studio

**A native, high-performance Luau & `.rbxl` 3D creation engine built in Rust for Android.**

[![Version](https://img.shields.io/badge/version-0.0.1-111218?style=for-the-badge&logoColor=white)](https://github.com/cyn-Devl/Ro-Studio)
[![Platform](https://img.shields.io/badge/platform-Android%2010--15-161820?style=for-the-badge&logo=android&logoColor=white)](https://github.com/cyn-Devl/Ro-Studio)
[![Engine](https://img.shields.io/badge/built%20with-Rust%20%2B%20wgpu%20%2B%20Luau-161820?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/cyn-Devl/Ro-Studio)
[![License](https://img.shields.io/badge/license-Source--Available-F4F5F8?style=for-the-badge&labelColor=111218)](LICENSE)
[![Discord](https://img.shields.io/badge/Discord-Join%20Community-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/WpWHUzXDsR)

*Build, script, playtest, and edit `.rbxl` / `.rbxlx` experiences natively on your Android phone or tablet — no cloud streaming, no emulator lag.*

</div>

---

## Overview

**Ro-Studio** is an independent, **Android-only** native 3D creation environment and Luau runtime written in Rust. Instead of streaming a remote PC or wrapping a slow web view, Ro-Studio renders directly on your Android device's GPU via **Vulkan** and **OpenGL ES 3** (`wgpu`), runs real **Luau** scripts with **Rapier3D** physics, and delivers a sleek **Obsidian AMOLED** landscape workspace crafted for both touchscreens and external USB/Bluetooth mouse & keyboard setups.

> [!IMPORTANT]
> **Official Downloads Only:** Always download Ro-Studio directly from the official GitHub repository (`https://github.com/cyn-Devl/Ro-Studio`). Never download APKs from third-party mirrors, Telegram channels, or ad-gated redirect links (Linkvertise, LootLabs, AdFly, etc.).

---

## Screenshots

<p align="center">
  <img src="docs/screenshots/viewport-ui-editor.jpg" alt="Ro-Studio 3D Viewport, Minimized UI Toolbar, Explorer, Output, and Properties on Android" width="100%" />
</p>

<p align="center">
  <img src="docs/screenshots/script-editor.jpg" alt="Ro-Studio Built-In Luau Script Editor, Explorer, and Properties on Android" width="100%" />
</p>

---

## Features

| Category | What You Get |
| :--- | :--- |
| **Native 3D Viewport** | Hardware-accelerated Vulkan & OpenGL ES 3 rendering (`wgpu`), PBR materials, dynamic lighting, skyboxes, terrain voxels, and smooth 60 FPS frame pacing tuned for mobile GPUs (including ARM Mali & Adreno). |
| **Full Studio Workspace** | Unified Obsidian AMOLED landscape interface with Explorer, Properties, Toolbox, Output, Asset Manager, Animation Editor, Terrain Tools, and customizable docked or floating panels. |
| **Real Luau Runtime & Physics** | Embedded Luau VM with live Play / Run testing, client-server simulation, **Rapier3D** rigid-body & joint physics, humanoid characters, and 17 clean-room built-in Luau plugins. |
| **Built-In Script Editor** | Monospace syntax-highlighted Luau editor with full-screen portrait/landscape coding mode, quick-symbol bar, find/replace, and live Output diagnostics. |
| **Touch + Hardware Peripherals** | Full multi-touch controls, on-screen virtual mouse/joystick, plus native Android **Pointer Capture** for raw USB/Bluetooth mouse input, scroll wheel, and physical keyboards. |
| **Cloud & Offline Ready** | Work 100% offline with local `.rbxl` / `.rbxlx` files and Rojo `.project.json` folders, or sign in to access your own cloud places and authorized Team Create workflows. |

---

## System Requirements

- **OS:** Android 10 (API 29) or higher (Android 10–15 supported, targeting API 35)
- **GPU:** Vulkan 1.1+ or OpenGL ES 3.0+ (automatic safe fallback to GLES 3 on unstable Vulkan drivers)
- **RAM:** 4 GB minimum recommended (6 GB+ for large places)
- **Supported ABIs:**
  - `arm64-v8a` — Modern 64-bit Android phones & tablets *(recommended for most devices)*
  - `armeabi-v7a` — Older 32-bit ARM devices
  - `x86_64` — 64-bit Chromebooks & Android emulators
  - `x86` — 32-bit Android emulators
  - `universal` — Single APK containing all 4 ABIs

---

## Installation

1. Visit the official **Releases** page on [`github.com/cyn-Devl/Ro-Studio`](https://github.com/cyn-Devl/Ro-Studio/releases).
2. Download the APK matching your device architecture (choose `arm64-v8a` for almost all modern Android phones, or `universal` if unsure).
3. Install the APK on your Android device (enable *Install unknown apps* if prompted).
4. On first launch, Ro-Studio fetches standard runtime assets directly into your local app cache so you can edit offline afterward.

---

## Building from Source (Android)

Ro-Studio is built with Cargo and the Android NDK (r27+). Make sure `ANDROID_HOME` and `ANDROID_NDK_HOME` are configured and `cargo-ndk` + `aarch64-linux-android` are installed:

```bash
git clone https://github.com/cyn-Devl/Ro-Studio.git
cd Ro-Studio
rustup target add aarch64-linux-android
cargo ndk -t arm64-v8a -p 26 -o android/jniLibs build --release -p rostudio-android
```

See [`docs/ANDROID.md`](docs/ANDROID.md) for the complete DEX compilation, resource packaging, and APK signing pipeline.

---

## Community & Contributing

- **Discord:** Join our official community server at [`discord.gg/WpWHUzXDsR`](https://discord.gg/WpWHUzXDsR) for dev updates, test builds, and support.
- **GitHub:** Bug reports, performance profiles, and Pull Requests are welcome at [`github.com/cyn-Devl/Ro-Studio`](https://github.com/cyn-Devl/Ro-Studio). Every accepted contributor is credited in the repository / release notes and receives the **Contributor** role in our Discord server. Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) before submitting a PR.

---

## License, Upstream Credit & Legal

**Ro-Studio is a modified Android-focused fork/derivative of [Rustudio](https://github.com/rustudio-org/rustudio), the original cross-platform Roblox place editor by the Rustudio contributors.** Rustudio is licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**. This repository acknowledges the upstream project and its copyright/license notices. Ro-Studio changes include Android-specific packaging/runtime work, interface changes, adaptations, and other modifications; see [CHANGELOG.md](CHANGELOG.md) and [UPSTREAM-NOTICE.md](UPSTREAM-NOTICE.md). This notice is not a claim that every file has been individually provenance-audited.

- **GPL-3.0:** The Rustudio-derived project must be distributed in compliance with GPL-3.0. The full license text is in [LICENSE](LICENSE). Recipients must receive the license, notices, and corresponding source for distributed binaries as required by GPL-3.0.
- **Third-party components:** Components with separate licenses retain those licenses and notices. See [CREDITS.md](CREDITS.md) and [LICENSE-MIT](LICENSE-MIT). GPL does not erase the independent licenses of separately licensed components.
- **No Roblox affiliation:** Ro-Studio is independent and is not affiliated with, endorsed by, or sponsored by Roblox Corporation. Roblox and Roblox Studio are Roblox trademarks. This repository should not bundle proprietary Roblox Studio binaries or assets unless their use and redistribution are authorized.

This project is distributed under GPL-3.0-only, subject to the applicable separate licenses of third-party components. The prior Ro-Studio Source-Available License must not be presented as overriding GPL rights in Rustudio-derived material.
