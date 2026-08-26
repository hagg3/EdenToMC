# EdenToMC — Eden → Minecraft Converter

Convert [Eden World Builder](https://www.eden-game.com/) worlds into playable Minecraft
Java Edition 1.12 worlds, entirely in your browser.

[![Live App](https://img.shields.io/badge/Open_Web_App-2563eb?style=for-the-badge)](https://hagg3.github.io/EdenToMC/)

---

> **⚠️ Experimental software: expect bugs**
>
> Converted worlds may have missing blocks, incorrect terrain, broken spawns, or other
> artefacts. Use at your own risk and always keep a backup of your original `.eden` files.

---

## Using the web app

The easiest way — no building required.

**1. Open the app**
Go to **[hagg3.github.io/EdenToMC](https://hagg3.github.io/EdenToMC/)** in any modern browser (Chrome, Firefox, Safari, Edge).

**2. Drop your Eden world file**
Drag your `.eden` file onto the drop zone, or click it to browse.
Eden world files are typically found on your device at:

| Platform | Location |
|---|---|
| iOS (via Files app) | `On My iPhone → Eden` |
| Shared worlds (downloaded) | Usually a `.zip` — extract first, the `.eden` file is inside |

**3. Pick a region (optional) and a format**
Dropping a file scans the world and opens a workspace: a top-down map of every column the
world has, a Z-range slider pair, and a report panel (detected format, chunk-size-detection
rule, column counts, any unmapped block types). Drag out a box on the map — it snaps to the
16-block chunk grid — to restrict the conversion/export to part of the world; leave it at
"whole world" to convert everything. Pick an output format: **Minecraft world (ZIP)** (the
default), or one of four static-geometry exports — **Wavefront OBJ**, **Source Engine VMF**
(for Hammer/Source games), **JSON block dump**, or **MagicaVoxel VOX** — useful for pulling a
build out to inspect, 3D-print, or bring into another engine, or for shrinking a huge world
down to just the part you actually want before converting.

**4. Click Convert (or Export), then Download**
Everything runs locally in your browser — nothing is uploaded anywhere. When it finishes,
click the download button to get a ZIP.

---

## Installing the Minecraft world

1. Extract the ZIP. You'll find `level.dat` and a `region/` folder inside.
2. Open your Minecraft saves folder:
   - **Windows:** `%APPDATA%\.minecraft\saves\`
   - **macOS:** `~/Library/Application Support/minecraft/saves/`
   - **Linux:** `~/.minecraft/saves/`
3. Create a new folder inside `saves/` — name it whatever you like (e.g. `MyEdenWorld`).
4. Move `level.dat` and the `region/` folder into that new folder.
5. Launch **Minecraft Java Edition 1.12.2** → Singleplayer. Your world will appear in the list.

> **Version note:** The converter produces Minecraft 1.12 Anvil format. It will also open in many later versions via world conversion, but 1.12.2 gives the most faithful result.

---

## Customising block mapping

Eden has 111 block types and 54 paint colours. The converter ships with a default mapping, but you can change how every block translates:

1. Click **"Show block mapping editor"** below the drop zone.
2. Blocks are grouped into sections (Core, Ramps, Sides, Special, Expansion Pack). Expand any group to edit it.
3. For each Eden block you can set two things:
   - **Unpainted → MC Block** — which Minecraft block to use when the Eden block has no paint applied.
   - **When Painted →** — which coloured Minecraft block family to use when the Eden block *is* painted. Options:
     - `None` — always use the unpainted block, ignore paint.
     - `Concrete` — maps paint colour to one of Minecraft's 16 concrete colours.
     - `Wool` — same for wool.
     - `Stained Glass` — same for stained glass.
     - `Terracotta` — same for stained hardened clay.
4. Click **Export JSON** to save your mapping. Click **Import JSON** to reload it on a future visit.

---

## Building from source

### Prerequisites

| Tool | Install |
|---|---|
| Rust (stable) | [rustup.rs](https://rustup.rs) |
| wasm32 target | `rustup target add wasm32-unknown-unknown` |
| wasm-pack | `cargo install wasm-pack` |
| Node.js 18+ | [nodejs.org](https://nodejs.org) |

### Steps

```bash
# 1. Clone the repo
git clone https://github.com/hagg3/EdenToMC.git
cd EdenToMC

# 2. Build the Rust WASM module (outputs to web/src/wasm/)
cd converter
wasm-pack build --target web --out-dir ../web/src/wasm

# 3. Install frontend dependencies
cd ../web
npm install

# 4. Start the dev server (hot-reload)
npm run dev
# → opens at http://localhost:5173

# 5. Or build a production bundle
npx tsc && npx vite build
# → output in web/dist/
```

To rebuild the WASM after changing Rust code, re-run step 2. `npm run dev` does **not**
rebuild it automatically.

---

## How it works

```
.eden file (binary)
      │
      ▼
  Rust / WASM  (converter/src/)
  ├─ eden.rs      Parse binary header, chunk directory, and chunk columns
  ├─ block_map.rs Map each Eden block type + paint byte → Minecraft block ID + metadata
  ├─ nbt.rs       Encode Minecraft NBT (big-endian binary)
  ├─ anvil.rs     Pack NBT chunks into Anvil region files (.mca)
  └─ level_dat.rs Generate level.dat (world name, seed, spawn, game rules)
      │
      ▼
  lib.rs  ──►  convert(bytes, mappingJson?) → Uint8Array  (a ZIP archive)
      │
      ▼
  Browser downloads  WorldName-minecraft.zip
  containing:  level.dat  +  region/r.X.Z.mca
```

**Eden file format** (reverse-engineered): see [`CLAUDE.md`](CLAUDE.md) for the full,
up-to-date format notes (header layout, axis convention, chunk directory, chunk-size
detection) and [`working/PLAN-2026-08-22.md`](working/PLAN-2026-08-22.md) for the current
implementation roadmap.

**Coordinate mapping**: the converter recenters the world so the player's position becomes Minecraft chunk (0, 0).

**Colour support**: Eden's 54 paint colours are mapped to Minecraft block families (wool, concrete, stained glass, terracotta). The mapping table is in `converter/src/block_map.rs`.

**Region picker + static-geometry export**: a second path alongside the Minecraft-conversion
one above, added for the region map/OBJ/VMF/JSON/VOX workflow. `scan_world()` runs one
streaming pass building a sampled surface digest (`digest.rs`/`scan.rs`) that backs the map
and its Z-range sliders without re-reading the file per tick; `export_region()` buffers a
picked (volume-capped) region and hands it to one of four exporters under
`converter/src/export/` (ported from a sibling project, VuencEdit — see `CLAUDE.md`). Neither
path touches the Minecraft-writing code above; they're independent all the way down to the
`Region`/`RegionVoxels` types they share, which are Eden-format concepts, not
Minecraft-format ones.

---

## Project structure

```
EdenToMC/
├── converter/              Rust crate → compiled to WebAssembly
│   └── src/
│       ├── lib.rs          WASM entry points (convert, default_mapping_json)
│       ├── eden.rs         Eden binary parser
│       ├── nbt.rs          NBT encoder + zlib/gzip helpers
│       ├── anvil.rs        Anvil .mca region builder
│       ├── level_dat.rs    level.dat generator
│       └── block_map.rs    Eden→MC block + colour mapping tables
├── web/                    React + TypeScript + Vite web app
│   └── src/
│       ├── App.tsx         Drag-and-drop conversion UI
│       ├── types.ts        Shared types and block name tables
│       └── components/
│           ├── DropZone.tsx
│           └── BlockMappingEditor.tsx
├── .github/workflows/
│   ├── pages.yml           CI: build + deploy to GitHub Pages on push to main
│   └── release.yml         CI: build + attach zip to GitHub Release on tag push
├── CLAUDE.md                       Codebase notes for AI assistants
├── working/PLAN-2026-08-22.md      Implementation roadmap
└── MROB.txt                        Eden file format reverse-engineering notes
```
