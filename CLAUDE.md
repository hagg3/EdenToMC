# CLAUDE.md — EdenToMC

Converts [Eden World Builder](https://www.eden-game.com/) `.eden` worlds into playable
Minecraft Java Edition **1.12** worlds, entirely in the browser.

> **Full audit: [`AUDIT-2026-08-22.md`](AUDIT-2026-08-22.md).** Read it before making
> non-trivial changes — it records confirmed bugs, verified format facts, and several
> deliberate "do not do this" decisions.
>
> **Roadmap: [`working/ROADMAP.md`](working/ROADMAP.md)** — the status index (stages,
> rows, model/effort, gates). **Every agent session that completes work from it must flip
> the row's state there (and in the row's plan doc, if any) before finishing.** This applies
> regardless of which doc a task was originally framed against — the roadmap is the single
> source of truth for what's done. Current direction (block-mapping UX, orientation, rules
> engine): [`working/UX-AUDIT-2026-10-29.md`](working/UX-AUDIT-2026-10-29.md).
> [`working/PLAN-2026-08-22.md`](working/PLAN-2026-08-22.md) is the historical record of
> phases 0–9; its open phases 7–8 continue as the roadmap's Stage W.

## Repository layout

| Part | Where | Status |
|---|---|---|
| Rust → WASM converter | `converter/src/` | **The shipped product.** Authoritative implementation. |
| React web app | `web/` | **The shipped product.** Drag-and-drop, GitHub Pages. |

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

⚠️ **`wasm32-unknown-unknown` needs a rustup toolchain, not Homebrew's `rustc`** (which has
no wasm32 std). If `~/.rustup/toolchains/<...>/bin` was populated by extracting an archive
(e.g. with an unzip GUI tool rather than `rustup` itself), macOS may tag every binary in it
`com.apple.quarantine`. On a **sandboxed/offline** machine that can reach general HTTPS but
not Apple's Gatekeeper verification endpoints specifically, the *first* invocation of a
quarantined binary doesn't fail — it **hangs forever at process startup** (visibly stuck at
`_dyld_start`, 0% CPU, indistinguishable from a network-idle wait), which reads exactly like
"wasm-pack/cargo is stuck resolving something" and is easy to mistake for a `cargo metadata`
network hang. Fix: `xattr -dr com.apple.quarantine <toolchain-dir>` (recursive — the
attribute is per-file, not per-directory). If a plain binary still hangs after that, the
same class of check can also trigger off other install-provenance metadata; copying the
toolchain to a path with no such attributes at all (e.g. `cp -R <toolchain> /tmp/rust &&
xattr -cr /tmp/rust`) is the reliable fallback and is what actually unblocked the Phase 9
WASM rebuild in this repo's history — earlier phases' "could not verify `wasm-pack build` in
this environment" notes were almost certainly hitting this same issue, not a genuine missing
wasm32 target.

CI (`.github/workflows/pages.yml`, `release.yml`) builds the WASM and the site only.
The committed `web/src/wasm/` bundle is rebuilt by CI on push, but **not** by
`npm run dev` — rebuild it locally when iterating on Rust.

## Rust converter (`converter/src/`)

