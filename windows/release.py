"""Attach the two tested Windows packages to an existing GitHub release."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def publish(repo, tag, commit, dist):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError(f"Invalid release tag {tag!r}")
    root = f"repos/{repo}"
    if json.loads(gh("api", f"{root}/commits/refs/tags/{tag}"))["sha"] != commit:
        raise ValueError(f"The tag {tag} no longer points to the tested commit {commit}")
    release = f"{root}/releases/tags/{tag}"
    if json.loads(gh("api", release))["draft"]:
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

    gh("release", "upload", tag, *map(str, expected), "--clobber", "--repo", repo)
    assets = json.loads(gh("api", release))["assets"]
    uploaded = {a["name"]: a.get("digest") for a in assets}
    for path, digest in expected.items():
        if uploaded.get(path.name) != "sha256:" + digest:
            raise ValueError(f"Could not verify uploaded {path.name}")
        print(f"Verified {path.name}  {digest}")


if __name__ == "__main__":
    publish(os.environ["GITHUB_REPOSITORY"], sys.argv[1], sys.argv[2], Path("artifacts/dist"))
