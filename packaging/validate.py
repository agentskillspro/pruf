#!/usr/bin/env python3
"""Check the manifests packaging/render.py wrote, before anything is published.

    python3 packaging/validate.py <manifests-dir> <version>

- winget: each manifest against Microsoft's 1.6.0 JSON schemas;
- Scoop: the manifest against Scoop's schema;
- every manifest names this version, points at this release's assets, and
  carries a 64-hex-digit sha256;
- AUR: .SRCINFO agrees with PKGBUILD's version and checksums.

Needs `jsonschema` and `pyyaml`. packaging/test-local.sh also builds,
installs and tests the Homebrew formula and the AUR package in containers.
"""

import json
import pathlib
import re
import sys
import urllib.request

import jsonschema
import yaml

WINGET = "https://raw.githubusercontent.com/microsoft/winget-cli/master/schemas/JSON/manifests/v1.6.0/manifest.{}.1.6.0.json"
SCOOP = "https://raw.githubusercontent.com/ScoopInstaller/Scoop/master/schema.json"
SHA = re.compile(r"\b[0-9a-fA-F]{64}\b")

problems: list[str] = []


def fetch(url: str) -> dict:
    with urllib.request.urlopen(url, timeout=30) as r:
        return json.load(r)


def schema_check(schema: dict, doc, label: str) -> None:
    cls = jsonschema.validators.validator_for(schema)
    for e in cls(schema).iter_errors(doc):
        problems.append(f"{label}: {e.message}")


def main() -> None:
    out, version = pathlib.Path(sys.argv[1]), sys.argv[2].removeprefix("v")
    release = f"https://github.com/agentskillspro/pruf/releases/download/v{version}/"

    wdir = out / f"winget/manifests/a/AgentSkillsPro/pruf/{version}"
    for name, kind in [
        ("AgentSkillsPro.pruf.yaml", "version"),
        ("AgentSkillsPro.pruf.installer.yaml", "installer"),
        ("AgentSkillsPro.pruf.locale.en-US.yaml", "defaultLocale"),
    ]:
        doc = yaml.safe_load((wdir / name).read_text())
        schema_check(fetch(WINGET.format(kind)), doc, f"winget {name}")
        if doc.get("PackageVersion") != version:
            problems.append(f"winget {name}: PackageVersion {doc.get('PackageVersion')}")

    scoop = json.loads((out / "scoop/bucket/pruf.json").read_text())
    schema_check(fetch(SCOOP), scoop, "scoop pruf.json")
    if scoop["version"] != version:
        problems.append(f"scoop: version {scoop['version']}")

    formula = (out / "homebrew/Formula/pruf.rb").read_text()
    pkgbuild = (out / "aur/PKGBUILD").read_text()
    srcinfo = (out / "aur/.SRCINFO").read_text()
    if f'version "{version}"' not in formula:
        problems.append("homebrew: wrong version")
    if f"pkgver={version}\n" not in pkgbuild or f"pkgver = {version}\n" not in srcinfo:
        problems.append("aur: wrong version")

    texts = {
        "homebrew": formula,
        "scoop": json.dumps(scoop),
        "winget": (wdir / "AgentSkillsPro.pruf.installer.yaml").read_text(),
        "aur": pkgbuild,
    }
    for label, text in texts.items():
        urls = re.findall(r"https://github\.com/agentskillspro/pruf/releases/download/[^\s\"']+", text)
        if not urls:
            problems.append(f"{label}: no release URLs")
        for u in urls:
            if "$version" in u:  # Scoop's autoupdate template
                continue
            if not u.startswith(release):
                problems.append(f"{label}: {u} isn't this release's asset")
        if not SHA.search(text):
            problems.append(f"{label}: no sha256")
    for sha in SHA.findall(pkgbuild):
        if sha not in srcinfo:
            problems.append(f"aur: .SRCINFO is missing checksum {sha}")

    if problems:
        print("\n".join(f"- {p}" for p in problems))
        sys.exit(1)
    print(f"pruf {version}: homebrew, scoop, winget and aur manifests are valid")


if __name__ == "__main__":
    main()
