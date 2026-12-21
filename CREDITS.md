# Credits & Third-Party Notices

> **Policy Notice:** Ro-Studio strictly respects Roblox's Terms of Use and is intended solely for legitimate local place editing, local playtesting, and authorized Roblox Cloud / Team Create workflows.

## Runtime CDN Content

Standard Studio runtime media assets (meshes, textures, sounds, fonts, and default character rigs) are fetched directly into the local app data directory on first launch (`ROSTUDIO_CONTENT_DIR` overrides the cache path) and read at runtime, while interoperability reflection/compatibility tables (`api-dump.json`, `assets/legacy-content.tsv`, `assets/terrain-materials.json`) are kept solely for `.rbxl`/`.rbxlx` format and engine compatibility:

| Runtime Content | Purpose |
|---|---|
| `content/fonts/*.mesh` | `rbxasset://fonts/…` meshes referenced by `SpecialMesh` and `MeshPart` |
| `content/textures/*` | `rbxasset://textures/…` textures for parts, decals, and meshes |
| `content/sounds/*` | `rbxasset://sounds/…` audio played by `Sound` instances |
| `content/fonts/families/*.json`, `content/fonts/*.ttf`, `*.otf` | `Font` / `FontFace` glyph rendering for in-place `TextLabel`, `TextButton`, and `TextBox` UI |
| `ExtraContent/scripts/PlayerScripts/...` | Default player camera, movement, and character sound controllers loaded during Playtest |
| `content/avatar/...` | Default R15 / R6 character rigs, heads, and character scripts |
| `PlatformContent/pc/textures/studs.dds`, `terrain/materials.json` | Legacy part surface textures and default terrain material colors |
| `ReflectionMetadata.xml` | Insert Object class categories and Explorer sibling ordering |

Public material texture packs, default animations, and public place assets are fetched at runtime from Roblox's asset delivery endpoints and cached locally (see [docs/MATERIALS.md](docs/MATERIALS.md)). Signed-in sessions additionally access the user's own cloud places and authorized account assets (see [docs/AUTH.md](docs/AUTH.md)).

## Bundled Third-Party Fonts & Icons

