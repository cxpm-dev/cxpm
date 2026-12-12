#!/usr/bin/env python3
"""Turn vcpkg ports into cxpm registry recipes (a maintainer tool).

    scripts/import-vcpkg.py cjson tinyxml2 ...          # these ports
    scripts/import-vcpkg.py --ref <vcpkg commit> ...    # a fixed vcpkg version

Reads ports/<name>/{vcpkg.json,portfile.cmake,usage} straight from GitHub (no
vcpkg checkout) and writes registry/index/<name>.toml plus a smoke test in
registry/tests/<name>.cpp. Conservative on purpose: only ports that download a
GitHub archive with no patches and build with plain CMake; everything else is
skipped with the reason. The SHA-512 vcpkg recorded is reused, so nothing is
downloaded. Then verify the new recipes with the "Registry check" workflow.
"""

import argparse
import json
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INDEX = ROOT / "registry" / "index"
TESTS = ROOT / "registry" / "tests"
RAW = "https://raw.githubusercontent.com/microsoft/vcpkg/{ref}/ports/{port}/{file}"

# vcpkg's own build helpers, not libraries.
HOST_TOOLS = {"vcpkg-cmake", "vcpkg-cmake-config", "vcpkg-cmake-get-vars", "vcpkg-pkgconfig-get-modules"}
# Options cxpm sets itself, or that only make sense inside vcpkg.
DROPPED_OPTIONS = re.compile(r"-D(BUILD_SHARED_LIBS|CMAKE_INSTALL_\w+|CMAKE_DEBUG_POSTFIX|VCPKG_\w+)=")


class Skip(Exception):
    pass


def fetch(ref: str, port: str, name: str) -> str | None:
    url = RAW.format(ref=ref, port=port, file=name)
    try:
        with urllib.request.urlopen(url, timeout=30) as r:
            return r.read().decode()
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise


def resolve_ref(ref: str) -> str:
    """A branch name -> its commit, so recipes say exactly where they came from."""
    if re.fullmatch(r"[0-9a-f]{40}", ref):
        return ref
    out = subprocess.run(
        ["git", "ls-remote", "https://github.com/microsoft/vcpkg", ref],
        capture_output=True, text=True, check=True,
    ).stdout.split()
    if not out:
        sys.exit(f"vcpkg has no ref `{ref}`")
    return out[0]


def call_block(text: str, function: str) -> list[str] | None:
    """The arguments of the first `function(...)` call, as tokens."""
    m = re.search(rf"^\s*{function}\s*\(", text, re.MULTILINE)
    if not m:
        return None
    depth, i = 1, m.end()
    while depth and i < len(text):
        depth += {"(": 1, ")": -1}.get(text[i], 0)
        i += 1
    body = re.sub(r"#[^\n]*", "", text[m.end() : i - 1])
    return [t.strip('"') for t in re.findall(r'"[^"]*"|[^\s"]+', body)]


def keyword_values(tokens: list[str], key: str, keys: set[str]) -> list[str]:
    """Values after `key` up to the next keyword."""
    if key not in tokens:
        return []
    out = []
    for t in tokens[tokens.index(key) + 1 :]:
        if t in keys:
            break
        out.append(t)
    return out


def semver(manifest: dict) -> str:
    for field in ("version", "version-semver"):
        if field in manifest:
            parts = manifest[field].split(".")
            if len(parts) > 3 or not all(p.isdigit() for p in parts):
                raise Skip(f"version `{manifest[field]}` isn't x.y.z")
            parts += ["0"] * (3 - len(parts))
            return ".".join(str(int(p)) for p in parts)
    if "version-date" in manifest:
        y, m, d = manifest["version-date"].split("-")[:3]
        return f"{int(y)}.{int(m)}.{int(d)}"
    raise Skip("no numeric version")


