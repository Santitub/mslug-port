# tools/portcheck — verification of ported batches

Tools to check a batch of newly ported routines and to find out why a recording no
longer replays the same.

## `portcheck`: each call against the ROM

```sh
(cd tools/portcheck && cargo build --release)
tools/portcheck/target/release/portcheck --replay records/GAME.txt \
    --ranges 03FF24-040268,077056,077190 [--leave-in-rom] [--frames N]
```

- It plays the recording in `--keep-going` and, at each entry of `SYSTEM_PORTS`
  inside the ranges, runs the Rust function and the original from the same state
  and compares RAM (without the stack) and VRAM. It exits with 1 if any entry
  fails.
- It only sees entries reached from ROM code. `--leave-in-rom` leaves those of the
  range unreplaced: the calls between them are seen too and the game follows the
  original's path.
- `--audio --bios internal/bios.zip --rom internal/mslug-no-bios.zip` follows the
  same path as `mslug-sdl` (emulated sound and the BIOS of `bios.zip`); without it,
  that of `mslug play`. The two paths split early (e.g. the prisoner's jumps only
  appear in `mslug-sdl`'s), so run both.

## Timing or logic? `MSLUG_MANUAL_EXACT_CYCLES`

If a recording made with the port breaks after porting a batch:

```sh
MSLUG_MANUAL_EXACT_CYCLES=0619CA-062930,077190 ./target/release/mslug-sdl ...
```

The entries in those ranges spend the original's cycles. If the game then goes as
it was recorded, the logic is right and it is the timing (some routine counts its
cycles wrong): count them (see "Exact timing" in `docs/CONTRIBUTING.md`) or record
again. With `1` every routine is counted that way.

## `sdl-bisect.sh`: which group of routines changes the game

```sh
tools/portcheck/sdl-bisect.sh ref 18000 ""
tools/portcheck/sdl-bisect.sh tank 18000 "LateProp,GroundNest"
```

Screenshot of the given frame with those routines out of the port
(`MSLUG_MANUAL_SKIP`); compare its md5 with the reference.

## `romdis.py`: disassembling the ROM with names

For routines the `.s` left as data (e.g. `$03F626`). See the script's header.
