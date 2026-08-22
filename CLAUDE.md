# CLAUDE.md — EdenToMC

Converts [Eden World Builder](https://www.eden-game.com/) `.eden` worlds into playable
Minecraft Java Edition **1.12** worlds, entirely in the browser.

> **Full audit and roadmap: [`AUDIT-2026-08-22.md`](AUDIT-2026-08-22.md).** Read it before
> making non-trivial changes — it records confirmed bugs, verified format facts, and
> several deliberate "do not do this" decisions.

## Repository layout

| Part | Where | Status |
|---|---|---|
| Rust → WASM converter | `converter/src/` | **The shipped product.** Authoritative implementation. |
| React web app | `web/` | **The shipped product.** Drag-and-drop, GitHub Pages. |
| Legacy C++ CLI | repo-root `*.cpp` / `*.h`, `EdenFileReader.vcxproj` | ⚠️ **Does not compile on any platform** — see "C++ tree" below. Do not treat as a reference except for the header struct. |

## Build commands

```bash
# WASM (must be re-run after ANY change under converter/src/)
cd converter && wasm-pack build --target web --out-dir ../web/src/wasm

# Rust tests (CI does NOT run these — run them yourself)
cd converter && cargo test

# Web frontend
cd web && npm install && npm run dev        # http://localhost:5173
cd web && npx tsc && npx vite build         # → web/dist/
```

`export PATH="$HOME/.cargo/bin:$PATH"` if the Rust toolchain isn't on PATH.

CI (`.github/workflows/pages.yml`, `release.yml`) builds the WASM and the site only.
The committed `web/src/wasm/` bundle is rebuilt by CI on push, but **not** by
`npm run dev` — rebuild it locally when iterating on Rust.

## Rust converter (`converter/src/`)

| File | Purpose |
|---|---|
| `lib.rs` | WASM entry points `convert()` / `default_mapping_json()` / `generate_world()`, plus the raw, ZIP and gzip conversion paths |
| `eden.rs` | Parse `.eden`: header, column directory, sub-chunk addressing |
| `block_map.rs` | Eden block type + paint byte → Minecraft 1.12 `{id: u8, meta: u8}` |
| `nbt.rs` | Big-endian NBT writer + zlib helper |
| `anvil.rs` | Chunk NBT + `.mca` region packing (4 KiB sectors) |
| `level_dat.rs` | `level.dat` (gzip NBT, `DataVersion` 1343) |
| `noise.rs`, `terrain.rs`, `eden_writer.rs` | Procedural generator + `.eden` writer — **dead code**, see below |

### Pipeline

```
.eden bytes (raw | ZIP | gzip, auto-detected by magic/EOCD)
  → header (192 B) → chunk directory → chunk-size detection (4 vs 16 bands)
  → per column, per band: block_map::resolve(type, paint)
  → Anvil sections (Blocks[4096] + Data[2048] nibbles)
  → r.<rx>.<rz>.mca  +  level.dat  →  output ZIP
```

Chunks are re-centred on the player's column: `out_cx = cx - player_chunk_x`.

## Eden file format — assumptions this code makes

Authoritative references, in order: the `WorldFileHeader` struct in `EdenFileLoader.h`
(the game author's own), `~/eden-world-editor/DOCUMENTATION/02-file-format.md`, and
`MROB.txt`.

### Header — 192 bytes

| Offset | Type | Field |
|---:|---|---|
| 0 | i32 | `level_seed` |
| 4 | 3× f32 | `pos` — **(x, height, y)**, see the axis note below |
| 16 | 3× f32 | `home` — same layout |
| 28 | f32 | `yaw` |
| 32 | **u64** | `directory_offset` |
| 40 | char[50] | `name` (NUL-padded ASCII) |
| **92** | i32 | `version` — **not 90** |
| 96 | char[36] | `hash` |
| **132** | u8[16] | `skycolors` — **not 130** |
| 148 | i32 | `goldencubes` |

⚠️ **`version` is at byte 92, `skycolors` at 132.** The C compiler inserts two pad bytes
after `name[50]` to 4-align `int version`. The old note in this file claiming byte 90
"because ARM allows unaligned reads" was wrong — unaligned *access* permission does not
change struct *layout*. Verified against two real files (`broken-terrain-535608.eden` and
a 74 MB game world): `i32 @ 90` = 262144, `i32 @ 92` = 4.

⚠️ **The code currently still reads/writes at 90** (`eden.rs:107`, `lib.rs:225`,
`lib.rs:456`, `eden_writer.rs:62`). This is a known, confirmed bug with a four-line fix —
see the callout in `AUDIT-2026-08-22.md` §5. Symptoms: legacy 64z worlds with a *single*
saved chunk convert to a ZIP containing only `level.dat` and no regions, silently; and
generated `.eden` files tell the game `version = 0`, which triggers its legacy block-ID
conversion.

### Axis convention — verified, do not "fix"

Eden X → MC X · Eden Y (second horizontal) → MC Z · Eden **Z (vertical)** → MC Y.

In the header vectors the **middle** f32 is the height: `pos = (x, height, y)`. Confirmed
against VuencEdit's `write_spawn` (height → bytes 20–24) and against a real world whose
`pos` is `(65543.27, 3.92, 65559.25)` at chunk ~4096. Note that one line of prose in
`~/eden-world-editor/DOCUMENTATION/02-file-format.md` reads as if the third component were
the height; VuencEdit's own code says otherwise and is the authority.

Voxel index inside a band: `x * 256 + y * 16 + z` (z = vertical, innermost).
`eden.rs` names these `(x, z, y)` with `y` vertical — same formula, different letters.

### Chunk directory

`(i32 cx, i32 cy, u64 offset)` × N — 16 bytes each, read from `directory_offset` to EOF.
The offset really is 64-bit; the u32 fallback in `eden.rs:94–103` is a leftover from
MROB's original narrow reading and should go.

⚠️ **No coordinate gate.** VuencEdit gates every row with `is_chunk_coord(c) = 0..1<<15`
(mirroring the game's `twoToOne` hash). The game itself relies on that gate to skip a
**signs section appended inside the directory region**, every row tagged `x = 0xffffffff`.
Without the gate, such rows can be admitted as chunks — and, worse, a bogus offset landing
within 131,072 bytes of a real one poisons the min-gap heuristic below, silently
downgrading a 256z world to 64z.

### Two chunk formats

| Format | Chunk size | Bands | Z range | How it's detected here |
|---|---:|---:|---|---|
| Legacy 64z | 32,768 B | 4 | 0–63 | min offset gap < 131072 |
| 256z ("New Dawn", version 5/6) | 131,072 B | 16 | 0–255 | min offset gap ≥ 131072 |
| `NewFormat256z` (2026-08 game update, `version ≤ 4` but 256z chunks) | 131,072 B | 16 | 0–255 | same min-gap path — works, but only by luck |

Each band is 8192 B: 4096 block-type bytes then 4096 paint bytes.

⚠️ **Detection is weaker than VuencEdit's.** Min-gap needs ≥2 chunks, is fooled by a sign
trailer, and the single-chunk fallback is broken by the `version` offset bug. VuencEdit's
`detect_chunk_size_by_creature_gap` is ~12 lines and fixes all three:

```
gap = directory_offset - (max_chunk_offset + candidate_size)
valid iff gap == 0 || (gap % 60 == 0 && gap / 60 <= 400)   // 400-slot × 60 B creature block
```

Both sample worlds checked during the audit have a 12,000-byte (200-slot) creature block
immediately before their directory.

### Block types

`0` air, `1` bedrock, `2` stone, `3` dirt, `4` sand, `5` leaves, `6` trunk, `7` wood,
`8` grass, `13` brick, `14` slate, `15` ice, `19` cloud, `20` water, `21` fence, `23` lava,
`24–39` ramps (4 families × S/W/N/E), `40–55` wedges, `56` shingles, `57` neon, `58` glass,
`59–61` water ¾/½/¼, `62–64` lava ¾/½/¼, `66–70` doors, `71` golden cube, `72` lightbox,
`73` flower, `74` steel, `75–79` portals, `82–111` expansion pack.
Full legacy list in `Constants.h`.

⚠️ **`112–127` (2026-08 game update) are unmapped** and fall through to stone.
`~/eden-world-editor/DOCUMENTATION/03-blocks-and-colors.md` has the donor table to port.

## Minecraft output — 1.12 is the intended target and should stay

Not a legacy accident. Eden 256z maps exactly onto MC 1.12's Y 0–255; every material
family Eden needs exists in 1.12; and the real fidelity ceiling — Eden's 54 paints vs
Minecraft's 16 dye colours — is identical in every Minecraft version, so a newer target
buys nothing. 1.12 worlds auto-upgrade through DataFixerUpper to every later release.
Full comparison of the four options: `AUDIT-2026-08-22.md` §4.

Known output-side gaps (all detailed in the audit):
- `generatorName: "default"` means **absent chunks are filled with vanilla terrain**. Real
  Eden worlds are sparse, so a converted world is Eden content embedded in random
  Minecraft landscape. A void/superflat generator should be the default.
- Chunk NBT has no `DataVersion` (only `level.dat` does).
- `SkyLight` is hard-set to `0xFF` everywhere — every cave is fully lit.
- Spawn mixes two sources: X/Z are hardcoded to 0, Y comes from `pos`. `home` is the right
  source for all three.
- The output ZIP emits a duplicate `region/` directory entry per region file.

## Key invariants and gotchas

- **`converter/src/` is the authoritative implementation.** The only thing the C++ tree is
  authoritative about is the header struct layout.
- **The conversion loop exists three times** — `convert()`, `zip_stream_convert()`,
  `gz_stream_convert()` — plus three copies of directory parsing, chunk-size detection and
  output packaging. They have **already drifted** (different offset-validity checks,
  different error behaviour on a bad `directory_offset`). Any fix here must be applied to
  all three, or the three should be collapsed first. Collapsing them is item 4 of the
  audit roadmap and is the prerequisite that makes everything else cheap.
- **All three paths use `228` as the header size.** The header is 192. For the raw path
  it's only a minimum-size check; for ZIP/gzip it's load-bearing (`read_exact(228)` then
  `skip(directory_offset - 228)`) and self-consistent only because nothing in 192..228 is
  ever read.
- **Streaming is input-only.** `AnvilArchive` holds every region in memory until
  `into_files()`, then re-deflates already-zlib-compressed payloads into another in-memory
  ZIP, which JS copies again into a `Blob`. Don't add to the output-side memory load.
- **`convert()` runs on the main thread** — no Web Worker, no progress, no cancel. The
  `setTimeout(0)` in `App.tsx` does not yield *during* the call.
- **The release profile is `opt-level = "z"` with `wasm-opt` disabled.** Measured: a 74 MB
  world converts in 1.3 s, so this is fine; don't "optimise" it without measuring.
- **Almost no test coverage.** `lib.rs:645` is the only `#[test]` and it has zero
  assertions (every check is a `println!`). CI never runs `cargo test`.
- Chunks are re-centred on the player column, so output region indices depend on
  `pos` — a world's `.mca` filenames are not a function of its Eden chunk coordinates alone.

## Dead code — decide, don't maintain

- **Terrain generator.** `terrain.rs`, `noise.rs`, `eden_writer.rs` and the
  `generate_world()` WASM export are **unreachable from the shipped app** — the Generate
  tab was removed in `15143c4` and `App.tsx` never calls it. ~600 lines of Rust plus the
  C++ `TerrainGenerator`/`Noise` pair now serve only the (unbuildable) CLI, and
  `eden_writer.rs` emits files the game reads as `version = 0`. Either re-expose it
  (after fixing the version write) or delete it. The README still documents the tab.
- **C++ tree.** Does not compile: `AnvilWriter.cpp` uses `time()` without `<ctime>`,
  `TerrainGenerator.cpp` uses `std::sqrt` without `<cmath>`. Adding those two includes
  fixes GCC/Clang — but the documented build is Visual Studio, and `EdenFileLoader.cpp` /
  `AnvilWriter.cpp` use `<unistd.h>`, `getcwd` and POSIX `mkdir(…, 0755)`, none of which
  MSVC has. Also: `main.cpp` hardcodes the input filename `FILE.eden`; `readDirectory`
  leaks every `ColumnIndex`; `Constants.h` redefines `T_SIZE`/`T_HEIGHT` from
  `EdenFileLoader.h`. Its only unique capability is MC → Eden; if that's wanted, port it
  to Rust rather than reviving the build.

## Sample data

- `broken-terrain-535608.eden` (1.0 MB) — a game re-save of a generated `TerrainGen` world:
  31 sparse columns of an 8×4 grid, a 200-slot creature block, `version = 4` at byte 92,
  and degenerate content (uniform stone in z 0–15 and 32–47, air elsewhere). Useful as a
  parse fixture; also the best available evidence that generated worlds don't survive a
  round-trip through the game.
- `~/eden-world-editor/TEST WORLDS/AJ.eden.zip` — a real 74 MB game world (2,376 chunks,
  legacy 64z, version 4). Good end-to-end fixture.

## Reference: `~/eden-world-editor` (VuencEdit)

Substantially more mature on the Eden format. Use `DOCUMENTATION/02-file-format.md`
(header, detection, directory, signs) and `03-blocks-and-colors.md` (block registry,
colour tables, 112–127 donors) as the format reference.

**Port from it:** the `version`@92 offset, `is_chunk_coord`,
`detect_chunk_size_by_creature_gap`, the 112–127 block table, and — if doing colour work —
`colors.rs`'s `PAINT_RGB` / `BLOCK_RGB` / `BLOCK_PAINT_SCALE`.

**Do not port:** mmap staging, WAL / incremental save, undo deltas, dirty tracking, the
lamp index, creature-block or directory-trailer re-emission, sidecar round-tripping. A
converter reads once and writes a new file; none of it applies here.
