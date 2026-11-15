/* tslint:disable */
/* eslint-disable */

/**
 * A scanned world's sampled surface digest, held on the WASM side across repeated
 * `render_map` calls (one per Z-slider tick) so the `.eden` file is never re-read for that.
 *
 * ⚠️ **Documented departure from this crate's free-functions-only WASM boundary
 * convention** (every other `#[wasm_bindgen]` export above is a plain function taking and
 * returning owned data). A digest is tens of MB and cannot cross the boundary re-serialized
 * as JSON on every slider tick — so this is a stateful handle instead. **`wasm-bindgen`
 * does NOT free this for you**: the JS side must call `.free()` on the object before
 * replacing it with a new scan (loading a second world without doing so leaks the first).
 * `web/src/hooks/useWorldScan.ts` is where that obligation is discharged.
 *
 * Since O.4 it also keeps the world's directory and, for ZIP/gzip, a seek index, so
 * `inspect_column` can re-read one column without a full re-stream. It does **not** keep the
 * file: the caller passes the same bytes back in, and a cheap fingerprint check refuses
 * different ones.
 */
export class WorldScan {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Column inspector (Stage O.4): block column `(x, y)` in absolute Eden block coordinates
     * (`y` = the second horizontal axis), top-down, as JSON ([`inspect::ColumnInspection`]).
     * `eden_bytes` must be the file this scan was built from. `mapping_json` is the mapping
     * to resolve Minecraft blocks with (absent = the default mapping), so the result tracks
     * the user's edits.
     *
     * Raw worlds: a slice read. ZIP/gzip: resumes from the nearest seek checkpoint, so at
     * most [`seek::CHECKPOINT_INTERVAL`] bytes are inflated per call.
     */
    inspect_column(eden_bytes: Uint8Array, x: number, y: number, mapping_json?: string | null): string;
    /**
     * Raster dimensions the map canvas should allocate, plus enough context (`step`,
     * `chunk_bbox`, `world_max_z`) for the web app to map a click back to Eden chunk
     * coordinates and size the Z-range sliders.
     */
    map_info_json(): string;
    /**
     * Eden block type per map pixel (`width * height` bytes, `0` = empty) for the same
     * range — the map's orientation-arrow overlay reads this (Stage O.3).
     */
    render_ids(z_min: number, z_max: number): Uint8Array;
    /**
     * Re-render the map for `[z_min, z_max]` (inclusive), from the cached digest — no
     * `.eden` re-read. Returns raw RGBA bytes, `width * height * 4` long (see
     * `map_info_json` for the dimensions).
     */
    render_map(z_min: number, z_max: number): Uint8Array;
    /**
     * The scan's [`pipeline::ConversionReport`] (world name, version, chunk-size-detection
     * rule, column counts, etc.) plus the digest's own `step`/`bands`, as JSON.
     */
    report_json(): string;
}

/**
 * Read any mapping file (v1, v2 or v3), validate it, and return
 * `{"mapping": <normalised v3, user layer only>, "diagnostics": […], "migrated_from": 1 | 2 | null}`
 * (`working/rules-engine-plan-2026-10-30.md` §8–9). A file that can't be read at all
 * (`json_syntax`, `unknown_schema`, `not_a_mapping`) gives `"mapping": null` and the one
 * fatal diagnostic; anything else imports, with broken rules flagged and skipped.
 */
export function check_mapping_json(mapping_json: string): string;

/**
 * Convert a `.eden` world to a Minecraft world ZIP.
 *
 * `options_json`, when present, deserializes to [`ConvertOptions`] — one evolving JSON blob
 * rather than a growing list of positional args (Phase 9 added `region` alongside the
 * existing `vanilla_terrain`/`full_bright`; `#[serde(default)]` on `ConvertOptions` means an
 * absent key, an absent object entirely, or an old serialized payload missing `region` all
 * still parse to today's defaults). This mirrors how `mapping_json` already crosses the
 * WASM boundary — the established idiom here, not a new one.
 */
export function convert(eden_bytes: Uint8Array, mapping_json?: string | null, options_json?: string | null): Uint8Array;

/**
 * Classic as a v2 per-id table in 1.12 names, for the pre-Stage-U mapping editor. Delete
 * with U (plan §9.2: `presets_json()` replaces it).
 */
export function default_mapping_json(): string;

/**
 * The Eden block table (R.4) as JSON: per id 1–127, `{id, name, shape, direction, groups}`.
 */
export function eden_blocks_json(): string;

/**
 * Explain one combo (plan §9.1): the result, the winning layer/rule, the rule trace and any
 * shape fallbacks. `{"error": …}` when the mapping can't be read.
 */
export function explain_json(mapping_json: string, block_type: number, paint: number): string;

/**
 * Export a rectangular region of a `.eden` world to a static-geometry format.
 *
 * `format`: `"obj" | "vmf" | "json" | "vox"`. `options_json` deserializes to
 * [`ExportOptions`] — `region` is required; the rest are VMF-only tuning knobs (ignored by
 * the other three formats). Runs the same container-detection ladder as `convert()`/
 * `scan_world` via `open_source`.
 */
