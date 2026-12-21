# Changelog

## [0.0.2] - In Development

### Workspace interaction overhaul — final polish pass
- Added a ribbon-tab visibility system: long-press/right-click a tab to hide it, and use the Quick Add (+) menu to restore individual tabs or show all. Hidden-tab choices are saved to the user's Ro-Studio config and survive relaunches.
- Hidden tabs are omitted from the visible tab strip and its width calculation; editor commands remain available through their existing menus and action paths. Quick Add exposes Dock All Windows, Reset Workspace Layout, Floating Mobile Windows, and shortcuts for Assistant, Toolbox, File Sync, Activity History, and Asset Manager.
- Added a persistent Compact Quick Actions preference. When disabled, the collapsed ribbon hides its tab-specific action buttons but keeps the expand control available.
- Added individual collapsed-ribbon command visibility controls to Quick Add, with a Restore All Quick Actions option. Hidden command choices are saved to user config, validated against a known-action allowlist, and affect only the compact quick-action strip (full ribbon commands and other action paths remain intact).
- Ribbon expanded/collapsed preference now persists across launches, including explicit expand/collapse toolbar actions; script-mode auto-collapse remains transient and does not overwrite the user's preference.
- Quick Add's expanded settings/shortcut list is now inside a bounded vertical scroll area (460 pt max height) so its many customization rows remain usable on phone-sized viewports.
- Quick Add now surfaces the current Docked or Floating workspace mode as a clear mode row, alongside Dock All and Reset Layout actions, using the existing floating-window preference/action rather than a separate conflicting setting.
- Added a clearly labeled Panels · Quick Switch section to the launcher so panel open/toggle shortcuts are easier to find in the longer menu.
- Final customization polish: added a single restore-defaults command for hidden ribbon tabs and compact quick actions, alongside the individual restore controls, giving users a quick recovery path after workspace tuning.
- Added adaptive roomy floating-panel placement for narrow phone workspaces: panels open near-full-width and substantially taller instead of using cramped desktop side columns; windows still support drag, resize, collapse, and overlap/focus behavior.
- Added a regression test for narrow-screen panel width, usable height, and bounds containment.
- Enlarged floating-window corner resizing on touch devices to a 36 pt grab zone positioned outside the editor body, making it easier to resize without covering content; added a regression assertion.
- Added UiState regression tests for quick-action hide/show/reset and unknown-command rejection.
- Added UiState helpers and regression tests for hide/show/reset behavior; the config loader accepts only known tab names and ignores invalid entries.
- Improved floating window touch target sizes and title-bar ergonomics in the prior commits.
- Final polish pass is complete for the implemented ribbon, Quick Add, and floating-window customization controls. The compact contextual action dock and a broader alternate workspace shell are separate future architecture work, not represented as shipped here.
- Build/test status is unverified; no Android APK or on-device validation is claimed.

### UI implementation progress
- Restyled floating window surfaces, focus borders, title bars, and active-window accent rails.
- Improved Android touch ergonomics: 54 pt title bars and larger title-bar Minimize / Dock / Close hit regions.
- Added regression assertions for touch target dimensions and title-bar control non-overlap.
- Existing ribbon collapse and View/Window panel visibility controls hide broad UI areas; per-command collapsed-action visibility is now implemented, while a dedicated compact action dock remains planned.
- No Android build or on-device validation is claimed.

### Planned (not implemented yet)
- Add selectable Floating Workspace alongside existing Desktop Workspace.
- Add an original touch-first panel system, compact tool launcher, workspace mode persistence, and panel visibility/position controls.
- Keep the current desktop UI as an explicit alternate mode and preserve editor state when switching.
- Update Android version metadata to 0.0.2.
- Clarify Rustudio attribution, GPL distribution obligations, and the need to audit license compatibility.

### Status
- This branch currently contains the workspace redesign specification, not the implemented workspace UI or mode switch.
- License documentation was clarified to avoid implying project-level terms can override upstream GPL or third-party notices.
- No APK build or device test is claimed.


All notable changes to **Ro-Studio** are documented in this file.

## [0.0.1] - Unreleased (Pre-Public Baseline)

### Added
- **Obsidian AMOLED UI**: Full dark AMOLED interface with bundled `Plus Jakarta Sans` UI typography, calligraphic `Great Vibes` `"Ro-Studio"` wordmarks, and Gothic cursive `"Ro"` adaptive app icon.
- **Full-Screen Setup & Loading Experience**: Full-screen Obsidian first-run bootstrapper with a GPU bilinear-filtered drifting Gaussian white ambient background glow and rounded shimmer progress bar.
- **Centered Roblox Account Modal Dialog**: Dedicated Obsidian modal dialog for Browser Quick Sign-In, `.ROBLOSECURITY` cookie authentication, live account/places loading indicators, avatar & user ID details, and saved account switching.
- **4-ABI Android Packaging**: Automated release-signed APK builds for `arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`, and `universal` targeting Android API 35 (Android 10–15).
- **Desktop-Grade Android Input & Accessibility**: Native pointer capture, raw mouse deltas, hardware keyboard routing, and Android NDK screen-awareness accessibility bridge.
- **Ro-Studio Source-Available License (v1.0)**: Anti-monetization, direct-link-only, anti-rebrand license with full support for proprietary third-party SDKs (including Discord SDK).
