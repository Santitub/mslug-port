# Third-party material

`LICENSE-MIT` and `LICENSE-APACHE` cover the code of this project, including the
emulator in `crates/neogeo-hw` (pydmg-neogeo, by Santitub). The following
keeps its own terms (`src/...` is inside `crates/neogeo-hw`).

| What | Comes from | Terms |
|---|---|---|
| `src/audio/ym2610.rs`, `src/audio/fm.rs`: FM, ADPCM-A, ADPCM-B and SSG synthesis | ymfm, Aaron Giles | [BSD-3-Clause](licenses/BSD-3-Clause.txt) |
| `src/memory/upd4990a.rs` | MAME (`upd1990a.cpp`), Curt Coder and hap | [BSD-3-Clause](licenses/BSD-3-Clause.txt) |
| `src/graphics/video.rs`, `src/graphics/palette_lut.rs`, `src/memory/{cmc,cmc_tables,pcm2,pvc,prot}.rs` | MAME | [BSD-3-Clause](licenses/BSD-3-Clause.txt) |
| Barlow Condensed and Black Ops One fonts | their authors | SIL Open Font License, next to each font |

Metal Slug and Neo Geo belong to their owners. This project is not affiliated
with them, includes no ROM, and its licence grants no rights over the original
game.
