# Contributing to the port

Rules for working on the 1:1 port of Metal Slug to Rust. What the project is
and how to use it is in the [README](../README.md); the current figures, in
[PORT_STATUS.md](../PORT_STATUS.md).

**Golden rule:** a change is not done until a tool says so. Compiling proves nothing.

1. [Setup](#1-setup)
2. [Repository](#2-repository)
3. [Where things go](#3-where-things-go)
4. [Fidelity to the original](#4-fidelity-to-the-original)
5. [Porting a routine](#5-porting-a-routine)
6. [Exact timing](#6-exact-timing)
7. [Checks](#7-checks)
8. [Recordings](#8-recordings)
9. [Style](#9-style)
10. [Commits](#10-commits)
11. [Common traps](#11-common-traps)

## 1. Setup

- Stable Rust, `libsdl2-dev` and your own ROM in `internal/mslug.zip` (or `--rom PATH`).
- Python 3 for the scripts of `tools/`.
- Windows executable: MinGW. Android: the SDK with NDK (`ANDROID_HOME`), `cargo-ndk`
  and `rustup target add armv7-linux-androideabi aarch64-linux-android
  x86_64-linux-android`.

```sh
cargo build --release                # mslug, the command line tool
cargo build --release -p mslug-sdl   # the game (the line above does not build it)
./build.sh pc --release              # the game, copied to ejecutables/
```

## 2. Repository

- The byte-identical decompilation of the game is a separate project. It is the source
  of truth for names and behaviour: the `asm/...` files cited in the comments are its
  files. The port builds and is verified without it; the tools that need it take the
  path of a checkout.
- Never commit recordings (`records/`), personal notes, built files or anything taken from
  the ROM (code, graphics, sound, tables): the port reads it from the user's ROM. The
  only exception is the screenshots in `docs/images`. Add files by name; never `git commit -a`.
- The ROM is never committed: `internal/` only keeps its `README.md`.
- New tools go in `tools/`: `port/` for porting, `cycles/` for timing, `sandbox/` for
  the battery. Their output goes in `build/`.

## 3. Where things go

| What | Where |
|---|---|
| Game and BIOS logic | `crates/game/src/system/<system>.rs`, `crates/game/src/player/` |
| Addresses, field offsets, tables | `crates/game/src/layout.rs`, one `pub mod` per system |
| Table "original address → Rust function" | `crates/bridge/src/system.rs` (`SYSTEM_PORTS`) and `crates/bridge/src/lib.rs` (`PORTS`) |
| Sound program / drawing | `crates/sound` / `crates/video` |
| What PC and Android share | `crates/mslug-core` |
| Frontends | `crates/mslug-sdl`, `crates/mslug-android` + `android/` |
| Emulated hardware, the reference | `crates/neogeo-hw` |

- The logic has no 68000 registers and no literal addresses. Only the bridge
  translates registers.
- Anything that changes how the game behaves for the player (cheats, lives, region)
  is an option and is off by default.

## 4. Fidelity to the original

- Reproduce the original **as it is**, bugs included: the order of the writes, fields
  read from the wrong entity, results that are tested and ignored. Say so in a
  comment.
- Never compensate for a mismatch with made-up cycles, delays or special cases. Find
  the routine at fault and count what it really takes.
- The names of the decompilation can be wrong (`Crate_*` at `$09BEA6` are
  projectiles). Name things for what they do and cite the original name.

## 5. Porting a routine

1. **Read** the original: `grep -rn "@ \$0ABCDE" asm/` in the decompilation. If it is
   not in a `.s`, or you do not have it, `mslug dump-roms` and
   `python3 tools/portcheck/romdis.py FROM TO OUTPUT`.
2. **Note every entry point**: the start, each loop (`lea .Lxxx,a1; move.l a1,(a6)`),
   the secondary entries and the handlers it stores. Note too what it leaves in
   registers (`a0`, `d0`, `C`, `Z`...) that the caller uses.
3. **Map each call** to its Rust function: `tools/port/map.sh ADDR...`. If one is
   missing, port it first: from the leaves up.
4. **Write it**: constants in `layout.rs`, logic in its system.
   - Task routines: `let t = m.task_register();`, set `T::HANDLER` to the loop and
     call the loop in the same frame. `jmp $518` is `tasks::finish(m)`.
   - If a helper does not return something the caller needs, add a variant (`*_at`,
     `*_a1`); do not duplicate its logic.
5. **Register** every entry point in `SYSTEM_PORTS`. The adapter reads the registers,
   calls the function and leaves the output registers like the original. Routines with
   movement and collision (`$27D50`, `$27CEE`, `$27BC8`, `$27A92`) are wrapped in
   `coll(m, f)`, which leaves `a5` as it was.
6. **Count its cycles** (section 6) and **check it** (section 7).

## 6. Exact timing

The hardware advances by the cycles each Rust function says it has used. If they are
wrong, the vblank lands elsewhere, the random numbers change and the game is no longer
the same.

- Every routine counts the cycles of its path with `m.spend`. One that counts nothing
  spends 0, and the battery fails.
- Each function counts its own instructions and the `jsr` of its calls. What a Rust
  function calls counts its own; calls through the bridge are counted by the bridge.
- **Each `spend` goes next to what it measures**: first what comes before a hardware
  access, then the access, then the time of that instruction. The right total is not
  enough.
- Where the original tests something and does not use the result, the port still spends
  that time.

```sh
python3 tools/cycles/annotate.py ADDR [--blocks]            # cost of each instruction
tools/cycles/capture.sh RECORDING ENTRIES [FRAMES]          # capture real calls
./target/release/mslug cycles --path ENTRY                  # port against original
```

Repeat `mslug cycles` until every case is `ok`. `MSLUG_CHECK_CYCLES=1` checks every call
of a game; with `=all` it also ranks the routines by error. `mslug lockstep-cycles
--replay RECORDING --trace` finds the routine where a game starts to drift.

## 7. Checks

| Change | Must pass |
|---|---|
| Any | `cargo build --release` without warnings, and the `cargo test` line below |
| Game, bridge, sound, drawing or timing | the battery, with 0 failures |
| A routine no game reaches | `tools/cycles/singles.sh` (see below) |
| FM synthesis | test `same_output_as_ymfm`; `tools/port/fm_check.sh` prints the checksums it must give, with the original ymfm |
| Accesses to video or sound | `tools/cycles/accesses.sh` |
| BIOS memory card | `tools/port/card.sh` |
| BIOS test mode, fault screen, service card | `tools/port/test_mode.sh`, `mslug verify-test --slots` |
| `mslug-core` or a frontend | build PC, Windows and Android; try it by hand |
| Network | the tests of `mslug-core`, and a game between two devices |

```sh
cargo test --release -p mslug-game -p mslug-bridge -p mslug-core -p mslug-sound -p mslug-video
tools/sandbox/vsuite.sh build/vsN              # the battery (~4 min with 24 threads)
```

- "0 failures" with 0 calls proves nothing: check that the routine was called.
- To check a batch of helpers with a recording: `tools/portcheck` (see its
  `README.md`). It does not see task routines; for those, `mslug verify-system
  --replay RECORDING`.
- With the battery green, add the new exact routines to the list:
  `tools/cycles/exact.py update build/vsN`. Never remove one to make the battery pass.
- If something fails, or was not run, say so in the commit.

### Single routines

`tools/cycles/singles.sh FOLDER` calls, one by one and with prepared states, the
routines no game reaches, and compares them with the ROM (`mslug direct`). The data is
made up: before touching the port, make sure the failure comes from a state the game
can give. `singles.sh FOLDER update` adds the new ones to `singles.txt`.

## 8. Recordings

- A recording belongs to the version of the port that made it: a change of timing can
  make it stray. If it no longer reaches the end, record a new one.
- Replay it with the options it was recorded with (`--only-manual --keep-going`).
- Never record over an existing file: `records/` has no other copy.
- The battery uses those listed in `records/battery.list`, which is local
  (`tools/sandbox/vsuite.sh` explains the format).

## 9. Style

- Everything in English: code, comments, messages, scripts and documentation (except
  `README_ES.md`: keep it in step with the start of `README.md`). The
  menus of the game are in Spanish and English: `tr(spanish, english)` in Rust,
  `L.t(...)` in Java.
- Each module starts with a `//!` header: what it does and `Original:` with its
  routines and `asm/` file. Each `pub fn`: one sentence and ``Original: `Name` ``.
- Comments only for what the code does not say: the original routine, a quirk, the
  reason for a cycle count. No history of changes, nothing that repeats the next line.
- No magic numbers in the logic. Addresses with a bank separator: `0x09_BEA6`.
- Scripts start with what they do and their usage.

## 10. Commits

- In Spanish, with a prefix: `port:`, `feat:`, `fix:`, `docs:`, `chore:` or
  `wip(<module>):`. One topic per commit.
- The body says what changed and the result of the checks.
- If the figures change (`mslug progress`, battery), update `README.md` and
  `PORT_STATUS.md` in the same commit.
- Push and open pull requests only with the owner's permission.

## 11. Common traps

| Symptom | Usual cause |
|---|---|
| `a0`, `d0` or `C` differ | The adapter does not leave what the original leaves in the register |
| It fails only after a movement | `coll(m, f)` is missing |
| A loop skips a frame | The loop was not called in the same frame after setting `T::HANDLER` |
| 0 failures, but 0 calls | No game goes through there |
| A recording breaks after a change | Timing or logic: with `MSLUG_MANUAL_EXACT_CYCLES=RANGES` those routines spend the original's cycles; if it works again, it is the timing |
| `mslug cycles` gives a negative difference | A helper counts its cycles, but its caller does not |
