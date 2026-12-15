#!/usr/bin/env python3
"""Assemble the JLVI Linux archive (JLVI-<version>-linux-x86_64.tar.gz).

Same layer files as the Windows archive (jlvi.exe unchanged, shader-replace/ with nvidia-od/, licenses/, LICENSE,
scripts/get-runtimes.ps1, README.md, CHANGELOG.md, QUICKSTART.md, BUILD.txt), plus the launcher built for Linux
(launcher/jlvi-lanceur, launcher/jlvi-launcher), the scripts of linux/ and LINUX.md.

Closed list of files, never a whole folder. Links refused. Reproducible tar (USTAR, fixed date, uid/gid 0, modes set
here: 755 for scripts and launcher binaries, 644 otherwise; LF line endings for .sh). The archive is read back and
checked before it replaces the output. Leak check (user name, computer name, personal folders) on every file, and the
publication word check on the texts.

Adapted from vodka v0.7.5 linux/package.py (GPL-3.0-or-later). Run with: python -I linux/package.py ...
"""

import argparse
import gzip
import hashlib
import io
import os
import re
import stat
import sys
import tarfile
import tempfile
from pathlib import Path

SHADOW = "191ecaed66eea3b1.compute.dxil"
SHADER_SOURCE = re.compile(r"([0-9a-f]{16}\.(?:compute|pixel|vertex|mesh))\.(hlsl|views|interface)")
LAYER_COPIES = {
    "LICENSE": "LICENSE",
    "scripts/get-runtimes.ps1": "scripts/get-runtimes.ps1",
    "licenses/D3D12MA-LICENSE.txt": "crates/larp-gpu/d3d12ma/LICENSE.txt",
    "licenses/D3D12MA-NOTICES.txt": "crates/larp-gpu/d3d12ma/NOTICES.txt",
    "licenses/VI-Ultrawide-CREDITS.txt": "crates/larp-ultrawide/CREDITS.txt",
    "licenses/fast-bcpack-NOTICES.txt": "crates/larp-formats/fast-bcpack-NOTICES.txt",
}
SCRIPTS = ("common.sh", "run.sh", "setup.sh", "desktop-entry.sh")
BINARIES = ("jlvi-lanceur", "jlvi-launcher")
GAME_WORDS = ("gta", "grand theft", "rockstar", "take-two", "take two", "leonida", "vice city")
LURE_WORDS = ("installer", "unlocked", "full game", "repack", "free download", "working 100")
STRICT_TEXTS = ("README.md", "CHANGELOG.md", "QUICKSTART.md", "BUILD.txt", "LINUX.md", "linux/README.md",
                "launcher/version.txt")


