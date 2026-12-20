# Ro-Studio Deep Legal & License Audit + Clean-Room Remediation Changelog

**Target Repository:** `https://github.com/ro-stud/Ro-Studio` (`HEAD a598434`, 85 commits)  
**Upstream Reference:** `https://github.com/rustudio-org/rustudio`  
**Exact Upstream License Boundary:**
- **Last MIT / Apache-2.0 Commit:** `620e581` (2026-11-30 01:53:52 +0100 — dual-licensed `MIT OR Apache-2.0`)
- **First GPL-3.0-Only Commit:** `a9057f2` (2026-11-29 23:50:27 -0800 — `"Switch license to GPL-3.0-only and clarify official repo in README"`)

**Audit Purpose:** This document identifies every file, vendored patch, dead duplicate file, and non-GPL licensing/attribution gap in `ro-stud/Ro-Studio` that conflicts with its `Ro-Studio Source-Available License v1.1`. Zero GPL-3.0-only source lines are quoted here; every tainted component is documented purely as a behavioral changelog so an implementing AI can strip the tainted code and write an original clean-room implementation from scratch.

## Tier 1: Whole-File & Heavily Tainted GPL-3.0-Only Files (Deleted / Strip & Rewrite)

1. `crates/rostudio-core/src/client_flags.rs` (deleted): Fetch/cache remote client feature-flag JSON maps (`FFlag`/`FInt`/`FString`) with offline fallback defaults and read-only Luau lookup helpers for CoreScripts.
2. `src/virtual_mouse.rs` (deleted): On-screen touch trackpad / virtual mouse overlay (floating resizable pad + full-screen trackpad mode, configurable sensitivity/opacity, left/right/middle/scroll gestures, `release_all` on focus loss/playtest stop, no hardware mouse teleporting during RMB drags).
3. `src/android/ime_bridge.rs` (deleted): Thread-safe JNI-to-Rust soft-keyboard (IME) operation queue drained before each frame plus Android mouse-button bitmask decoding and virtual cursor painting.
4. `crates/rostudio-engine/src/gui_adorn.rs` (strip/revert to MIT `620e581`): 3D handle adornments (`Box`, `Sphere`, `Cylinder`, `Cone`, `Line`, `Image`, `SelectionBox`, `SelectionSphere`) with near-plane frustum clipping, back-face culling, directional shading, depth-shaded rings, and textured quads.
5. `crates/rostudio-core/src/rostudio_settings.rs` (strip/revert to MIT `620e581`): Persistent editor settings for mobile rotation lock, virtual mouse sensitivity, and built-in tool implementation selection.
6. `crates/rostudio-android/java/com/logosforge/studios/rostudio/RoStudioActivity.java` (deleted): `NativeActivity` subclass handling hardware mouse detection, API 26+ pointer capture on a focusable view, uncaptured mouse forwarding (including batched historical samples), window/IME inset JNI push, max refresh rate selection, orientation lock, and crash exit timestamping.
7. `crates/rostudio-android/java/com/logosforge/studios/rostudio/RoStudioDocumentsProvider.java` (deleted): Android Storage Access Framework `DocumentsProvider` exposing app-private projects and cache/logs roots with path-traversal protection and extension-based MIME resolution.
8. `crates/rostudio-android/java/com/logosforge/studios/rostudio/McpForegroundService.java` (deleted): Android foreground service with low-priority notification channel and `FLAG_IMMUTABLE` `PendingIntent` keeping MCP relay / Team Create alive in background.
9. `crates/rostudio-android/build.rs` (deleted): Android crate build script emitting rerun-if-changed directives and NDK/Java link metadata.

## Tier 2: Mixed MIT-Baseline Files Containing GPL-3.0-Only Hunks

