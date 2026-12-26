#!/usr/bin/env python3
"""Routines no game reaches, checked with `mslug direct`.

Usage (with the output and the `--out` of one or more passes):
  singles.py check  OUTPUT...   fails if one of `singles.txt` does not match
  singles.py missing     OUTPUT...   lists those no pass has called
  singles.py update OUTPUT...   adds those that matched in all of them
                                    (it never removes: that is a failure to
                                    look into)

Those the games already check (`exact.txt`) are not counted: `mslug direct
--known` skips them.

For each `X.txt` (what `mslug direct` writes) it also reads `X.ciclos`.
"""
import re
import sys
from pathlib import Path

LIST = Path(__file__).with_name("singles.txt")
PLAYED = Path(__file__).with_name("exact.txt")
LINE = re.compile(r"^([0-9A-F]{6}) calls (\d+) cycles≠ (\d+) .*? state≠ (\d+) lost (\d+)")


def read(outs):
    """Routines that finished at least once and routines with differences."""
    seen, bad = set(), {}
    for out in map(Path, outs):
        text = out.read_text()
        if "\ntotal: " not in "\n" + text:
            sys.exit(f"{out}: unfinished pass")
        for line in text.splitlines():
            m = LINE.match(line)
            if m and any(int(m[k]) for k in (3, 4, 5)):
                bad.setdefault(m[1], line)
        for line in out.with_suffix(".ciclos").read_text().splitlines():
            f = line.split()
            if len(f) > 1 and f[1].isdigit() and int(f[1]):
                seen.add(f[0])
    return seen, bad


def main():
    if len(sys.argv) < 3 or sys.argv[1] not in ("check", "missing", "update"):
        sys.exit(__doc__)
    known = set(LIST.read_text().split()) if LIST.exists() else set()
    seen, bad = read(sys.argv[2:])
    broken = sorted(known & bad.keys())
    played = {l.split()[0] for l in PLAYED.read_text().splitlines() if l.strip()}
    if sys.argv[1] == "missing":
        print(" ".join(sorted(known - played - seen)))
        return
    if sys.argv[1] == "update":
        new = seen - bad.keys() - known
        LIST.write_text("".join(f"{e}\n" for e in sorted(known | new)))
        print(f"singles: {len(new)} new, {len(known | new)} on the list")
    else:
        print(f"singles: {len(known & seen - played)} of {len(known - played)} checked, {len(broken)} failures")
    for e in broken:
        print("  " + bad[e])
    sys.exit(1 if broken else 0)


main()
