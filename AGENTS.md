# AGENTS.md — Metal Slug: 1:1 port to Rust

Working guide for picking the project up in another session. The full rules are in
`docs/CONTRIBUTING.md`; general context in `README.md` and `PORT_STATUS.md`.

## 1. Repository

- Always commit locally; `git push` only with the user's explicit permission.
- The byte-identical decompilation of the game is a separate project and the source of
  truth for names and semantics (`asm/<system>/*.s`, `src/thunks/*.c`). It is only
  needed to read the original with comments; below, "the decompilation" is a local
  checkout of it.
- The ROM (`internal/*.zip`) is never committed.
- Recordings (`records/`), personal notes and built files are not committed: add
  files by name, never `git commit -a`.

## 2. Architecture (the essentials)

- `crates/game` (`mslug-game`): the game in readable Rust. No 68000 addresses or
  registers in the logic; all addresses and offsets live in `src/layout.rs`, one
  `pub mod <system>` per module.
- `crates/game/src/system/<system>.rs`: task routines (`fn(&mut impl Machine) ->
  Flow`) and helpers (`fn(&mut impl Memory, ...)`).
- `crates/bridge/src/system.rs`: `SYSTEM_PORTS`, the table address → Rust function
  (the only place that translates registers). `crates/bridge/src/lib.rs`: `PORTS`
  (game routines with a register adapter).
- `mslug-code`: runs the port and, where there is no ported routine, the original
  program from the user's ROM (68000 interpreter).
- Nothing of the game goes in the repository: no code, graphics, sound or tables
  copied from the ROM (only the screenshots in `docs/images`). What is needed is read
  from the user's ROM.

## 3. Workflow per iteration

```sh
cargo build --release                                    # ~1 min incremental
./target/release/mslug progress | tail -1                # where does --only-manual stop?
tools/sandbox/vsuite.sh build/vsN                        # verify-system battery (games in parallel, ~4 min)
```

1. `mslug progress` (or `play --only-manual --keep-going`) gives the first unported
   routine.
2. Read the asm in the decompilation (`grep -rn "@ \$0ABCDE" asm/`). If a routine
   falls outside the `.s` (thunks in C), disassemble the ROM: `mslug dump-roms` →
   `build/rom/prom.bin` and capstone on it (the `$200000+` banks are in the file
   from `$100000`).
3. Map each `jsr` to its already ported Rust function:
   `grep -o "entry: 0x0A_BCDE, original: \"[^\"]*\", rust: \"[^\"]*\"" crates/bridge/src/system.rs`.
   If it is missing, port it too (from the leaves up).
4. Write: constants in `layout.rs`, logic in `system/<system>.rs`, registration of
   **every** entry point (start and loops `lea .Lxxx,a1; move.l a1,(a6)`) in
   `SYSTEM_PORTS`.
5. Timing: count the original's cycles with `m.spend` (costs with
   `tools/cycles/annotate.py ADDR`, constants in `mslug_game::cycles`) and check it
   with `MSLUG_CHECK_CYCLES=1` (see "Exact timing" in `docs/CONTRIBUTING.md`).
6. Verify with the battery (0 failures required) and commit. For a given batch,
   `tools/portcheck` compares each call with the ROM playing a recording (along the
   paths of `mslug play` and of `mslug-sdl`; see its `README.md`). `cargo build
   --release` on its own does not build `mslug-sdl`: `cargo build --release -p
   mslug-sdl`.

## 4. Rules of the 1:1 port

- Reproduce the original **as it is**, quirks included (order of writes, fields read
  from the wrong entity, ignored `bcc` results); document them with a comment in the
  code.
- Task routines: `let t = m.task_register();`, set `T::HANDLER` to the loop and call
  it in the same frame (like the original's `move.l a1,(a6)` + fall-through).
  `jmp $518` = `tasks::finish(m)`.
- Values the caller uses in passing (output registers: `a0` = created task, `C`,
  `d0`...) are set in the bridge adapter (`m.cpu.a[0] = ...`, `set_carry`). Routines
  that call movement with collision are wrapped in `coll(m, f)` (it leaves `a5` like
  the original).
- If a Rust helper does not return something the original leaves in a register and the
  caller uses, add a variant (`*_at`, `*_a1`) instead of duplicating logic.
- Decompilation names can be wrong (e.g. `Crate_*` and `Flag_*` of
  `$09BEA6`/`$09C4D4` are the projectiles of the heavy weapons): name the Rust module
  for what it **does**, and cite the original name in `/// Original: ...` and in the
  bridge's `original` field.

## 5. Style

- Everything in the repository is in English: code, comments, console messages and
  documentation, except `README_ES.md`. The game's menus are bilingual (`tr(spanish, english)`,
  `L.t(...)`). In Spanish: commits and what is said to the user.
- Comments only for what the code does not say: the original routine, a quirk, why a
  cycle count is what it is. No change history, no repeating the next line.
- Constants with a bank separator: `0x09_BEA6`, `0x2F_7A70`.
- Module `//!` header: what the system does + `Original:` with routines and
  `asm/...` file. Each `pub fn`: one sentence and `Original: \`Name\``.
- Commits with a prefix `port:` / `feat:` / `fix:` / `docs:` / `wip(<module>):`; the
  body says what was ported and the result of the verification; they end with the
  session's `Co-Authored-By` line.
- When closing a block: update the figures of `README.md` (Status table) and
  `PORT_STATUS.md`.

## 6. Status and next step

See `PORT_STATUS.md`.
