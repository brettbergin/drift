"""List and verify the tested Windows packages for a GitHub release."""
import hashlib
import json
from pathlib import Path
import re
import sys


def packages(tag, commit, current, release, dist):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError(f"Invalid release tag {tag!r}")
    if current != commit:
        raise ValueError(f"The tag {tag} no longer points to the tested commit {commit}")
    if release["draft"]:
        raise ValueError(f"Cannot publish to draft release {tag}")

    # Never glob the artifacts. The native test runner and scripts travel
    # with the packages between CI jobs but are not release assets.
    expected = {}
    for suffix in (".zip", "-setup.exe"):
        package = dist / f"Drift-{tag[1:]}-windows-x64{suffix}"
        checksum = dist / (package.name + ".sha256")
        digest = hashlib.sha256(package.read_bytes()).hexdigest()
        if checksum.read_text() != f"{digest}  {package.name}\n":
            raise ValueError(f"Wrong checksum for {package.name}")
        expected[package] = digest
        expected[checksum] = hashlib.sha256(checksum.read_bytes()).hexdigest()
    return expected


def verify(expected, assets):
    uploaded = {a["name"]: a.get("digest") for a in assets}
    for path, digest in expected.items():
        if uploaded.get(path.name) != "sha256:" + digest:
            raise ValueError(f"Could not verify uploaded {path.name}")
        print(f"Verified {path.name}  {digest}")


if __name__ == "__main__":
    metadata = json.load(sys.stdin)
    files = packages(sys.argv[1], sys.argv[2], sys.argv[3], metadata, Path("artifacts/dist"))
    if sys.argv[4:] == ["--verify"]:
        verify(files, metadata["assets"])
    else:
        print(*files, sep="\n")
