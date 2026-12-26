#!/usr/bin/env python3
"""Length of the "Mission Complete" fade in the original and in the port.

Usage: tools/cycles/fade.py RECORDING FROM TO [BINARY]
Plays the recording with `mslug compare` from frame FROM (shortly before the
fade) to TO, at both CPU speeds, and gives the frames presented in fade mode
(`$10A2C8` = 1) and the game steps (`$106F28`) that last differently on each
side.
"""
import re
import subprocess
import sys

if len(sys.argv) < 4:
    sys.exit(__doc__)
REC, FROM, TO = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
BIN = sys.argv[4] if len(sys.argv) > 4 else "target/release/mslug"


def start(cpu):
    args = [BIN, "compare", "--replay", REC, "--from", str(FROM), "--no-resync",
            "--cpu", str(cpu), "--frames", str(TO), "--max-reports", "0", "--watch", "10A2C8,106ECE,106F28"]
    return subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)


def side(rows, k):
    """Frames in the fade and (step, length) of each game step."""
    fade, steps = 0, []
    for (f, *v), (g, *_) in zip(rows, rows[1:] + [(TO, None, None)]):
        mode, _, count = v[k].split()
        if mode == "01":
            fade += g - f
            if steps and steps[-1][0] == count:
                steps[-1][1] += g - f
            else:
                steps.append([count, g - f])
    return fade, dict(steps)


def main():
    runs = {c: start(c) for c in (1, 2)}
    for cpu, p in runs.items():
        out = p.communicate()[0]
        rows = [(int(a), o, q) for a, o, q in re.findall(r"^watch (\d+): original (.*?) \| port (.*)$", out, re.M)]
        if not rows:
            sys.exit(f"compare gave no data (cpu {cpu}):\n{out[-800:]}")
        (fo, so), (fp, sp) = side(rows, 0), side(rows, 1)
        diff = " ".join(f"{c}:{so[c]}/{sp[c]}" for c in so if c in sp and so[c] != sp[c])
        name = {1: "accurate", 2: "smooth"}[cpu]
        print(f"cpu {cpu} ({name}): fade {fo} frames in the original, {fp} in the port; different steps (original/port): {diff or 'none'}")


if __name__ == "__main__":
    main()
