#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES.txt: every crate linked into the Linux build with
the license it is used under and its copyright notice. Reads only what cargo
has already downloaded. Run again after a change of dependencies."""

import collections
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "x86_64-unknown-linux-gnu"
# The first one a crate offers is the one it is used under.
PREFERRED = [
    "MIT", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "Unicode-3.0",
    "LicenseRef-Slint-Royalty-free-2.0", "Apache-2.0", "CC0-1.0", "Unlicense",
]
FILES = {
    "MIT": r"mit", "Apache-2.0": r"apache", "Zlib": r"zlib", "Unicode-3.0": r"unicode",
    "BSD-2-Clause": r"bsd", "BSD-3-Clause": r"bsd", "ISC": r"isc", "0BSD": r"0bsd",
    "LicenseRef-Slint-Royalty-free-2.0": r"royalty-free",
}


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def chosen(expression):
    """All licenses that apply: one of each OR, every part of an AND."""
    parts = re.split(r"\s+AND\s+", expression.replace("/", " OR "))
    result = []
    for part in parts:
        offered = [x.strip("() ") for x in re.split(r"\s+OR\s+", part)]
        best = [p for p in PREFERRED if p in offered]
        if not best:
            sys.exit(f"no accepted license in: {expression}")
        result.append(best[0])
    return result


def texts(folder, license_id):
    found = [
        p for p in [*folder.iterdir(), *(folder / "LICENSES").glob("*")]
        if p.is_file() and re.match(r"(licen[sc]e|copying|copyright|notice|unlicense)", p.name + p.parent.name, re.I)
        or p.is_file() and p.parent.name == "LICENSES"
    ]
    named = [p for p in found if re.search(FILES.get(license_id, "$^"), p.name, re.I)]
    general = [p for p in found if not any(re.search(f, p.name, re.I) for f in FILES.values())]
    return [p.read_text(errors="replace").strip() for p in sorted(named or general)]


def main():
    linked = set()
    for line in cargo("tree", "--locked", "--workspace", "-e", "normal", "--target", TARGET,
                      "--prefix", "none", "--format", "{p}").splitlines():
        if not line.strip():
            continue
        name, version = line.split()[:2]
        linked.add((name, version.lstrip("v")))
    packages = [
        p for p in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]
        if (p["name"], p["version"]) in linked and p["source"]
    ]
    packages.sort(key=lambda p: (p["name"], p["version"]))

    by_text = collections.defaultdict(list)
    missing = []
    out = [
        "KITT System Doctor: licenses of other people's work in this program",
        "",
        "Based on rproc, Copyright (c) 2026 Trystan Sarrade, MIT license; see LICENSE.",
        f"The Linux build links the {len(packages)} crates below. Written by scripts/third_party.py.",
        "",
    ]
    for p in packages:
        ids = chosen(p["license"])
        label = f"{p['name']} {p['version']}"
        out.append(f"{label}: {' AND '.join(ids)}  {p['repository'] or ''}".rstrip())
        for i in ids:
            found = texts(pathlib.Path(p["manifest_path"]).parent, i)
            for text in found:
                by_text[text].append(label)
            if not found:
                missing.append((label, i, ", ".join(p["authors"]) or "authors not named"))
    out += ["", "Crates that ship no license file; the standard text of the license applies:"]
    out += [f"  {label}: {i}, {authors}" for label, i, authors in missing]
    for text, users in by_text.items():
        out += ["", "=" * 78, "Applies to: " + ", ".join(dict.fromkeys(users)), "-" * 78, "", text]
    (ROOT / "THIRD-PARTY-LICENSES.txt").write_text("\n".join(out) + "\n")
    print(f"{len(packages)} crates, {len(by_text)} texts, {len(missing)} without a file")


main()