Strip all post-`620e581` upstream GPL hunks (or revert to MIT `620e581`) and reimplement cleanly from behavioral specs:
- **Networking (`crates/rostudio-net/`)**: `rupp.rs` (client header array, non-blocking send/poll), `writer.rs` & `replicator.rs` (separated sent/received shared-string dictionaries, compressed CFrame tag 13 + enum/struct wire codecs, partial-create deduplication), `matchmaker.rs` (cancellable cold polling with progress/logging), `tests/terrain_packets.rs`.
- **Plugin Host & Store (`src/plugin_host/`, `src/plugin_store/`)**: `source.rs` (deterministic built-in load order, model part decoding), `api_builtin.rs` (`CollabHighlights`), `widgets_ui.rs` (`core_object_at`, hidden-mark cap, `plugin_keys`, widget action routing), `api_toolbar.rs`, `api_widgets.rs`, `api_menus.rs`, `vm.rs` (`unload`), `ui_ribbon.rs`, `api_studio_service.rs` (ray-OBB/cylinder gizmo raycast), `tests.rs`, `plugin_store/mod.rs` (`InstalledMeta`, `remove_local`).
- **Core, Engine & GUI (`crates/rostudio-core/`, `crates/rostudio-engine/`)**: `mouse_lock.rs`, `gui_walk.rs` (safe font-size clamping, `CanvasGroup` postprocess, wrapped/scaled TextBox selection clip, rotated `ClipsDescendants` AABB), `gui.rs` (4-corner rounded paths/clipping, texture resampling), `gui_input.rs` (billboard canvas clearing, parent drag memo translation, disabled CoreScreenGui early-out), `runtime_ext.rs` (OBB intersection, sound events, layout roots, sibling sorting), `runtime.rs`, `ltypes.rs`, `domains/media.rs` (PCM cache), `studio_content.rs` (resumable `.part` downloads), `mesh.rs` (`CSGMDL` & >26-bone v4 skinned mesh chunks), `terrain.rs` (solid-only grid, scratch-buffered triangulation, exact dirty chunks), `doc.rs`, `assets.rs`, `api_stubs.rs` (regenerate from `api-dump.json`), `fbx.rs`, `bench.rs`.
- **Renderer & Player (`crates/rostudio-render/`, `crates/rostudio-player/`)**: `render.rs` (glass transparency slot transitions, cutout/terrain pipelines), `effects.rs` (VFX overdraw budget), `postfx.rs` (dynamic UBO capacity, no-depth pass), `scene.rs` (live glass/MaterialVariant updates), `lighting.rs`, `camera.rs` (reverse-Z), `shader.wgsl`, `lightgrid.rs`, `play.rs` (multi-client remotes, humanoid builder, respawn/kill), `game_view.rs` (cursor cmd, look grab, terrain chunk pumping), `play_npc.rs`, `play_humanoid.rs`, `play_worker.rs`, `play_game.rs`.
- **Editor App, UI & Cloud (`src/`, `crates/rostudio-account/`)**: `app.rs` (touch/pointer move coalescing, `open_path`, async dialogs, live part AABB), `export_3d.rs` & `import_studio.rs` (glTF/ZIP helpers), `cloud_ui.rs` (Open Cloud open, live script commit/loss, Manage Collaborators), `properties.rs` (Tags/Attributes/CFrame), `studio_settings.rs`, `native_loop.rs`, `color_editors.rs`, `asset_manager/{mod.rs,ui.rs}`, `studio_actions.rs`, `output_panel.rs`, `project_ui.rs`, `update.rs`, `viewport.rs`, `start_page.rs`, `rostudio-account/src/{cloud.rs,plugins.rs}`.

## Tier 3: Vendored Crate GPL-3.0-Only Patches (`vendor/`)

Revert and cleanly reimplement patches in 4 crates (the other 7 vendor crates have 0 GPL lines):
1. `vendor/egui/src/memory/mod.rs`: Sort non-tooltip popup layers above `Order::Foreground` dialogs at `end_pass()`.
2. `vendor/egui-wgpu/src/{winit.rs,renderer.rs}`: Runtime `PresentMode` atomic override; fast gamma shader entry point & redundant texture/scissor bind caching.
3. `vendor/egui_dock/src/widgets/dock_area/show/mod.rs`: Modal-open guard before registering floating title-bar / leaf tab-bar drag rects.
4. `vendor/luau0-src/{src/lib.rs,luau/CodeGen/src/CodeAllocator.cpp,luau/CodeGen/stub/lcodegen_unsupported.cpp}`: Android AArch64 icache flush (link `libclang_rt.builtins` or properly attributed LLVM `compiler-rt` Apache-2.0-with-LLVM-exception), 32-bit no-JIT 4-symbol stub, and release compiler flags.

## Tier 5: Non-GPL Legal & Attribution Fixes

1. Amend `LICENSE` Sections 1 & 6 to carve out pre-fork MIT baseline copyrights (`LICENSE-MIT`, `Copyright (c) 2026 rustudio contributors`) instead of claiming sole copyright over the entire repository.
2. Add attribution in `CREDITS.md` and an in-app **Open Source Licenses** modal for bundled Android GPU drivers (`Mesa Turnip`, `Mesa PanVK` — MIT; `libadrenotools` — BSD-2-Clause; `libshadowhook`/`libbytehook` — MIT), `LICENSE-MIT`, and MPL-2.0 source notices (`symphonia*`, `option-ext`).
3. Update `Cargo.toml` root description to trademark-neutral phrasing and replace `rbxassetid://6031280882` / `RuANIMATOR` in `assets/plugins/CameraShakify.luau`.
4. Enforce `cargo deny check licenses`, `cargo test --workspace`, and a 3-line normalized shingle check against `rustudio-org/rustudio` (`620e581..HEAD`) before merging to `main`.
