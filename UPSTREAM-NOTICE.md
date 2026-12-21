# Upstream Rustudio Notice and Distribution Checklist

Ro-Studio is a modified fork/derivative of Rustudio, upstream repository:
https://github.com/rustudio-org/rustudio

Upstream Rustudio is licensed under GNU GPL version 3.0 only (GPL-3.0-only). Preserve the upstream copyright/license notices in source files and include the full GPL-3.0 text in this repository. Ro-Studio modifications should be clearly identified and dated. See README.md and CREDITS.md.

## Release checklist (not legal clearance)

Before publishing APKs or other binaries, verify:
- [ ] Exact release source is made available to recipients in a GPL-compliant way, including corresponding source and build/install/run/modify scripts as applicable.
- [ ] GPL-3.0 text and copyright, license, and warranty notices accompany source and binary distributions as required.
- [ ] Derived source retains upstream headers/notices; changes are clearly marked.
- [ ] Third-party dependencies, vendored crates, fonts, icons, media, and assets retain their own correct licenses/notices.
- [ ] No extra restrictions conflict with GPL rights, including proprietary/source-available terms over GPL-covered combined work.
- [ ] APK legal notices / About screen offer access to the GPL and source location as applicable.
- [ ] Build pipeline, signing, JNI/native libraries, and APK packaging are reviewed for corresponding-source obligations.
- [ ] Roblox-origin assets/trademarks are used only as authorized.

This checklist is not a guarantee of compliance or protection from claims. It does not replace a source provenance audit or legal advice. No notice can guarantee that a project will not be sued.
