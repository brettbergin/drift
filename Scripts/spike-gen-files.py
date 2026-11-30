#!/usr/bin/env python3
"""M0 spike helper: write the two files the render spike is measured on.

  source-100k.py   100,000 lines that look like code (keywords, strings,
                   numbers, comments, some non-ASCII), about 4 MB
  log-1g.log       a 1 GiB log with lines of about 120 bytes

Usage: Scripts/spike-gen-files.py [directory]   (default build/spike-files)
The output is the same on every run.
"""

import os
import random
import sys

SOURCE_LINES = 100_000
LOG_BYTES = 1 << 30


def source_line(rng: random.Random, n: int) -> str:
    kind = rng.randrange(12)
    indent = "    " * rng.randrange(4)
    name = rng.choice(["request", "session", "payload", "cursor", "rows", "user_id", "path", "token"])
    if kind == 0:
        return ""
    if kind == 1:
        return f"{indent}# {name} is checked before the query runs, see ticket {n % 9000 + 1000}"
    if kind == 2:
        return f"{indent}def handle_{name}_{n}(self, {name}, limit={n % 500}):"
    if kind == 3:
        return f'{indent}{name} = "SELECT * FROM {name}s WHERE id = %s AND flags = {n % 64}"  # café → sink'
    if kind == 4:
        return f"{indent}return {name}[{n % 97}] if {name} else None"
    if kind == 5:
        return f"{indent}for row in {name}.fetch({n % 1000}, {n % 13}):"
    if kind == 6:
        return f"{indent}class {name.title()}Handler{n}(BaseHandler):"
    if kind == 7:
        return f"{indent}import {name}_{n % 40} from 'lib/{name}'  // legacy shim \U0001F600"
    return f"{indent}{name}.append(self.{name}_cache.get('{name}:{n}', {n * 31 % 100003}))"


def main() -> None:
    out = sys.argv[1] if len(sys.argv) > 1 else "build/spike-files"
    os.makedirs(out, exist_ok=True)

    rng = random.Random(27)
    source = os.path.join(out, "source-100k.py")
    with open(source, "w", encoding="utf-8") as handle:
        for n in range(SOURCE_LINES):
            handle.write(source_line(rng, n) + "\n")

    log = os.path.join(out, "log-1g.log")
    levels = ["INFO ", "WARN ", "ERROR", "DEBUG"]
    written = 0
    n = 0
    with open(log, "wb") as handle:
        while written < LOG_BYTES:
            chunk = []
            for _ in range(20_000):
                level = levels[n % 4]
                chunk.append(
                    f"2026-11-29T19:{n // 3600 % 60:02d}:{n % 60:02d}.{n % 1000:03d}Z {level} "
                    f"worker-{n % 32:02d} request_id={n * 2654435761 % 2**32:08x} "
                    f'path="/api/v{n % 3 + 1}/items/{n % 100000}" status={200 + n % 5 * 100} took={n % 977}ms\n'
                )
                n += 1
            data = "".join(chunk).encode()
            handle.write(data)
            written += len(data)

    for path in (source, log):
        print(f"{path}: {os.path.getsize(path):,} bytes")


if __name__ == "__main__":
    main()
