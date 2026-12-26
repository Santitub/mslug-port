<img src="crates/mslug-sdl/assets/icon.png" width="128" align="right" alt="">

# Metal Slug — 1:1 port to Rust

Metal Slug (Neo Geo MVS, 1996) rewritten in Rust, routine by routine, so that it
behaves **exactly** like the original: same frames, same audio, same games from the
same inputs. For Linux, Windows, macOS and Android.

**[Español](README_ES.md)** · [Download](../../releases/latest) · [Play](#play) · [Why not an emulator?](#why-not-an-emulator) · [How it works](#how-it-works)

![The original and the port side by side](docs/images/comparison.gif)

The same inputs three times, in a scene where the arcade slows down. At accurate
speed the port slows down on the same frames as the original: every picture is
identical. At smooth speed it does not slow down, so it gets ahead.

| Start screen | CRT filter | Debugger |
|---|---|---|
| ![Start screen](docs/images/menu.png) | ![CRT filter](docs/images/crt-filter.jpg) | ![Debugger](docs/images/debugger.png) |

> The game is not included. This is an unofficial project, not affiliated with SNK.

## Play

You need two files of your own: the MAME romset of the game (`mslug.zip`) and the
Neo Geo BIOS (`neogeo.zip`). Please do not ask where to download them.

1. **Download** the file for your system from [Releases](../../releases/latest) and
   unzip it. On Android, install `metal-slug-android-universal.apk`.
2. **Open it**: `mslug-sdl.exe` on Windows, `./mslug-sdl` on Linux and macOS, or the
   app on Android.
3. **Load the two files** with `LOAD BIOS` and `LOAD ROM` (on PC you can also drop
   them on the window) and choose `PLAY`. They are remembered.

When a new version comes out, the program says so on opening and `UPDATE` appears in
the menu. It can be turned off in the settings. To check a download by hand, each
release has the SHA-256 of its files in `SHA256SUMS.txt`.

Keys: arrows, Z shoot, X jump, C grenade, 5 coin, Enter start, Esc menu. Gamepads
work when connected; F1 changes the controls.

On PC, `mslug-sdl --original` runs the original program of your ROM, interpreted,
instead of the port, to compare them.

- **Windows** may warn about an unknown program: "More info" > "Run anyway".
- **macOS** blocks it because it is not signed: run
  `xattr -d com.apple.quarantine mslug-sdl` in its folder.
- **Linux** needs a distribution from 2022 or later (glibc 2.35).

## Why not an emulator?

If you only want to play Metal Slug, an emulator does it well. This is something
else: the game's program as source code that can be read and changed.

- **Readable**: each routine is a Rust function with a name, not 68000 machine code.
- **Changeable**: it is a base for mods. Cheats, weapon and difficulty are changes to
  the game itself.
- **Checked**: every ported routine is compared with the original one: memory, video,
  sound and CPU cycles.
- **Open to look inside**: a debugger (built from the source with
  `./build.sh debugger`) shows the game's objects while you play, and lets you stop,
  go back and force things.
- **Portable**: the same game on PC and Android, with network play between them (beta).

The sound chip (YM2610) is still emulated.

This port was made with the help of AI (Claude), directed and tested by Santitub. It
does not have to be taken on trust: the comparison with the original can be
[run by anyone](#reproducing-the-verification-from-scratch) with the ROM.

## How it works

Building needs no ROM. The verification tools read yours from `internal/`; the game
itself does not look there: its files are chosen on the start screen.

```
internal/      where your own mslug.zip and bios.zip go (never committed)
crates/
  game/        the game and the BIOS, written by hand in readable Rust
               (system/, player/...); addresses live only in layout.rs
  sound/       the sound program (the Z80 one), by hand
  video/       the drawing: sprites, text and palette, by hand
  bridge/      table "original routine → Rust function" and cycle counting
  live/        advances the hardware while a routine of the port runs
  neogeo-hw/   Neo Geo hardware: YM2610, bus, vblank, ROM loader, and the
               emulated 68000, Z80 and video chip used as the reference
               (vendored from pydmg-neogeo; see THIRD_PARTY.md)
  mslug-code/  runs the port and, where asked, the original program of your ROM
  mslug-core/  the game without a window: settings, network, filters, scores,
               cheats
  mslug-sdl/   PC frontend (Linux, Windows and macOS)
  mslug-android/  library of the Android app (android/)
  mslug-debug/ debugger with a window
  mslug/       CLI: verification against the ROM and measurements
```

The port (`crates/game`) is written by hand from the byte-identical decompilation
of the game (a separate project). Each function says which original routine it
replaces. The original program is not here: the 68000 interpreter runs it from
your own ROM, as the reference and the safety net.

The port reproduces the original **as it is**: the same state in memory and the
same CPU cycles, with every access to video and sound at its moment.
`mslug verify-system` checks it: on each call it runs the ROM routine and the
Rust one from the same state and compares everything.

### What is and is not in the repository

Except for the screenshots of this page, there are no graphics, sound, levels or
code of the game: everything
is read from your ROM when it runs, and the game does not start without it. What
does refer to the original are the names and addresses of its routines and data
(`tools/symbols/`, `assets/map/`, `crates/game/src/layout.rs`) and the constants
the ported logic uses.

## Usage

```bash
cargo build --release                                # mslug (CLI)
cargo build --release -p mslug-sdl                   # frontend with a window (needs libsdl2-dev)

./target/release/mslug-sdl                           # play with the port
./target/release/mslug-sdl --original                # the original program of your ROM, interpreted
```

`mslug-sdl` keys: arrows, Z/X/C/V = A/B/C/D (shoot, jump, grenade), Enter =
START, 5 = coin; P2: I/J/K/L, Q/W/E/R, 2, 6. F11 full screen, F12 screenshot, P
pause, Tab turbo, Esc pause menu.

Gamepads (XInput, DualShock, Switch and any with an SDL mapping): the first one
connected is P1 and the second P2; d-pad or left stick, A/B/X/Y = A/B/C/D, Start
= START, Back = coin.

**F1** opens the controls menu: a drawing of the Neo Geo stick and of the MVS
coin slot, with one label per control. Choose with the arrows or the mouse;
Enter adds, Del clears, F9 restores the defaults and Tab switches player. It is
saved in `~/.config/mslug-sdl/input.cfg` (`%APPDATA%\mslug-sdl\input.cfg` on
Windows; another one with `--input-config`). A `gamecontrollerdb.txt` next to
that file adds mappings for unusual gamepads.

### Start screen

`mslug-sdl` opens on a start screen, with the machine still off: play, load
BIOS, load ROM, settings, multiplayer (beta, local network), high scores,
credits and quit. A strip at the bottom shows the state of the BIOS, the ROM and
the gamepads, and the version. On `PLAY` the machine boots like the real one:
the BIOS memory test and then the logo. It works with the mouse, with arrows,
Enter and Esc, or with the gamepad.

Two zips are needed: the Neo Geo BIOS one (`neogeo.zip`) and
the Metal Slug romset (`mslug.zip`, with or without the BIOS inside). The BIOS is
always loaded from the first, even if the romset has its own. Pick them with
the system dialog (zenity or kdialog on Linux) or drop them on the window, which
tells which is which. They are remembered.

During the game, **Esc** (or Guide) opens the pause menu: continue, restart,
settings, main menu (ends the game) and quit. Restarting is the same as
switching off and on; it is not available while recording or replaying.

The settings have tabs (Q/E, PgUp/PgDn or LB/RB):

- **Screen**: CRT filters, original 45:44 pixel aspect, what to draw on the
  black bars, full screen, language and updates. The filter has a preview: the game's
  "HOW TO PLAY" seen through it, recorded once from your ROM (`tutorial.clip`,
  next to `input.cfg`).
- **Sound**: volume and mute.
- **Game**: smooth or accurate speed; BIOS region; and, except with
  `--original`, lives, difficulty, weapon and cheats. None of it can be
  changed once the game has started.
- **Controls**: keys, buttons and connected gamepads.

They are saved in `prefs.cfg`, next to `input.cfg`; the command line options win
over what is saved. `--no-menu` starts the game directly (so do recording,
replaying, `--auto-coin` and `--shot-at`).

The menus are in Spanish and English: the language comes from the system and is
changed in the settings (`mslug_core::lang`).

### Updates

On opening, the program asks GitHub for the latest release of this repository;
pre-releases do not count and nothing else is sent. If it is newer, `UPDATE`
downloads the package of the system, checks it against `SHA256SUMS.txt`, checks
that the new executable starts, puts it in place of the old one and opens it
again. On Android, the system asks before installing the APK. Without internet
there is only a notice. Executables built at home have no version and do not
update. Code: `mslug-sdl/src/update.rs` and `Updater.java`.

### Scores and memory card

**High scores** are saved in `scores.bin`, next to `input.cfg`
(`mslug_core::scores`): it is the battery-backed RAM of the arcade board, so they
also appear in the game's own table. The settings and bookkeeping of the BIOS
test mode go with them (`MSLUG_BOOT=test` to enter it), and the machine's clock
is set when it is switched on. They are not used on the network, when recording,
when replaying, or with `--frames`, `--auto-coin` or `--shot-at`.

The **memory card** works the same way, in `memcard.bin`: at the end of a game
"SAVE?" is asked and, if saved, the next one asks "LOAD?" to continue from the
same mission. It starts empty when recording and replaying.

### Image

If the window is wider (or taller) than the game, the **black bars** are
decorated: military plate, the plate with Marco and Tarma (the default; the
sprites come from your ROM, not from the repository), ambient light or nothing.

`--filter none|smooth|scanlines|arcade|tv|pvm|cabinet` chooses the filter on the command line;
with a filter, F12 also saves the filtered screenshot.

The filters (`mslug-core::post`, shared with Android) imitate how the Neo Geo
looked: 320×224 (304 visible) with a 6 MHz pixel clock, on a 15 kHz arcade
monitor (MVS) or a TV (AES). They draw scanlines with a Gaussian beam that widens
with brightness, a phosphor mask (aperture grille, slots or dots), glow,
curvature and vignette.

On PC they are drawn by the GPU (`crates/mslug-sdl/src/gpu.rs` and `crt.glsl`,
with SDL2's OpenGL renderer) at the real resolution of the window. Without
OpenGL, or with `MSLUG_GPU=0`, the CPU computes them up to 1440 lines; the
settings preview and the filtered F12 screenshot always use the CPU.

### Network multiplayer (beta)

The multiplayer page (PC and Android) creates rooms and finds them on the local
network. Whoever creates the room chooses its settings (name, speed, region,
lives, difficulty, weapon, cheats and delay); whoever joins sees them, plays with
them and gets their own back on leaving. The creator is P1 and the other P2. Once
both are in, each one chooses a soldier; the machine does not boot until both are
ready. If they choose the same one P1 keeps it, unless the room has the "Same
character" cheat. Then the game starts by itself, and each player uses their own
player 1 controls.

It is deterministic lockstep: only the inputs travel (TCP 47210; rooms are
announced over UDP 47211), and every 60 frames the RAM is compared to detect a
desync.

Both need the same files: same version of the port, same romset **and same
BIOS** (a `mslug.zip` with the BIOS inside lacks the Z80 one and would desync
against a separate `neogeo.zip`; the room is shown as having another ROM). Quick
test on one PC:

```sh
./target/release/mslug-sdl --net-host            # creates the room
./target/release/mslug-sdl --net-join 127.0.0.1  # joins it
```

From the Android emulator the PC is `10.0.2.2` (the room list looks there by
itself).

### Building and cleaning

- `./build.sh pc [--release]` or `cargo pc [--release]`: `mslug-sdl`. With
  `--windows`, the `.exe`; with `--without-interpreter`, `mslug-port`, which has only
  the port.
  The window title is just "Metal Slug"; `--title-info` adds the mode, the fps,
  the frame and the unported routines.
- `./build.sh pc --debug-menu [--release]` (or
  `cargo build -p mslug-sdl --features debug-menu`): a separate build with a
  `DEBUG` tab in the settings.
  - Boot into the game, any mission, the BIOS test mode, the sound test or the
    scene selector (the last two save no scores).
  - Speed from x1/8 to x8 and frame by frame, and a panel with data of the port.
    In game: F6 panel, F7 pause and advance one frame, F8 / F9 slower / faster,
    P resume.
  - Record new games (`records/partida-NNNN.txt`, never over an existing one) and
    replay those in `records/`; without that folder, in `records/` next to
    `input.cfg`.
  - Force things in the running game (weapons, Slug, enemies, clock; F4 repeats).
- `./build.sh debugger`: `mslug-debug`, the game surrounded by panels that
  show its tasks, objects and memory, and that can stop it or go back.
- `./build.sh android [--release]` or `cargo android [--release]`: native
  libraries and APKs.
- `./clean.sh`: deletes what cargo and the Android project have built (`--dry-run`
  only lists it).

What `build.sh` builds is copied to `ejecutables/`.

On GitHub, `.github/workflows/ci.yml` builds and tests the game on Linux, Windows
and macOS (x86-64 and ARM64) and builds the Android APKs. It is started by hand:
Actions > ci > Run workflow. With a version it also publishes a release with that
number and the description; without one, the results are only the artifacts of the
run. A version with a dash (`1.1-beta1`) is published as a pre-release, which nobody
is offered as an update. The release includes `SHA256SUMS.txt`, needed to update. They need nothing installed (SDL2 is inside). GitHub's macOS machines are
often full: the release does not wait for them, and its macOS files are added when
they are ready. If all the attempts fail, "Re-run failed jobs" tries again.

Each run signs the APKs with a new key, so Android does not update one with
another (`UPDATE` in the app does not work either). To always use the same one, save a debug keystore in the repository
secret `ANDROID_KEYSTORE` (`base64 -w0 ~/.android/debug.keystore`). The run fails if
the APKs do not carry that signature.

### Android

Native app with touch controls (position, size and colour can be changed),
gamepads and keyboard, cheats, CRT filters, two players on one device and local
network multiplayer (beta, also against the PC). The ROM is imported from the app
itself.

### Reproducing the verification from scratch

On any Linux with stable Rust and the ROM in `internal/mslug.zip`:

```bash
cargo test --release -p mslug-game -p mslug-bridge -p mslug-core
cargo build --release
tools/sandbox/vsuite.sh build/vsuite                    # full battery (about 4 minutes with 24 threads)
```

The battery plays dozens of games in parallel (demo, random inputs, the six
missions, the ending, memory card) and compares the game, the sound, the drawing
and the cycles. It exits with an error if anything does not match. The ones that
use our own recordings (`records/`, not in the repository) are skipped if they
are missing.

What no game reaches has its own tests:

```bash
B=./target/release/mslug
$B verify-card                                          # BIOS memory card
$B verify-test                                          # test mode, fault screen and service card
$B verify-test --slots                                  # game registration at power-on
tools/cycles/singles.sh build/singles                   # routines no game reaches
$B verify-system --replay game.txt                      # a game of yours, recorded with mslug-sdl --record
$B progress                                             # figures of the Status table
```

Which checks each change needs: [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).

## Status

The whole game is ported: it can be played from start to finish without emulating
the 68000. `mslug-sdl --only-manual` proves it: it would stop at the first routine
that is not ported.

| | |
|---|---|
| Game | everything that can be reached is ported; no routine is pending |
| BIOS (`asia-s3`) | boot, animation, bookkeeping, memory and service cards, test mode and fault screen |
| Sound | the Z80 program, ported; the YM2610 chip is still emulated |
| Video | our own drawing, identical to the chip pixel by pixel |
| Timing | every routine counts its cycles; no known mismatch |
| Battery | 0 failures in 47 games |

`mslug progress` gives 4311 of 7887 functions (54.66 %; 75.73 % of the bytes).
That count only includes those with a Rust function of their own. The rest are
pieces that already live inside another ported function, or code that nothing
reaches in the original.

Details in [PORT_STATUS.md](PORT_STATUS.md).

## License

Copyright (c) 2026 Santitub. Licensed under either of [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option.

Some files of the emulated hardware and the fonts have their own terms, listed in
[THIRD_PARTY.md](THIRD_PARTY.md).

Unless you say otherwise, any contribution you submit is licensed as above,
without additional terms.