def checked(path: Path, *, directory: bool = False) -> Path:
    info = path.lstat()
    if stat.S_ISLNK(info.st_mode) or (
        os.name == "nt" and getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError(f"link or reparse point refused: {path}")
    if directory:
        if not stat.S_ISDIR(info.st_mode):
            raise ValueError(f"expected a directory: {path}")
    elif not stat.S_ISREG(info.st_mode) or not info.st_size:
        raise ValueError(f"expected a non-empty regular file: {path}")
    return path


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def is_elf_x86_64(blob: bytes) -> bool:
    return (len(blob) > 64 and blob[:7] == b"\x7fELF\x02\x01\x01"
            and blob[16:18] in (b"\x02\x00", b"\x03\x00") and blob[18:20] == b"\x3e\x00")


def retired(layer: Path) -> set[str]:
    text = (layer / "crates/larp-gpu/src/retired_shaders.rs").read_text(encoding="utf-8")
    text = re.sub(r"//.*$", "", text, flags=re.M)
    blocks = re.findall(r"^[ \t]*const RETIRED:\s*&\[&str\]\s*=\s*&\[(.*?)\];", text, flags=re.M | re.S)
    if len(blocks) != 1:
        raise ValueError("one RETIRED list expected in retired_shaders.rs")
    names = set()
    for entry in filter(None, (e.strip() for e in blocks[0].split(","))):
        match = re.fullmatch(r'"([0-9a-f]{16}\.(?:compute|pixel|vertex|mesh))"', entry)
        if not match:
            raise ValueError(f"invalid RETIRED entry: {entry}")
        names.add(match.group(1))
    return names


def shaders(layer: Path) -> dict[str, Path]:
    """Compiled replacement shaders, chosen like the Windows archive: sources minus RETIRED, outputs fresh."""
    sources = checked(layer / "shaders/replace", directory=True)
    outputs = checked(layer / "target/shader-replace", directory=True)
    excluded = retired(layer)
    includes = [p for p in (layer / "shaders").rglob("*") if p.suffix in (".hlsli", ".h") and p.is_file()]
    newest_include = max((p.stat().st_mtime for p in includes), default=0)
    files: dict[str, Path] = {}
    for source in sorted(sources.iterdir()):
        match = SHADER_SOURCE.fullmatch(source.name)
        if not match or match.group(1) in excluded:
            continue
        name = f"{match.group(1)}.dxil" if match.group(2) == "hlsl" else source.name
        for variant in ([name, f"nvidia-od/{name}"] if name == SHADOW else [name]):
            output = checked(outputs / variant)
            if match.group(2) == "hlsl":
                fresh = output.stat().st_mtime >= max(source.stat().st_mtime, newest_include)
                if output.stat().st_size < 32 or not fresh:
                    raise ValueError(f"shader output missing, short or older than its source: {output}")
            elif sha256(output.read_bytes()) != sha256(source.read_bytes()):
                raise ValueError(f"shader metadata differs from its source: {output}")
            files[f"shader-replace/{variant}"] = output
    if SHADOW in files and sha256(files[f"shader-replace/nvidia-od/{SHADOW}"].read_bytes()) == sha256(
            files[f"shader-replace/{SHADOW}"].read_bytes()):
        raise ValueError("nvidia-od variant identical to the optimised shader")
    if f"shader-replace/nvidia-od/{SHADOW}" not in files:
        raise ValueError("nvidia-od shadow variant missing")
    return files


def personal_patterns() -> list[str]:
    # Build machine folders (Windows and the Linux build user), and the names of this session.
    patterns = ["C:\\Users\\", "C:/Users/", "D:\\larp", "D:/larp", "/home/constructeur", "/root/jlvi", "/mnt/c/",
                "/mnt/d/"]
    for name in ("USERNAME", "USER", "COMPUTERNAME", "HOSTNAME"):
        value = os.environ.get(name, "")
        if len(value) >= 3:
            patterns.append(value)
    return patterns


def leaks(blob: bytes, patterns: list[str]) -> list[str]:
    found = []
    latin = blob.decode("latin-1").lower()
    utf16 = [blob[i:].decode("utf-16-le", errors="ignore").lower() for i in (0, 1)]
    for pattern in patterns:
        needle = pattern.lower()
        utf8 = pattern.encode("utf-8").decode("latin-1").lower()
        if utf8 in latin or any(needle in text for text in utf16):
            found.append(pattern)
    return found


def words(text: str) -> list[str]:
    lower = text.lower()
    return [w for w in GAME_WORDS + LURE_WORDS if w in lower]


def tar_file(archive: tarfile.TarFile, name: str, data: bytes, mode: int, mtime: int) -> None:
    item = tarfile.TarInfo(name)
    item.size, item.mode, item.mtime = len(data), mode, mtime
    item.uname = item.gname = ""
    archive.addfile(item, io.BytesIO(data))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("output", type=Path, help="JLVI-<version>-linux-x86_64.tar.gz to write")
    parser.add_argument("--version", required=True, help="layer version, e.g. 0.6.3")
    parser.add_argument("--core", type=Path, required=True, help="jlvi.exe (the one of the Windows archive)")
    parser.add_argument("--core-sha256", required=True)
    parser.add_argument("--layer", type=Path, required=True, help="layer worktree at the release commit")
    parser.add_argument("--layer-commit", required=True)
    parser.add_argument("--launcher-bin", type=Path, required=True, help="folder with the Linux launcher binaries")
    parser.add_argument("--launcher-src", type=Path, required=True, help="launcher source tree (linux/, LICENSE)")
    parser.add_argument("--launcher-commit", required=True)
    parser.add_argument("--launcher-version", required=True)
    parser.add_argument("--glibc", required=True, help="newest GLIBC symbol version needed by the binaries")
    parser.add_argument("--build-host", required=True, help="e.g. 'Ubuntu 22.04, rustc 1.98.1'")
    parser.add_argument("--readme", type=Path, required=True)
    parser.add_argument("--changelog", type=Path, required=True)
    parser.add_argument("--quickstart", type=Path, required=True)
    parser.add_argument("--mtime", type=int, required=True, help="date of every entry (Unix time of the commit)")
    parser.add_argument("--core-known-path", action="append", default=[],
                        help="build path known to be inside jlvi.exe (kept unchanged): reported, not blocking")
    args = parser.parse_args()

    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version):
        raise ValueError("invalid version")
    for commit in (args.layer_commit, args.launcher_commit):
        if not re.fullmatch(r"[0-9a-f]{40}", commit):
            raise ValueError(f"full commit expected: {commit}")
    top = f"JLVI-{args.version}"
    if args.output.name != f"{top}-linux-x86_64.tar.gz":
        raise ValueError(f"output must be named {top}-linux-x86_64.tar.gz")

    files: dict[str, bytes] = {}
    core = checked(args.core).read_bytes()
    if sha256(core) != args.core_sha256.lower():
        raise ValueError("jlvi.exe SHA-256 differs from --core-sha256")
    if core[:2] != b"MZ":
        raise ValueError("jlvi.exe is not a Windows executable")
    files["jlvi.exe"] = core
    for name, path in shaders(args.layer).items():
        files[name] = path.read_bytes()
    for name, relative in LAYER_COPIES.items():
        files[name] = checked(args.layer / relative).read_bytes()
    files["README.md"] = checked(args.readme).read_bytes()
    files["CHANGELOG.md"] = checked(args.changelog).read_bytes()
    files["QUICKSTART.md"] = checked(args.quickstart).read_bytes()
    files["LINUX.md"] = checked(args.launcher_src / "linux/LINUX.md").read_bytes()
    files["linux/README.md"] = checked(args.launcher_src / "linux/README.md").read_bytes()
    for script in SCRIPTS:
        files[f"linux/{script}"] = checked(args.launcher_src / "linux" / script).read_bytes().replace(b"\r\n", b"\n")
    sums = []
    for binary in BINARIES:
        blob = checked(args.launcher_bin / binary).read_bytes()
        if not is_elf_x86_64(blob):
            raise ValueError(f"{binary} is not an x86-64 Linux ELF executable")
        files[f"launcher/{binary}"] = blob
    files["launcher/LICENSE"] = checked(args.launcher_src / "LICENSE").read_bytes()
    files["launcher/jlvi.png"] = checked(args.launcher_src / "jlvi-ui/icons/icon.png").read_bytes()
    files["launcher/version.txt"] = (
        f"JLVI launcher {args.launcher_version} for Linux x86-64\n"
        f"commit: {args.launcher_commit}\n"
        f"built on: {args.build_host}\n"
        f"needs: {args.glibc} or newer, GTK 3, WebKitGTK 4.1 (window)\n"
        "contents: jlvi-launcher (command line), jlvi-lanceur (window), jlvi.png, LICENSE (GPL-3.0-or-later),\n"
        "          version.txt, empreintes-sha256.txt\n"
    ).encode("utf-8")
    for name in ("jlvi-launcher", "jlvi-lanceur", "LICENSE", "version.txt"):
        sums.append(f"{sha256(files['launcher/' + name])}  {name}")
    files["launcher/empreintes-sha256.txt"] = ("\n".join(sums) + "\n").encode("utf-8")
    shader_count = sum(1 for n in files if n.startswith("shader-replace/"))
    files["BUILD.txt"] = (
        f"JLVI {args.version} - Linux x86-64\n"
        f"{'=' * (len(args.version) + 22)}\n\n"
        f"Source:   https://github.com/Alekesiii/JLVI, layer commit {args.layer_commit}\n"
        f"          launcher commit {args.launcher_commit} (launcher {args.launcher_version}, Linux build)\n"
        f"Layer:    jlvi.exe is the Windows program of the Windows archive of this version, unchanged.\n"
        f"          It runs under Proton (umu-launcher) or Wine with vkd3d-proton: see LINUX.md.\n"
        f"Launcher: built on {args.build_host}, release, stripped, neutral source paths;\n"
        f"          needs {args.glibc} or newer, GTK 3 and WebKitGTK 4.1 for the window.\n"
        f"CPU:      x86-64-v3 baseline: a processor with AVX2, BMI1/BMI2, FMA, F16C, LZCNT and MOVBE.\n"
        f"License:  GPL-3.0-or-later (see LICENSE and launcher/LICENSE).\n\n"
        f"SHA-256 of the programs:\n"
        f"  {sha256(core)}  jlvi.exe\n"
        f"  {sha256(files['launcher/jlvi-launcher'])}  launcher/jlvi-launcher\n"
        f"  {sha256(files['launcher/jlvi-lanceur'])}  launcher/jlvi-lanceur\n\n"
        f"Contents\n--------\n"
        f"jlvi.exe                  The JLVI layer (Windows program).\n"
        f"shader-replace/           Replacement shaders ({shader_count} files, nvidia-od/ included).\n"
        f"linux/                    run.sh, setup.sh, common.sh, desktop-entry.sh and README.md.\n"
        f"launcher/                 The JLVI launcher for Linux (command line and window). It keeps its\n"
        f"                          settings and data in $XDG_DATA_HOME/JLVI (~/.local/share/JLVI).\n"
        f"scripts/get-runtimes.ps1  Windows only (PowerShell): third-party runtimes. On Linux, give their\n"
        f"                          folders by hand (LARP_FSR_PATH, LARP_DLSS_PATH...), see linux/README.md.\n"
        f"licenses/                 Notices for third-party code built into jlvi.exe.\n"
        f"LINUX.md                  First steps on Linux.\n"
        f"QUICKSTART.md, LICENSE, README.md, CHANGELOG.md\n\n"
        f"This archive contains no game file, game code, game asset, save, shader cache, Proton, Wine,\n"
        f"vkd3d-proton, DXVK or Microsoft DLL: supply your own copy of the title.\n"
    ).encode("utf-8")

    problems = 0
    patterns = personal_patterns()
    for name, data in sorted(files.items()):
        for found in leaks(data, patterns):
            if name == "jlvi.exe" and any(found.lower() in known.lower() for known in args.core_known_path):
                print(f"[noted] jlvi.exe: build path {found} (jlvi.exe is the unchanged Windows program)")
                continue
            print(f"[LEAK] {name}: {found}")
            problems += 1
        if not (name.endswith((".md", ".txt", ".sh", ".ps1"))):
            continue
        found = words(data.decode("utf-8", errors="replace"))
        if found:
            if name in STRICT_TEXTS:
                print(f"[FORBIDDEN WORD] {name}: {', '.join(found)}")
                problems += 1
            else:
                print(f"[noted] {name}: {', '.join(found)} (script or third-party notice, not blocking)")
    if problems:
        raise ValueError(f"{problems} blocking problem(s): nothing written")

    def mode(name: str) -> int:
        return 0o755 if name.endswith(".sh") or name in (f"launcher/{b}" for b in BINARIES) else 0o644

    args.output.parent.mkdir(parents=True, exist_ok=True)
    staging = tempfile.NamedTemporaryFile(dir=args.output.parent, delete=False, suffix=".partiel")
    temp = Path(staging.name)
    try:
        with staging as stream, gzip.GzipFile(filename="", mode="wb", fileobj=stream, mtime=0, compresslevel=9) as gz, \
                tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as archive:
            folders = sorted({top} | {f"{top}/{n}".rsplit("/", 1)[0] for n in files})
            for folder in folders:
                item = tarfile.TarInfo(folder)
                item.type, item.mode, item.mtime = tarfile.DIRTYPE, 0o755, args.mtime
                item.uname = item.gname = ""
                archive.addfile(item)
            for name in sorted(files):
                tar_file(archive, f"{top}/{name}", files[name], mode(name), args.mtime)
        # Read back what will ship.
        with tarfile.open(temp, mode="r:gz") as archive:
            members = archive.getmembers()
            if any(m.issym() or m.islnk() or m.isdev() for m in members):
                raise ValueError("link or device in the archive")
            seen = {m.name[len(top) + 1:]: m for m in members if m.isfile()}
            if set(seen) != set(files):
                raise ValueError("archive file list differs")
            for name, member in seen.items():
                if member.mode != mode(name) or sha256(archive.extractfile(member).read()) != sha256(files[name]):
                    raise ValueError(f"archived copy differs: {name}")
        temp.replace(args.output)
    finally:
        temp.unlink(missing_ok=True)
    digest = sha256(args.output.read_bytes())
    (args.output.parent / (args.output.name + ".sha256")).write_text(f"{digest}  {args.output.name}\n",
                                                                     encoding="utf-8", newline="\n")
    print(f"{len(files)} files ({shader_count} shaders), {args.output.stat().st_size} bytes")
    print(f"{digest}  {args.output.name}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, tarfile.TarError) as error:
        print(f"package.py: {error}", file=sys.stderr)
        sys.exit(1)
