#!/usr/bin/env python3
"""Conservative source audit for GPL notices and Rustudio upstream fingerprints.

This tool reports candidates; it does not delete code or determine legal status.
Review each match against the corresponding upstream file and its license.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SCAN_ROOTS = (ROOT / "src", ROOT / "crates", ROOT / "vendor")
TEXT_EXTENSIONS = {".rs", ".c", ".h", ".cpp", ".cc", ".hpp", ".toml", ".md", ".txt", ".luau", ".lua"}
GPL_PATTERNS = [
    re.compile(r"GNU GENERAL PUBLIC LICENSE", re.I),
    re.compile(r"SPDX-License-Identifier:\s*GPL-", re.I),
    re.compile(r"SPDX-License-Identifier:\s*AGPL-", re.I),
    re.compile(r"SPDX-License-Identifier:\s*LGPL-", re.I),
    re.compile(r"licensed under the GNU (Affero )?General Public License", re.I),
]
UPSTREAM_PATTERNS = [
    re.compile(r"rustudio-org/rustudio", re.I),
    re.compile(r"Copyright.{0,80}Rustudio", re.I),
]

def main():
    matches = []
    for base in SCAN_ROOTS:
        if not base.exists():
            continue
        for path in base.rglob("*"):
            if not path.is_file() or path.suffix.lower() not in TEXT_EXTENSIONS:
                continue
            try:
                lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
            except OSError:
                continue
            for number, line in enumerate(lines, 1):
                if any(pattern.search(line) for pattern in GPL_PATTERNS):
                    matches.append((path.relative_to(ROOT), number, "GPL license marker", line.strip()))
                elif any(pattern.search(line) for pattern in UPSTREAM_PATTERNS):
                    matches.append((path.relative_to(ROOT), number, "upstream attribution/fingerprint", line.strip()))
    if not matches:
        print("No obvious GPL headers or Rustudio upstream fingerprints found in scanned text files.")
        print("This is not proof of code originality; compare source history and file contents too.")
        return 0
    print("POTENTIAL MATCHES — manually verify against upstream and preserve required notices:")
    for path, number, kind, line in matches:
        print(f"{path}:{number}: [{kind}] {line}")
    print(f"\n{len(matches)} candidate line(s). No files were changed by this audit.")
    return 1

if __name__ == "__main__":
    sys.exit(main())