| Asset | License | Purpose |
|---|---|---|
| **Plus Jakarta Sans** (`assets/fonts/PlusJakartaSans-{Regular,Medium,SemiBold}.ttf`) | SIL Open Font License 1.1 (`assets/fonts/OFL.txt`) | Primary geometric sans UI typography for the Obsidian Studio interface |
| **Great Vibes** (`assets/fonts/GreatVibes-Regular.ttf`) | SIL Open Font License 1.1 (`assets/fonts/OFL.txt`) | Calligraphic script wordmark and splash screen display typography |
| [Tabler Icons](https://tabler.io/icons) 3.50.0 (`assets/tabler/`), © 2020-2026 Paweł Kuna | MIT | Vector ribbon, menu, toolbar, and Explorer class icons (`src/ti.rs`, `src/class_icons.rs`) |

## Vendored Crates

Third-party crates under `vendor/` retain their respective license files and local patch notes:

| Crate | License | Notes |
|---|---|---|
| `luau0-src` (Luau) | MIT | Host hooks including `lua_hostcall` (`vendor/luau0-src/PATCHES.md`) |
| `mlua` 0.12.2 | MIT | `Lua::with_current_state` direct Instance bridge (`vendor/mlua/PATCHES.md`) |
| `rbx_dom_weak` 4.2.0 (`rbx-dom`) | MIT | Bulk child detach and end-first child removal (`vendor/rbx_dom_weak/PATCHES.md`) |
| `rustls` 0.23.46 | Apache-2.0 / ISC / MIT | Local TLS patches (`vendor/rustls/ROSTUDIO-PATCH.md`) |
| `egui` 0.36.2 | MIT / Apache-2.0 | Click selection on press and popup z-order fixes |
| `mlua-sys` | MIT | Local workspace C-API bindings |
| `rapier3d` | Apache-2.0 | Physics engine backend |

## Ownership & Baseline Notice

All Ro-Studio source code, UI, Android runtime, plugins, and clean-room modules are owned by **[cyn-Devl](https://github.com/cyn-Devl)** and governed exclusively by [LICENSE](LICENSE), with full ownership and unilateral freedom transferred by original creator **Gaurav**. [LICENSE-MIT](LICENSE-MIT) is retained solely as a historical attribution notice for pre-fork MIT-licensed baseline components and does not grant MIT rights over Ro-Studio or its Android implementation.


## Additional Vendored & Weak-Copyleft Notices

- **Vendored UI & Physics Crates**: `egui`, `egui-wgpu`, `epaint` (MIT OR Apache-2.0); `egui_dock`, `luau0-src`, `mlua`, `mlua-sys`, `rbx_dom_weak` (MIT); `parry3d`, `rapier3d`, `winit` (Apache-2.0); `rustls` (Apache-2.0 OR ISC OR MIT).
- **MPL-2.0 Crates (Unmodified Larger-Work Dependencies)**: `option-ext` (`0.2.0`) and `symphonia` / `symphonia-*` (`0.5.5`) are licensed under the Mozilla Public License 2.0. Unmodified upstream source code is available at `https://crates.io/crates/option-ext` and `https://crates.io/crates/symphonia`.
- **Bundled Fallback Fonts**: `epaint_default_fonts` (`0.36.2`) includes fonts under SIL OFL-1.1 and Ubuntu Font Licence 1.0.
- **Pre-Fork MIT Baseline**: Retained verbatim in [`LICENSE-MIT`](LICENSE-MIT).

## Android GPU Driver & Native Runtime Attributions

| Component | License | Notes |
|---|---|---|
| **Mesa Turnip** (Freedreno Vulkan driver) | MIT | Adreno Vulkan driver compatibility / optional user-loaded driver support (`https://mesa3d.org/`) |
| **Mesa PanVK** (Panfrost Vulkan driver) | MIT | Mali Vulkan driver compatibility / optional user-loaded driver support (`https://mesa3d.org/`) |
| **libadrenotools** | BSD-2-Clause | Android Adreno Vulkan driver loading utilities (`https://github.com/bylaws/libadrenotools`) |
| **libshadowhook** / **libbytehook** | MIT | Android native inline/PLT hook libraries (`https://github.com/bytedance/android-inline-hook`, `https://github.com/bytedance/bhook`) |
| **LLVM `compiler-rt`** (`clear_cache.c`) | Apache-2.0 WITH LLVM-exception | AArch64 instruction-cache flush adapted in `vendor/luau0-src/luau/CodeGen/src/CodeAllocator.cpp` (`https://llvm.org/LICENSE.txt`) |


## Rustudio Upstream Project Attribution

Ro-Studio is a modified fork/derivative of the upstream Rustudio project:

- **Project:** Rustudio — native cross-platform Roblox place editor written in Rust
- **Upstream repository:** https://github.com/rustudio-org/rustudio
- **Upstream license:** GNU General Public License v3.0 only (GPL-3.0-only)
- **Upstream authors:** Rustudio contributors; preserve copyright and license notices from upstream files
- **Ro-Studio fork/maintainer:** cyn-Devl — https://github.com/cyn-Devl/Ro-Studio
- **Modification statement:** Ro-Studio is an Android-focused fork with changes to Android integration, runtime, packaging, UI, and related code. It is not the unmodified upstream Rustudio release. Changes should be dated and documented in release notes / CHANGELOG.

Upstream Rustudio itself identifies certain GPL-derived files from r-engine in its own CREDITS.md, including crates/rustudio-engine/src/runtime_json.rs and crates/rustudio-physics/src/query_shapes.rs. Check whether those files or derivatives are present in Ro-Studio and retain their required per-file notices. This attribution section is a project-level notice, not a complete source-provenance inventory.