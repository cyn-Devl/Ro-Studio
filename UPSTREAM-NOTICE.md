# Upstream Rustudio Notice and Distribution Checklist

Ro-Studio is a modified fork/derivative of Rustudio, upstream repository:
https://github.com/rustudio-org/rustudio

Upstream Rustudio is licensed under GNU GPL version 3.0 only (GPL-3.0-only). Preserve the upstream copyright/license notices in source files and include the full GPL-3.0 text in this repository. Ro-Studio modifications should be clearly identified and dated. See README.md and CREDITS.md.

## Release checklist (not legal clearance)

Before publishing APKs or other binaries, verify:
- [ ] The exact source commit used for the release is available to recipients in a GPL-compliant way, including all corresponding source and scripts needed to build/install/run/modify the release, as applicable under GPL-3.0.
- [ ] The GPL-3.0 license text and existing copyright, license, and warranty notices are included with source and binary distributions.
- [ ] Source files copied or derived from upstream retain their original headers/notices; modifications are clearly marked.
- [ ] Third-party dependencies, vendored crates, fonts, icons, media, and assets have their own correct licenses and notices; GPL does not replace those licenses.
- [ ] The release does not impose extra restrictions that conflict with GPL rights, including proprietary/source-available terms over the GPL-covered combined work.
- [ ] The APK's legal notices / About screen provide a convenient way to view the GPL and source location, as applicable.
- [ ] The build pipeline, signing, JNI/native libraries, and APK packaging are reviewed for corresponding-source and license compliance.
- [ ] Any Roblox-origin assets or trademarks are handled only in ways authorized by their applicable terms.

This checklist is not a guarantee of compliance or protection from claims. It does not replace a source-level provenance audit or legal advice. No software license or notice can guarantee that a project will not be sued.
