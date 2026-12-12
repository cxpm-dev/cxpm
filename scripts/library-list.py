#!/usr/bin/env python3
"""Write the docs' library list page from registry/index/*.toml.

    scripts/library-list.py site/docs/src/library-list.md
"""
import pathlib
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMES = {"windows": "Windows", "macos": "macOS", "linux": "Linux",
         "mingw": "Windows with MinGW", "msvc": "Windows with clang"}


def version_key(v):
    return tuple(int(p) if p.isdigit() else 0 for p in v.split("-")[0].split("."))


def row(pkg):
    newest = max(pkg["version"], key=lambda r: version_key(r["version"]))
    not_on = [NAMES[k] for k in NAMES if newest.get(k, {}).get("unsupported")]
    note = "not on " + ", ".join(not_on) if not_on else ""
    desc = " ".join(pkg["description"].split()).replace("|", "\\|")
    if len(desc) >= 118 and desc[-1] not in ".)!":
        desc = desc.rsplit(" ", 1)[0] + " …"
    return f"| `{pkg['name']}` | {newest['version']} | {desc} | {note} |"


def main(out):
    pkgs = [tomllib.loads(p.read_text(encoding="utf-8"))
            for p in sorted((ROOT / "registry/index").glob("*.toml"))]
    lines = [
        "# Library list",
        "",
        f"{len(pkgs)} libraries you can add by name. Search this page, or run "
        "`cxpm search <word>`.",
        "",
        "```sh",
        "cxpm add <name>",
        "```",
        "",
        "Not listed? Most libraries on GitHub work anyway: "
        "[Any other library](add-a-library.md#any-other-library).",
        "",
        "| Library | Newest | What it is | Notes |",
        "|---|---|---|---|",
        *(row(p) for p in pkgs),
        "",
    ]
    pathlib.Path(out).write_text("\n".join(lines), encoding="utf-8")


if __name__ == "__main__":
    main(sys.argv[1])
