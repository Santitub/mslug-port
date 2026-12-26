# Port status

The game is ported by hand to readable Rust (`crates/game`) and verified against
the ROM routine by routine. The reference is the original program,
run from the user's ROM by the 68000 interpreter. Rules for working on it:
[docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).

## Port written by hand (2026-12-26)

| | |
|---|---|
| Game functions in the decompilation | 7887 (474,564 bytes) |
| With a Rust function of their own (`mslug progress`) | 4311 = 54.66 % (75.73 % by bytes) |
| Entries replaced, with vectors, internal points and BIOS | 6845 |
| Pending | 0 |
| Battery (`tools/sandbox/vsuite.sh`) | 0 failures in 47 games |
| Routines no game reaches (`tools/cycles/singles.sh`) | 879 of 879, 0 failures |
| Timing | every entry counts its cycles; no known mismatch |

The functions without an entry of their own are not pending work
(`tools/port/pending.py` classifies them):

- Most are already inside the Rust function that used them, or are a piece that
  another routine falls into.
- The rest is dead code: nothing calls it, or only dead code does.

Still emulated:

- The YM2610 sound chip.
- The Z80, only in cases the game does not cause (another sound ROM, a command in
  the middle of the RAM test). The port-only executable does not include it.

## Towards no emulation

- [x] Game ported by hand (`crates/game`).
- [x] BIOS ported by hand (`system::bios*`).
- [x] Our own sound program (`crates/sound`) and drawing (`crates/video`).
- [x] Executable without interpreters: `tools/port/solo.sh`
      (`mslug-port`).
- [ ] 68000 memory → structures of our own. Not planned: it would make comparing
      with the ROM impossible.
