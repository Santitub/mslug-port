# internal/ — your own ROM files (never committed)

For the development tools (`mslug`, `mslug-debug`, `tools/`). `mslug-sdl` does not
look here: its files are chosen on the start screen.

| Path | What it is |
|---|---|
| `mslug.zip` | MAME romset of Metal Slug (P-ROM `201-p1.bin`), with or without the Neo Geo BIOS. Default path of `--rom`. |
| `bios.zip` | Neo Geo BIOS (`neogeo.zip`). Default path of `--bios`. Without it, the command line tool uses the one inside `mslug.zip`. |
| `mslug-no-bios.zip` | Optional: the romset without the BIOS, for `tools/portcheck`. |

The port uses the ROM as a source of **data** (graphics, sound, tables) and as the
reference of `mslug verify-system`. Git ignores every `.zip`.
