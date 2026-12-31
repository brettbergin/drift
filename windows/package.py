"""Make a portable x64 preview from Cargo products and the shipping packs."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import struct
import sys
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile

BUILD = Path("build")


def check_pe(path, *, gui=False, symbol=None, editor=False):
    data = path.read_bytes()
    offset = struct.unpack_from("<I", data, 60)[0]
    if data[:2] != b"MZ" or data[offset:offset + 6] != b"PE\0\0\x64\x86":
        raise ValueError(f"{path} is not a Windows x64 binary")
    subsystem = struct.unpack_from("<H", data, offset + 24 + 68)[0]
    if subsystem != (2 if gui or symbol else 3):
        raise ValueError(f"{path} has unexpected subsystem {subsystem}")
    if editor:
        for required in (b"Microsoft.Windows.Common-Controls", b"<longPathAware", b"PerMonitorV2"):
            if required not in data:
                raise ValueError(f"{path} lacks the desktop application manifest ({required!r})")
    if symbol and symbol.encode("ascii") + b"\0" not in data:
        raise ValueError(f"{path} is missing {symbol}")


def test_binary():
    messages = (json.loads(line) for line in (BUILD / "windows-tests.json").open())
    [exe] = [Path(v["executable"]) for v in messages
             if v.get("executable") and v["profile"]["test"]]
    check_pe(exe)
    shutil.copyfile(exe, BUILD / "drift-tests.exe")


def notices():
    # Include the desktop crates in addition to the checked-in engine notices.
    meta = json.loads((BUILD / "windows-meta.json").read_text())
    parts = []
    for crate in sorted(meta["packages"], key=lambda c: (c["name"], c["version"])):
        if not crate["source"]:
            continue
        parts.append(f"{crate['name']} {crate['version']}  {crate['license'] or ''}")
        folder = Path(crate["manifest_path"]).parent
        for path in sorted(folder.iterdir()):
            if path.is_file() and path.name.lower().startswith(("license", "copying", "notice")):
                parts.append(path.read_text(encoding="utf-8"))
    return "\n\n".join(parts)


def validation_kit():
    """Keep the test-only server and automation outside the application."""
    version = tomllib.loads(Path("engine/Cargo.toml").read_text())["workspace"]["package"]["version"]
    prefix = f"Drift-{version}-windows-x64"
    out = Path("dist") / f"{prefix}-tests.zip"
    files = [out.with_name(f"{prefix}.zip"), BUILD / "drift-tests.exe", Path("windows/smoke.ps1")]
    check_pe(files[1])
    temporary = out.with_suffix(".tmp")
    hashes = []
    with ZipFile(temporary, "w", ZIP_DEFLATED, compresslevel=7) as kit:
        for path in files:
            data = path.read_bytes()
            kit.writestr("DriftTests/" + path.name, data)
            hashes.append(f"{hashlib.sha256(data).hexdigest()}  {path.name}")
        kit.writestr("DriftTests/SHA256SUMS", "\n".join(hashes) + "\n")
        kit.writestr("DriftTests/README.txt",
                     "Extract this folder on Windows x64. Install Git for Windows.\r\n"
                     "In PowerShell 7, open this folder and run ./smoke.ps1.\r\n"
                     "This runs the packaged editor and tests in a temporary folder.\r\n"
                     "The chat fixture only listens on loopback and needs no API keys.\r\n")
    with ZipFile(temporary) as kit:
        if bad := kit.testzip():
            raise ValueError(f"Invalid test entry {bad}")
    temporary.replace(out)
    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    out.with_suffix(".zip.sha256").write_text(f"{digest}  {out.name}\n")
    print(f"{out} with Windows tests, SHA-256 {digest}")


def package(target, example):
    version = tomllib.loads(Path("engine/Cargo.toml").read_text())["workspace"]["package"]["version"]
    app = Path("windows/target") / target / "release/drift.exe"
    checker = Path("engine/target") / target / "release/drift-check.exe"
    check_pe(app, gui=True, editor=True)
    check_pe(checker)
    assistant = checker.with_name("drift-chat.exe")
    check_pe(assistant)
    packs = BUILD / "windows-packs"
    files = {"drift.exe": app, "drift-chat.exe": assistant, "drift-check.exe": checker, "LICENSE": Path("LICENSE"),
             "THIRD_PARTY_NOTICES.txt": Path("THIRD_PARTY_NOTICES.txt"),
             "README.md": Path("docs/windows.md")}
    for name in ("copilot-runtime.exe", "runtime.node", "COPILOT_NOTICES.txt"):
        files[name] = BUILD / "windows-copilot" / name
    for path in sorted(packs.rglob("*")):
        if path.is_file() and not path.name.startswith("."):
            files["packs/" + path.relative_to(packs).as_posix()] = path
    count = 0
    for pack in sorted(packs.glob("*/language.toml")):
        spec = tomllib.loads(pack.read_text(encoding="utf-8"))
        if "grammar" not in spec:
            continue
        name = spec["name"]
        dll = BUILD / "windows-grammars" / (name + ".dll")
        check_pe(dll, symbol=spec["grammar"].get("symbol", "tree_sitter_" + name))
        files["grammars/" + dll.name] = dll
        count += 1
    if not count:
        raise ValueError("No grammars in the bundle")
    out = Path("dist") / f"Drift-{version}-windows-x64.zip"
    out.parent.mkdir(exist_ok=True)
    temporary = out.with_suffix(".tmp")
    with ZipFile(temporary, "w", ZIP_DEFLATED, compresslevel=7) as archive:
        for name, path in files.items():
            archive.write(path, "Drift/" + name)
        archive.writestr("Drift/WINDOWS_NOTICES.txt", notices())
        # Keep this outside automatic discovery. Installing a feature lets
        # the program run with the permissions of the Windows account.
        manifest = (example / "feature.toml").read_text().replace('"python3"', '"python.exe"')
        sample = tomllib.loads(manifest)
        if sample["run"] != ["python.exe", "todo.py"] or sample["permissions"] != ["read"]:
            raise ValueError("Unexpected feature sample")
        archive.writestr("Drift/examples/todo/feature.toml", manifest)
        archive.write(example / "todo.py", "Drift/examples/todo/todo.py")
    with ZipFile(temporary) as archive:
        if bad := archive.testzip():
            raise ValueError(f"Invalid ZIP entry {bad}")
    temporary.replace(out)
    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    out.with_suffix(".zip.sha256").write_text(f"{digest}  {out.name}\n")
    print(f"{out} with {count} grammars, SHA-256 {digest}")


def stage_installer(archive, stage):
    """Accept only package paths that are literal in the NSIS script."""
    folders = set()
    commands = []
    with ZipFile(archive) as source:
        for path in source.namelist():
            if not path.startswith("Drift/") or any(
                not re.fullmatch(r"[a-zA-Z0-9_+-][a-zA-Z0-9_.+-]*", part) or part.endswith(".")
                for part in path.split("/")
            ):
                raise ValueError(f"Unexpected installer path {path!r}")
            relative = Path(path).relative_to("Drift")
            folders.update(relative.parents)
            name = str(relative).replace("/", "\\")
            commands.append(f'Delete "$INSTDIR\\{name}"')
        source.extractall(stage)
    for path in sorted(folders, key=lambda p: (-len(p.parts), p)):
        if path.parts:
            name = str(path).replace("/", "\\")
            commands.append(f'RMDir "$INSTDIR\\{name}"')
    (stage / "remove.nsh").write_text("\n".join(commands) + "\n")


def installer(stage, publish):
    version = tomllib.loads(Path("engine/Cargo.toml").read_text())["workspace"]["package"]["version"]
    prefix = f"Drift-{version}-windows-x64"
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Unexpected Windows version")
    if not publish:
        stage_installer(Path("dist") / f"{prefix}.zip", stage)
        for file in ["installer.nsi", "drift.ico"]:
            shutil.copyfile(Path("windows") / file, stage / file)
        (stage / "version.nsh").write_text(f'!define VERSION "{version}"\n')
        return
    setup = stage / "DriftPreview.exe"
    check_pe(setup, gui=True)
    out = Path("dist") / f"{prefix}-setup.exe"
    setup.replace(out)
    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    out.with_suffix(".exe.sha256").write_text(f"{digest}  {out.name}\n")
    print(f"{out} with SHA-256 {digest}")


if __name__ == "__main__":
    if sys.argv[1] in ("--stage", "--installer"):
        installer(Path(sys.argv[2]), sys.argv[1] == "--installer")
    elif sys.argv[1] == "--kit":
        validation_kit()
    elif sys.argv[1] == "--test":
        test_binary()
    else:
        package(sys.argv[1], Path(sys.argv[2]))