| File | Purpose |
|---|---|
| `lib.rs` | WASM entry points `convert()` / `default_mapping_json()` / `scan_world()` / `export_region()` / `paint_colors_json()` / `max_export_voxels()`, container detection (gzip magic → ZIP EOCD → raw, factored into `open_source`/`AnySource`) |
| `eden.rs` | `.eden` format: `EdenHeader::parse`, directory parsing, chunk-size detection, `ColumnBands` |
| `source.rs` | `ColumnSource`: `SliceSource` (raw) and `StreamSource<O: StreamOpener>` (ZIP, gzip) |
| `pipeline.rs` | The one conversion loop: `convert_columns`, `WorldWriter`/`Anvil112`, `ConversionReport`, `package_zip` |
| `block_map.rs` | The **Classic** default layer in flattened names (`classic_entry`); `CompiledMapping` — user rules → preset → Classic → stone, flattened to a 256 × 256 table for the per-voxel path, plus per-combo `source`; the v1/v2 per-id types and `migrate_v2` (R.2) |
| `rules.rs` *(R.2)* | Mapping schema v3: parse, normalise, `Diagnostic` (flag + skip), outputs (explicit block with directional auto-fill, material → `materials.rs`) |
| `materials.rs` *(R.3)* | The 80 built-in materials (`{"material": "spruce"}`): slots `cube stairs slab fence wall door trapdoor pane` + `stairs_fallback`; `Material::produce` resolves per Eden shape (ramp → stairs with the Eden facing → borrowed stairs → cube; door → its door → `oak_door`; portal/fluid/plant fall through), recording each `ShapeFallback`. Ids are file format: add, don't rename |
| `explain.rs` *(R.5)* | `resolve_combos_json` / `explain_json` / `materials_json` / `presets_json`: recompile per call, per-combo result + source + rule trace; unreadable input → `{"error": diagnostic}` |
| `eden_blocks.rs` *(R.4)* | Eden names, `EdenShape` per id, rule groups (`ramps`, `wood_family`, …), paint selectors; `eden_blocks_json`/`groups_json`/`paint_selectors_json` |
| `historical_defaults.rs` *(R.2)* | Every shipped default mapping as numbers; migration treats a slot equal to any of them as untouched. **Append Classic here whenever it changes** |
| `mc112.rs` | `minecraft:*` name + properties ↔ 1.12 `{id, meta}`, in two vocabularies: **flattened (1.21) names** over the full generated registry (`flat_to_numeric` / `flat_from_numeric` / `find_block` / `registry_json()`, R.1, for schema v3), and the **frozen 1.12-name table** (`to_numeric` / `from_numeric`) that v1/v2 files use (Classic moved to flattened names in R.2). Also runs backwards, to migrate legacy numeric mapping files |
| `mc112_registry.rs`, `mc112_colors.rs` *(R.1)* | **Generated, don't edit.** Every 1.12 state by flattened name, with stored-only properties, legacy `(id, meta)`, category, shape, safety tags; aliases, collisions, 1.21-only names. From `converter/tools/gen_registry.py` over vendored PrismarineJS `minecraft-data` (`tools/data/`). Colours from `tools/gen_colors.py`, run 2026-10-30 on the user's 1.12.2 jar: 433 of 449 blocks coloured, the 16 left null are entity-rendered or invisible (air, barrier, chests, signs, bed, banners, skulls, portals, structure_void, moving_piston). `TEXTURE_OVERRIDES` in the script covers fluids, plants, shulker boxes, `*_wood`, infested blocks |
| `nbt.rs` | Big-endian NBT writer + zlib helper |
| `orientation.rs` *(O.1)* | Per directional Eden id (ramps, wedges, doors, portals): shape, family, compass direction (north = map-up), solid sides; `orientation_table_json()` WASM export |
| `anvil.rs` | Chunk NBT + `.mca` region packing (4 KiB sectors) |
| `level_dat.rs` | `level.dat` (gzip NBT, `DataVersion` 1343) |
| `colors.rs` *(Phase 9)* | `BLOCK_RGB`/`PAINT_RGB`/`BLOCK_PAINT_SCALE`/`block_color`, ported from VuencEdit — the one colour table for the map renderer, OBJ materials, and VMF materials |
| `region.rs` *(Phase 9)* | `Region` — chunk-granular XZ, block-granular Z sub-volume, shared by region-restricted conversion and every static-geometry export |
| `digest.rs` *(Phase 9)* | `WorldDigest` (sampled per-band-top surface summary) + `render_map` — the region-picker map's backing store, built once per scan and reused across every Z-slider tick |
| `scan.rs` *(Phase 9)* | `scan_source` — one streaming pass building a `WorldDigest`, mirroring `pipeline::convert_columns`'s column walk but sampling instead of converting |
| `seek.rs` *(O.4)* | Random access into ZIP/gzip: `IndexedOpener` (a `StreamOpener` that checkpoints `miniz_oxide`'s `InflateState` every 32 MiB on its first pass), `SeekIndex::read_at`, `ColumnAccess::read_column`. Scan + inspector only; `convert()`/`export_region()` keep `ZipOpener`/`GzOpener` |
| `inspect.rs` *(O.4)* | `inspect()` → `ColumnInspection`: one block column top-down as runs, resolved through `CompiledMapping` + the writer's door-partner rule, with recentred MC x/z |
| `export/` *(Phase 9)* | `mod.rs` (`RegionVoxels`/`RegionCollector`/`MAX_EXPORT_VOXELS`), `obj.rs`, `vmf.rs`, `json.rs`, `vox.rs` — the four static-geometry exporters, ported from VuencEdit's `export.rs`/`vmf_export.rs` |

### Pipeline

```
.eden bytes (raw | ZIP | gzip, auto-detected by magic/EOCD)
  → source::{SliceSource | StreamSource}
       header (192 B) → chunk directory → chunk-size detection (4 vs 16 bands)
  → pipeline::convert_columns — per column, per band: CompiledMapping::lookup(type, paint)
  → pipeline::Anvil112 — sections (Blocks[4096] + Data[2048] nibbles), r.<rx>.<rz>.mca, level.dat
  → pipeline::package_zip
```

Collapsed into this single path in Phase 3 (2026-08-22); before that the loop, the
directory parse, the detection and the packaging each existed three times over.

Chunks are re-centred on the player's column: `out_cx = cx - player_chunk_x`. Columns are
converted in ascending file-offset order, so output bytes are deterministic.

## Eden file format — assumptions this code makes

Authoritative references, in order: the `WorldFileHeader` struct in
`working/reference/WorldFileHeader.h` (preserved from the now-deleted C++ tree — it's the
game author's own struct), `~/eden-world-editor/DOCUMENTATION/02-file-format.md`, and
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

✅ **Fixed in Phase 2 (2026-08-22).** `EdenHeader::parse` reads `version` at 92 — one site
since Phase 3, for all three containers. The old symptom — legacy 64z worlds with a
*single* saved chunk silently converting to a ZIP containing only `level.dat` — is pinned
by `converter/tests/parse_tests.rs` and `conversion_tests.rs`. Confirmed against four real
worlds, in all of which `i32 @ 90` is exactly `version << 16`. `skycolors` is parsed by
nobody: the field was dropped from `EdenHeader` in Phase 3 as dead weight.

### Axis convention — verified, do not "fix"

Eden X → MC X · Eden Y (second horizontal) → MC Z · Eden **Z (vertical)** → MC Y.

In the header vectors the **middle** f32 is the height: `pos = (x, height, y)`. Confirmed
against VuencEdit's `write_spawn` (height → bytes 20–24) and against a real world whose
`pos` is `(65543.27, 3.92, 65559.25)` at chunk ~4096. Note that one line of prose in
`~/eden-world-editor/DOCUMENTATION/02-file-format.md` reads as if the third component were
the height; VuencEdit's own code says otherwise and is the authority.

Voxel index inside a band: `x * 256 + y * 16 + z` (z = vertical, innermost).
`eden::eden_voxel_idx` names these `(x, z, y)` with `y` vertical — same formula, different
letters.

### Chunk directory

`(i32 cx, i32 cy, u64 offset)` × N — 16 bytes each, read from `directory_offset` onwards
(capped at `DIRECTORY_READ_LIMIT`, 4 MiB ≈ 262 K rows). The offset really is 64-bit and is
read as such — the old u32 fallback was removed in Phase 3.

✅ **Coordinate gate — ported in Phase 4.** `eden::is_chunk_coord(c) = (0..1<<15)` mirrors
the game's `twoToOne` hash constraint and is applied to *both* coordinates of every row,
alongside `offset >= 192 && offset < directory_offset`. This is what skips the **signs
section the game appends inside the directory region** (every row tagged `x = 0xffffffff`).
The severe case it closes is not the junk chunk: it is that one bogus offset near a real
one poisons min-gap and silently downgrades a 256z world to 64z. `quarry` has 12 such rows
and they dragged its minimum column gap down to 60 bytes.

### Two chunk formats

| Format | Chunk size | Bands | Z range |
|---|---:|---:|---|
| Legacy 64z | 32,768 B | 4 | 0–63 |
| 256z ("New Dawn", version 5/6) | 131,072 B | 16 | 0–255 |
| `NewFormat256z` (2026-08 game update) | 131,072 B | 16 | 0–255 |

Each band is 8192 B: 4096 block-type bytes then 4096 paint bytes.

**Detection precedence** (`eden::detect_chunks_per_column`, hardened in Phase 4):

1. `version >= 5` → 16 bands. Trustworthy only since the byte-92 fix.
2. **Creature-gap** — VuencEdit's `detect_chunk_size_by_creature_gap`, ported verbatim:
   ```
   gap = directory_offset - (max_chunk_offset + candidate_size)
   valid iff gap == 0 || (gap % 60 == 0 && gap / 60 <= 400)   // 400-slot × 60 B creature block
   ```
   Only one candidate can ever pass — the two differ by 98,304 and `98304 % 60 == 24`. It
   works on single-column worlds and is immune to a poisoned directory. Verified on all
   four `TESTERS/` worlds: the two legacy ones leave a 12,000-byte (200-slot) creature
   block, the two 256z ones 24,000 (400-slot).
3. Min-gap (smallest distance between consecutive column offsets) — kept only as a
   fallback. It needs ≥2 columns and is **confirmed wrong on a real world**:
   `quarry-NewFormat256z.zip`'s legitimate columns are 107,072 bytes apart despite being
   131,072-byte 256z columns, so min-gap called it 64z and threw away z 64–255 of 30,000
   columns until Phase 4.
4. Otherwise the `version` field's implication.

The rule that fired is recorded in `ConversionReport::chunk_size_rule`. Note `quarry` is
`version = 5`, so the older claim that `NewFormat256z` means "256z chunks behind
`version ≤ 4`" does not match the only specimen we have — detection does not rely on it.

Column reads are clamped to `min(next_column_offset, directory_offset)` and zero-filled
beyond, so a short-span column never reads its neighbour's blocks (or directory rows) as
terrain.

### Block types

`0` air, `1` bedrock, `2` stone, `3` dirt, `4` sand, `5` leaves, `6` trunk, `7` wood,
`8` grass, `13` brick, `14` slate, `15` ice, `19` cloud, `20` water, `21` fence, `23` lava,
`24–39` ramps (4 families × S/W/N/E), `40–55` wedges, `56` shingles, `57` neon, `58` glass,
`59–61` water ¾/½/¼, `62–64` lava ¾/½/¼, `66–70` doors, `71` golden cube, `72` lightbox,
`73` flower, `74` steel, `75–79` portals, `82–111` expansion pack,
`112–127` the 2026-08 game update's blocks. Full list in `converter/src/eden_blocks.rs`.

✅ **`112–127` mapped in Phase 6.** Their names come from the game's `Constants.h` (`~/emod`), but
no stock art exists, so each reuses its donor block's mapping exactly, per VuencEdit's donor table
in `~/eden-world-editor/DOCUMENTATION/03-blocks-and-colors.md`. Before Phase 6 all 16 fell
through to stone. Any type the mapping does not cover still converts to stone — but is now
counted into `ConversionReport::unknown_block_types` rather than being silent.

## Minecraft output — 1.12 is the intended target and should stay

Not a legacy accident. Eden 256z maps exactly onto MC 1.12's Y 0–255; every material
family Eden needs exists in 1.12; and the real fidelity ceiling — Eden's 54 paints vs
Minecraft's 16 dye colours — is identical in every Minecraft version, so a newer target
buys nothing. 1.12 worlds auto-upgrade through DataFixerUpper to every later release.
Full comparison of the four options: `AUDIT-2026-08-22.md` §4.

✅ **Fixed in Phase 5 (2026-08-22).** Formerly "known output-side gaps" (audit §2.4–2.7,
§5.6, §5.12), all single-site fixes threaded through a new `pipeline::ConvertOptions`
(`vanilla_terrain`, `full_bright`), defaults chosen and opt-ins kept for the old behaviour:
- `generatorName` defaults to `"flat"` / void (`"3;minecraft:air;1;"`) instead of
  `"default"`, so absent chunks stay empty instead of filling with vanilla overworld
  terrain. `vanilla_terrain: true` restores the old behaviour.
- Chunk NBT root now carries `DataVersion: 1343`, alongside `level.dat`'s.
- `SkyLight`/`LightPopulated` stay hard-lit by default (`full_bright: true`); setting it
  `false` omits the light arrays and sets `LightPopulated: 0` so Minecraft relights on
  load.
- Spawn now comes entirely from `home` (bytes 16–27), not a mix of `pos.y` and a
  hardcoded X/Z=0 — and `home`'s X/Z go through the same player-chunk recentre as every
  block in the world (`pipeline::Anvil112::into_files`), or spawn lands outside the
  converted terrain.
- `package_zip` hoists `add_directory("region/")` out of the per-file loop — one entry,
  not one per region file.
- NBT strings are sanitised (`nbt::sanitize_nbt_string`) to drop NUL and non-BMP
  characters before being written, since NBT is Modified UTF-8 and `str::len()` isn't a
  byte-accurate proxy for it otherwise.

Not done in this phase: an in-game load test in real Minecraft (audit's stated gate) —
verify before relying on the void generator or the spawn fix on a real save.

## Block mapping — the schema is symbolic, the writer is numeric

✅ **Since R.2 (2026-11-15) mapping files are schema 3: ordered rules over a Classic default layer**
(`working/rules-engine-plan-2026-10-30.md`, as-built §6.1). v3 names blocks in flattened (1.21) names; v1/v2 per-id
tables (below) are read in 1.12 names and migrated to `imported` rules on load, with slots equal to any shipped default
dropped. A broken rule never fails a conversion: it is flagged in `ConversionReport::mapping_diagnostics` and skipped.
Only unreadable JSON / a newer schema refuses a file. `check_mapping_json()` is the v3 entry point; the pre-Stage-U
editor still edits v2 through `default_mapping_json()` / `migrate_mapping_json()`. What follows describes the v2 schema
and the Phase 6 decisions that Classic still embodies.

✅ **Changed in Phase 6 (2026-08-22).** The mapping file users export and import names
blocks and their properties; only `mc112.rs` knows numbers.

```json
"24": {
  "unpainted": { "name": "minecraft:stone_stairs", "properties": { "facing": "south" } },
  "painted_family": "none"
}
```

- **`mc112::to_numeric` / `from_numeric`** are the only translation, and they are the same
  table run in both directions. Metadata is modelled as the **sum** of each property's
  contribution, which is how every 1.12 family in the table packs it.
- **An unknown block name is an error** at mapping-parse time, not a silent stone. An
  unknown *property* is ignored (1.12 blocks carry render-only properties worth no table
  entry); an unknown property *value* is an error.
- **Legacy numeric files migrate on load.** `BlockRef` is an untagged enum, so
  `{"id": 67, "meta": 2}` still parses and `mapping_from_json` rewrites it. A pair the
  table does not model stays numeric rather than failing — a hand-edited file still
  converts. The web app imports through the `migrate_mapping_json()` WASM export, so
  there is one implementation of the migration, in Rust.
  `converter/tests/data/legacy-default-mapping.json` is a real pre-Phase-6 export and
  pins it.
- **`CompiledMapping` is the hot path.** The whole mapping is flattened to a 256 × 256
  table of `(id, meta)` once, at `Anvil112::new` — so a voxel costs two array indexes, and
  `Anvil112::new` is now fallible (that is where a bad block name surfaces).

### Fidelity decisions taken in Phase 6

| Change | Detail |
|---|---|
| `112–127` | Mapped to their donors (above). |
| Fluids | Water and lava ¾/½/¼ use real fluid levels 2/4/6 — 1.12 renders a fluid at ≈ `(8 - level)/8`. Previously all water levels were full water and partial *lava* was glowstone while only ¼ was lava. |
| Paint on natural blocks | Sand and trunk → terracotta, grass → concrete, leaves → wool, ice → stained glass. A painted sand block used to lose its paint entirely. |
| Ramps | Unchanged mapping, now pinned by a test: Eden's ramp direction is its high edge and 1.12's stair `facing` is the direction it ascends toward, so S/W/N/E → meta 2/1/3/0. **Still unverified in a running game.** |
| Diagnostics | `ConversionReport::unknown_block_types` — `(type, voxel count)`, most frequent first. Phase 7 surfaces it in the UI. |

**Deliberately not done in Phase 6** (decided, not forgotten): wedges 40–55 stay
walls/fences rather than corner stairs (since F.3: full blocks); doors 66–70 stay five
identical plain doors (since F.4: lower halves with facing S/W/N/E + an upper half, lone
halves → air, counted in `ConversionReport::orphan_door_halves`; since R.3 an upper half takes the door block
of the lower half below it, `pipeline::door_half`); ladder
(18) and vine (22) stay jungle planks and mossy cobblestone, because 1.12's real ladder and
vine are attachment blocks that pop off without a supporting wall. Ramps and wedges also
keep `painted_family: "none"` — 1.12 has no coloured stairs, so honouring paint there would
replace a slope with a solid cube, and the shape is worth more than the hue.

## Key invariants and gotchas

- **`converter/src/` is the authoritative implementation.** There is no C++ tree anymore
  (deleted — see "Decisions" below); the `WorldFileHeader` struct is preserved as
  documentation at `working/reference/WorldFileHeader.h`.
- **There is exactly one conversion loop** (Phase 3). Containers differ only in their
  `ColumnSource`; everything downstream — recentring, the voxel loop, the block map,
  packaging — has a single implementation. Do not add a fourth path; add a `ColumnSource`.
- **`eden::HEADER_SIZE` is 192**, used by every path, and it is load-bearing in the stream
  readers (`read_exact(192)` then `skip(directory_offset - 192)`). The old `228` constant
  is gone.
- **`Anvil112` is still the only `WorldWriter`** — that half of the old "deliberately" line
  is unchanged; nothing added in Phase 9 implements the trait. What *is* superseded is the
  broader "don't add more exporters" spirit that line used to carry: Phase 9 added four
  (OBJ/VMF/JSON/VOX, `converter/src/export/`), deliberately **not** through `WorldWriter` —
  none of them write a Minecraft world, so the trait was never the right seam for them. See
  `export/mod.rs`'s module doc and `pipeline.rs`'s top doc comment for the full reasoning.
  They go through `export::RegionCollector`/`RegionVoxels` instead — buffer a bounded region
  in one streaming pass, then mesh with full neighbour access, which `WorldWriter`'s
  one-column-at-a-time shape can't give a face-culling/greedy-meshing exporter.
- **`convert()`'s `options_json` param (Phase 9) is the boundary's one evolving-JSON-blob
  idiom, now used twice.** `ConvertOptions` (`vanilla_terrain`, `full_bright`, `region`)
  derives `Deserialize` with a container-level `#[serde(default)]`, so an absent key, an
  absent object, or an old serialized payload missing `region` entirely all still parse to
  today's defaults — this is what let `region` get added without another positional
  WASM-boundary parameter. `export_region()`'s `options_json` (→ `ExportOptions`) is the same
  idiom, except `region` is *required* there (no whole-world default makes sense for a
  volume-capped static export — see `export::MAX_EXPORT_VOXELS`'s doc comment).
- **`WorldScan` (Phase 9, `lib.rs`) is the one documented exception to the free-functions-
  only WASM boundary** every other export here follows. A scanned world's digest is tens of
  MB and can't be re-serialized to JSON on every Z-slider tick, so `scan_world()` returns a
  stateful class handle instead (`.report_json()` / `.map_info_json()` / `.render_map(zMin,
  zMax)` / `.render_ids` / `.inspect_column(bytes, x, y, mapping)`). Since O.4 it also holds the
  directory and, for ZIP/gzip, a seek index — but **not the file**: `inspect_column` takes the
  bytes again and refuses a different file by fingerprint (length + first/last 256 bytes). ⚠️ **`wasm-bindgen` does not free it for you** — the JS side must call `.free()`
  before replacing it with a new scan or on unmount, or the old scan's WASM memory leaks.
  `web/src/hooks/useWorldScan.ts` is the one place that obligation is discharged; any new
  caller of `scan_world()` must go through that hook rather than calling it directly.
- **Streaming is input-only.** `AnvilArchive` holds every region in memory until
  `into_files()`, then re-deflates already-zlib-compressed payloads into another in-memory
  ZIP, which JS copies again into a `Blob`. Don't add to the output-side memory load.
- **`convert()` runs on the main thread** — no Web Worker, no progress, no cancel. The
  `setTimeout(0)` in `App.tsx` does not yield *during* the call. Same for `export_region()`
  and `scan_world()` (Phase 9) — neither got a Worker either.
- **`web/src/wasm/`'s regenerated `.gitignore`**: `wasm-pack build` writes a `.gitignore`
  containing a bare `*` into its `--out-dir` by default, which — since this directory is
  committed, not gitignored (see "Build commands" above) — would silently stop every future
  `git add` from picking up bundle changes. Delete that file after every local
  `wasm-pack build` before committing; it is not tracked and should not be.
- **The release profile is `opt-level = "z"` with `wasm-opt` disabled.** Measured: a 74 MB
  world converts in 1.3 s, so this is fine; don't "optimise" it without measuring.
- **Tests live in `converter/tests/`** (`fixtures.rs`, `golden.rs`, `parse_tests.rs`,
  `conversion_tests.rs`, `block_map_tests.rs`, `rules_tests.rs` (R.2 gates), `testers.rs`, plus
  `tests/data/legacy-default-mapping.json`) and CI runs `cargo test` plus
  `cargo clippy --all-targets -- -D warnings`. The golden-output tests canonicalize each
  `.mca` before hashing, so they pin content rather than sector placement or ZIP
  timestamps. `conversion_tests::all_three_paths_agree_on_*` feeds one world through raw,
  ZIP and gzip and demands identical output — that is the drift regression test, and any
  change to `source.rs` must keep it green. `testers.rs` pins a golden hash per real world.
  `registry_tests.rs` (R.1) checks the generated registry against the vendored
  `legacy.json`, the frozen v2 table and Classic, and runs `gen_registry.py --check` and
  `gen_colors.py --self-test` (skipped green without `python3`). After editing the
  generator or its inputs, re-run `python3 tools/gen_registry.py` from `converter/`.
- Chunks are re-centred on the player column, so output region indices depend on
  `pos` — a world's `.mca` filenames are not a function of its Eden chunk coordinates alone.

## Decisions taken (Phase 0 of the plan)

- **Legacy C++ tree — deleted.** It never compiled on any platform. Its only unique
  capability was MC → Eden; if that's ever wanted, it should be a Rust rewrite (the
  `AnvilReader` mis-decoded 1.16+ packing and dropped 1.18+ sections), not a port. The
  `WorldFileHeader` struct is kept as documentation at
  `working/reference/WorldFileHeader.h`.
- **Mapping JSON schema — changed** (Phase 6, decided in the plan up front). Named block
  states with a properties map, numeric `(id, meta)` moved inside the writer, legacy files
  migrated on import. See "Block mapping" above.
- **Terrain generator — deleted.** `terrain.rs`, `noise.rs`, `eden_writer.rs` and the
  `generate_world()` WASM export were unreachable from the shipped app (the Generate tab
  was removed from the UI in `15143c4`, and `App.tsx` never called it). The repo is now
  purely a converter with no `.eden` writer.

## Sample data

### `TESTERS/` — the real-world corpus (gitignored)

Four real worlds covering every format × container the converter supports. **Not committed**
(280 MB, one member inflating to 3.97 GB), so `converter/tests/testers.rs` skips green when
they are absent. Point `EDENTOMC_TESTERS` elsewhere to relocate them; run the three heavy
ones with `cargo test --release -- --ignored`.

| File | Container | Version | Bands | Columns | Size |
|---|---|---:|---:|---:|---|
| `a-BlockmapWIP-Legacy64z.eden` | raw | 4 | 4 | 39 | 1.3 MB |
| `AJ-Legacy64z.eden.zip` | zip | 4 | 4 | 2376 | 467 KB → 78 MB |
| `Diane-NewDawn256z.eden` | raw | 5 | 16 | 2128 | 279 MB |
| `quarry-NewFormat256z.zip` | zip | 5 | 16 | 30311 | 15.8 MB → **3.97 GB** |

All four have their lowest column offset at exactly **192** — independent confirmation of
the header size. `quarry`'s `directory_offset` is 3,971,350,720, above `i32::MAX`: keep that
field `u64` end to end.

### Committed fixtures

- `broken-terrain-535608.eden` (1.0 MB) — a game re-save of a generated `TerrainGen` world:
  31 sparse columns of an 8×4 grid, a 200-slot creature block, `version = 4` at byte 92,
  and degenerate content (uniform stone in z 0–15 and 32–47, air elsewhere). **Keep it** —
  along with the synthetic fixtures in `converter/tests/fixtures.rs` it is the only real
  coverage CI ever executes, since `TESTERS/` is not committed.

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
