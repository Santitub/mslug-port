"""romset.py - access to the cartridge ROMs for the asset tools.

The ROMs are read directly from the MAME romset (`internal/mslug.zip` by default,
or the one in variable `MSLUG_ROM`), without extracting anything to disk. If `rom/<name>` exists, that
file is used (to try modified ROMs).

`prom()` returns the P-ROM in CPU order (bytes swapped by words and the two
1 MiB banks exchanged) and caches it in `build/mslug_prom.bin`.
"""
import hashlib
import os
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
ZIP = os.environ.get("MSLUG_ROM", os.path.join(ROOT, "internal", "mslug.zip"))
PROM_CACHE = os.path.join(ROOT, "build", "mslug_prom.bin")
PROM_MD5 = "816b3f74c76b3373993407615f1850fe"

_cache = {}


def rom_file(name):
    """Contents of a ROM of the romset (e.g. "201-c1.bin")."""
    if name in _cache:
        return _cache[name]
    loose = os.path.join(ROOT, "rom", name)
    if os.path.isfile(loose):
        data = open(loose, "rb").read()
    else:
        if not os.path.isfile(ZIP):
            raise SystemExit(f"romset {ZIP} not found (use MSLUG_ROM=path/mslug.zip)")
        with zipfile.ZipFile(ZIP) as z:
            data = z.read(name)
    _cache[name] = data
    return data


def prom_path():
    """Path of the P-ROM in CPU order (generated if missing)."""
    if os.path.isfile(PROM_CACHE) and hashlib.md5(open(PROM_CACHE, "rb").read()).hexdigest() == PROM_MD5:
        return PROM_CACHE
    raw = rom_file("201-p1.bin")
    if len(raw) != 0x200000:
        raise SystemExit(f"201-p1.bin: esperaba 2 MiB, hay {len(raw)} bytes")
    sw = bytearray(len(raw))
    sw[0::2], sw[1::2] = raw[1::2], raw[0::2]
    p = bytes(sw[0x100000:] + sw[:0x100000])
    md5 = hashlib.md5(p).hexdigest()
    if md5 != PROM_MD5:
        print(f"[romset] warning: P-ROM with MD5 {md5} (expected {PROM_MD5}); another version of the game?")
    os.makedirs(os.path.dirname(PROM_CACHE), exist_ok=True)
    open(PROM_CACHE, "wb").write(p)
    return PROM_CACHE


def prom():
    return open(prom_path(), "rb").read()
