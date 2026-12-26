#!/usr/bin/env python3
"""Table of what is pending from the output of `--only-manual --keep-going`.

Usage:
  mslug-sdl --only-manual --keep-going --replay records/GAME.txt --speed 0 \
      --exit-at-end --keep-top 10000 > output.txt 2>&1
  python3 tools/port/table.py output.txt

Groups the unported routines (and the internal entries called from ported code)
by the prefix of their name into the systems of GROUPS; what does not fit goes
to "Others" (or to "Helpers" if it is an internal entry). Sorted by the first
frame on which each system appears.
"""
import re
import sys

# (system, name prefixes)
GROUPS = [
    ("Soldier of template 157", ["Grunt"]),
    ("Cannon", ["Cannon"]),
    ("Gun platform", ["GunPlatform"]),
    ("Final boss", ["FinalBoss", "Players", "Player2"]),
    ("Gunship and swarm", ["Gunship", "Nest2", "Swarmer"]),
    ("Mortar, hostage and patrol (mission 3)", ["Barricade", "Mortar", "Hostage", "Rts", "Patrol", "JmpScheduler"]),
    ("Soldier's grab", ["Soldier", "Anchor", "PlayerSlot"]),
    ("M5Tank", ["M5Tank", "M5Missile"]),
    ("Mission 5 scenery", ["S5", "Proj", "SprCb"]),
    ("Airship and its cannons", ["Airship", "Scene3Prop", "Gun", "Wreck", "TowerPort", "Sentry"]),
    ("Crab", ["Crab"]),
    ("Ending and credits", ["BootScr", "Ending", "EndingOrbit", "BigText", "Result", "FixLayer", "SceneB",
                          "Capsule", "AttractCuller", "Cut", "Static", "CamProp", "MissionEnd", "Lob"]),
]
AUX = "Helpers already ported with unported internal entries"


def group(name, internal):
    p = name.split("_")[0]
    for g, prefixes in GROUPS:
        if p in prefixes:
            return g
    return AUX if internal else "Others"


def thousands(n):
    return f"{n:,}".replace(",", " ")


def main():
    rows = {}
    header = ""
    internal = False
    for l in open(sys.argv[1], encoding="utf-8", errors="replace"):
        if l.startswith("--keep-going"):
            header = l.strip()
        if "nested calls" in l:
            internal = True
            continue
        m = re.match(r"\s+(\d+)\s+(\d+)\s+(\d+)\s+\$([0-9A-F]+)\s+(\S+)", l)
        n = re.match(r"\s+(\d+)\s+\$([0-9A-F]+)\s+(\S+)", l)
        if not internal and m:
            frame, ins, pc, name = int(m[1]), int(m[3]), int(m[4], 16), m[5]
        elif internal and n:
            frame, ins, pc, name = None, 0, int(n[2], 16), n[3]
        else:
            continue
        g = group(name, internal)
        f = rows.setdefault(g, {"r": 0, "i": 0, "ins": 0, "lo": pc, "hi": pc, "frame": None})
        f["i" if internal else "r"] += 1
        f["ins"] += ins
        f["lo"], f["hi"] = min(f["lo"], pc), max(f["hi"], pc)
        if frame is not None and (f["frame"] is None or frame < f["frame"]):
            f["frame"] = frame
    order = sorted(rows.items(), key=lambda kv: (kv[1]["frame"] is None, kv[1]["frame"] or 0))
    print(header)
    print()
    print(f" #  {'System':<56} Routines  Internal   Instructions  Range            Frame")
    tot = [0, 0, 0]
    for k, (g, f) in enumerate(order, 1):
        span = f"${f['lo']:06X}-${f['hi']:06X}"
        fr = "-" if f["frame"] is None else str(f["frame"])
        print(f"{k:2}  {g:<56}  {f['r']:7}  {f['i']:8}  {thousands(f['ins']):>13}  {span}  {fr:>6}")
        tot[0] += f["r"]
        tot[1] += f["i"]
        tot[2] += f["ins"]
    print(f"    {'Total':<56}  {tot[0]:7}  {tot[1]:8}  {thousands(tot[2]):>13}")


if __name__ == "__main__":
    main()