def convert(ref: str, port: str, known: set[str]) -> tuple[str, str]:
    manifest_text = fetch(ref, port, "vcpkg.json")
    portfile = fetch(ref, port, "portfile.cmake")
    if manifest_text is None or portfile is None:
        raise Skip("no such port")
    manifest = json.loads(manifest_text)
    usage = fetch(ref, port, "usage") or ""

    if "supports" in manifest and re.search(r"!(windows|linux|osx)\b", manifest["supports"]):
        raise Skip(f"vcpkg supports only `{manifest['supports']}`")
    for bad in ("vcpkg_from_gitlab", "vcpkg_from_git(", "vcpkg_from_sourceforge",
                "vcpkg_extract_source_archive", "CMAKE_CURRENT_LIST_DIR}/CMakeLists"):
        if bad in portfile:
            raise Skip(f"portfile uses {bad.strip('(')} (other sources or custom build files)")
    # Downloads other than patch files mean extra sources.
    for filename in re.findall(r"FILENAME\s+\"?([^\s\")]+)", portfile):
        if not filename.endswith((".patch", ".diff")):
            raise Skip(f"downloads `{filename}` besides the source")
    # vcpkg's patches mostly adapt packaging to vcpkg; cxpm builds without them
    # and the registry check decides whether that works.
    patched = "PATCHES" in portfile
    if portfile.count("vcpkg_from_github") != 1:
        raise Skip("not exactly one vcpkg_from_github")

    version = semver(manifest)
    gh = call_block(portfile, "vcpkg_from_github")
    keys = {"OUT_SOURCE_PATH", "REPO", "REF", "SHA512", "HEAD_REF", "PATCHES", "FILE_DISAMBIGUATOR", "AUTHORIZATION_TOKEN", "GITHUB_HOST"}
    repo = keyword_values(gh, "REPO", keys)
    git_ref = keyword_values(gh, "REF", keys)
    sha512 = keyword_values(gh, "SHA512", keys)
    if len(repo) != 1 or len(git_ref) != 1 or len(sha512) != 1:
        raise Skip("unusual vcpkg_from_github")
    raw_version = manifest.get("version") or manifest.get("version-semver") or manifest.get("version-date", "")
    git_ref = git_ref[0].replace("${VERSION}", raw_version)
    if "$" in git_ref:
        raise Skip(f"REF `{git_ref}` uses variables")

    configure = call_block(portfile, "vcpkg_cmake_configure")
    if configure is None:
        raise Skip("doesn't build with vcpkg_cmake_configure")
    ckeys = {"SOURCE_PATH", "OPTIONS", "OPTIONS_RELEASE", "OPTIONS_DEBUG", "MAYBE_UNUSED_VARIABLES",
             "WINDOWS_USE_MSBUILD", "NO_CHARSET_FLAG", "DISABLE_PARALLEL_CONFIGURE", "GENERATOR",
             "LOGFILE_BASE", "Z_CMAKE_GET_VARS_USAGE"}
    args = [o for o in keyword_values(configure, "OPTIONS", ckeys) + keyword_values(configure, "OPTIONS_RELEASE", ckeys)
            if o.startswith("-D") and "$" not in o and not DROPPED_OPTIONS.match(o)]

    deps = []
    for d in manifest.get("dependencies", []):
        name = d if isinstance(d, str) else d.get("name")
        if isinstance(d, dict) and (d.get("host") or "platform" in d):
            if name in HOST_TOOLS or d.get("host"):
                continue
            raise Skip(f"dependency `{name}` only on some platforms")
        if name in HOST_TOOLS:
            continue
        if name not in known:
            raise Skip(f"needs `{name}`, which isn't in the registry")
        deps.append(name)

    found = re.search(r"find_package\(\s*([\w.+-]+)((?:\s+\w+)*)\s*\)", usage)
    targets = re.search(r"target_link_libraries\(\s*main\s+(?:PRIVATE|PUBLIC|INTERFACE)\s+([^)]*)\)", usage)
    target_list = []
    if found and targets:
        package = found.group(1)
        find_args = [w for w in found.group(2).split() if w in ("CONFIG", "MODULE")]
        target_list = [t for t in targets.group(1).split() if "$" not in t and "<" not in t]
    else:
        # No usage file: the CMake package vcpkg fixes up (its folder name has
        # the exact spelling, e.g. lib/cmake/cJSON); cxpm finds the targets.
        fixup = call_block(portfile, "vcpkg_cmake_config_fixup")
        if fixup is None:
            raise Skip("installs no CMake package")
        fkeys = {"PACKAGE_NAME", "CONFIG_PATH", "TOOLS_PATH", "DO_NOT_DELETE_PARENT_CONFIG_PATH", "NO_PREFIX_CORRECTION"}
        config_path = keyword_values(fixup, "CONFIG_PATH", fkeys)
        package_name = keyword_values(fixup, "PACKAGE_NAME", fkeys)
        last = config_path[0].rstrip("/").split("/")[-1] if config_path else ""
        if package_name and "$" not in package_name[0]:
            package = package_name[0]
        elif last and "$" not in last and last.lower() not in ("cmake", "lib", "share"):
            package = last
        else:
            # A generic folder (`CONFIG_PATH cmake`) says nothing; the port
            # name is the best guess, and check-registry.sh verifies it.
            package = port
        find_args = ["CONFIG"]

    if package.startswith("unofficial-"):
        raise Skip(f"`{package}` is a package name only vcpkg provides")

    description = manifest.get("description", port)
    if isinstance(description, list):
        description = description[0]
    description = description.replace('"', "'").strip().split("\n")[0][:120]

    q = lambda xs: "[" + ", ".join(json.dumps(x) for x in xs) + "]"
    lines = [
        f"# Imported from vcpkg (ports/{port} at {ref[:12]}) by scripts/import-vcpkg.py.",
        f'name = "{port}"',
        f'description = "{description}"',
    ]
    if manifest.get("homepage"):
        lines.append(f'homepage = "{manifest["homepage"]}"')
    lines.append(f'cmake-package = "{package}"')
    if find_args:
        lines.append(f"cmake-find-args = {q(find_args)}")
    if target_list:
        lines.append(f"cmake-targets = {q(target_list)}")
    if patched:
        lines.append("# vcpkg patches this port; cxpm builds it unpatched.")
    lines += ["", "[[version]]", f'version = "{version}"',
              f'url = "https://github.com/{repo[0]}/archive/{git_ref}.tar.gz"', f'sha512 = "{sha512[0]}"']
    if args:
        lines.append(f"cmake-args = {q(args)}")
    if deps:
        lines.append("dependencies = { " + ", ".join(f'{d} = "*"' for d in deps) + " }")
    recipe = "\n".join(lines) + "\n"
    test = (
        f"// Smoke test for {port} (imported from vcpkg): builds and links the package.\n"
        "#include <iostream>\n"
        f'int main() {{ std::cout << "{port} ok\\n"; }}\n'
    )
    return recipe, test


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("ports", nargs="+")
    ap.add_argument("--ref", default="master", help="vcpkg branch or commit (default: master)")
    a = ap.parse_args()
    ref = resolve_ref(a.ref)
    known = {p.stem for p in INDEX.glob("*.toml")} | set(a.ports)
    written, skipped = [], []
    for port in a.ports:
        if (INDEX / f"{port}.toml").exists():
            skipped.append((port, "already in the registry"))
            continue
        try:
            recipe, test = convert(ref, port, known)
        except Skip as e:
            skipped.append((port, str(e)))
            known.discard(port)
            continue
        (INDEX / f"{port}.toml").write_text(recipe)
        (TESTS / f"{port}.cpp").write_text(test)
        written.append(port)
    for port in written:
        print(f"imported {port}")
    for port, why in skipped:
        print(f"skipped  {port}: {why}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