export function export_region(eden_bytes: Uint8Array, format: string, options_json?: string | null): Uint8Array;

/**
 * The block groups mapping rules can name (R.4): `[{id, label, members}]`.
 */
export function groups_json(): string;

/**
 * Every Minecraft 1.12 block this converter can emit, as JSON `[{"name":…,"id":…}]`.
 * The web UI's block picker is built from this, so it cannot offer a block the writer
 * would reject.
 */
export function known_block_names_json(): string;

/**
 * The built-in materials (R.3) with their slots: `[{id, label, cube, stairs, slab, fence, wall,
 * door, trapdoor, pane, stairs_fallback}]`. Slots are flattened names, or suffixes for the dyed
 * materials; `null` = 1.12 has none.
 */
export function materials_json(): string;

/**
 * [`export::MAX_EXPORT_VOXELS`], for the web app's live region-size estimate — so the UI's
 * cap check can't drift from the one the Rust side actually enforces.
 */
export function max_export_voxels(): number;

/**
 * Bring an imported v1/v2 mapping file up to the v2 named form the pre-Stage-U editor edits
 * (numeric pairs renamed). Refuses a v3 file, which that editor can't show. Conversions
 * don't need this — `convert()` reads every schema — and new code should use
 * [`check_mapping_json`], which returns v3. Delete with U.
 */
export function migrate_mapping_json(mapping_json: string): string;

/**
 * The orientation table (Stage O.1) as JSON: per directional Eden id, its shape, family,
 * compass direction (north = map-up) and solid sides. See `orientation.rs`.
 */
export function orientation_table_json(): string;

/**
 * The paint colour palette (`colors::PAINT_RGB`, index 0 = no-paint sentinel, 1–54 = the
 * game's paint colours) as JSON `[[r,g,b], ...]`. Added in Phase 9 (region-picker + export
 * work) so the web app's swatch palette has one home — `colors.rs` — rather than a second,
 * hand-copied `EDEN_PAINT_COLORS` table in `web/src/types.ts` that could drift from it.
 */
export function paint_colors_json(): string;

/**
 * The paint-grid row/column selectors (R.4): `{rows, cols, special}`, each `{id, paints}`.
 */
export function paint_selectors_json(): string;

/**
 * Built-in presets (plan §9.2): `[{id, label, rules}]`.
 */
export function presets_json(): string;

/**
 * The full Minecraft 1.12 registry (R.1) as JSON: one record per block, by its current
 * flattened name — `{name, legacy: {id, name}, properties, category, shapes, tags, rgb,
 * top_rgb}` (`working/rules-engine-plan-2026-10-30.md` §4.5). `properties` lists only what
 * 1.12 can store; `rgb` is `null` until `tools/gen_colors.py` has been run. Will replace
 * [`known_block_names_json`] once the picker moves over (U.3).
 */
export function registry_json(): string;

/**
 * Resolve `combos_json` (`[[type, paint], …]`) under a mapping file (any schema; empty =
 * Classic): per combo `{type, paint, result, source, fallbacks}`. An unreadable mapping or
 * combo list gives `{"error": <diagnostic>}`. The palette's per-edit call.
 */
export function resolve_combos_json(mapping_json: string, combos_json: string): string;

/**
 * Scan a `.eden` world's surface into a [`WorldScan`] handle, for the region-picker map.
 * Runs the *same* container-detection ladder as `convert()` (via `open_indexed_source`) so
 * raw/ZIP/gzip worlds are all scannable, not just raw ones.
 */
export function scan_world(eden_bytes: Uint8Array): WorldScan;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_worldscan_free: (a: number, b: number) => void;
    readonly check_mapping_json: (a: number, b: number) => [number, number];
    readonly convert: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly default_mapping_json: () => [number, number];
    readonly eden_blocks_json: () => [number, number];
    readonly explain_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly export_region: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly groups_json: () => [number, number];
    readonly known_block_names_json: () => [number, number];
    readonly materials_json: () => [number, number];
    readonly max_export_voxels: () => number;
    readonly migrate_mapping_json: (a: number, b: number) => [number, number, number, number];
    readonly orientation_table_json: () => [number, number];
    readonly paint_colors_json: () => [number, number];
    readonly paint_selectors_json: () => [number, number];
    readonly presets_json: () => [number, number];
    readonly registry_json: () => [number, number];
    readonly resolve_combos_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly scan_world: (a: number, b: number) => [number, number, number];
    readonly worldscan_inspect_column: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly worldscan_map_info_json: (a: number) => [number, number];
    readonly worldscan_render_ids: (a: number, b: number, c: number) => [number, number];
    readonly worldscan_render_map: (a: number, b: number, c: number) => [number, number];
    readonly worldscan_report_json: (a: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
