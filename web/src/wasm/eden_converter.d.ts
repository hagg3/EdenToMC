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
 */
export class WorldScan {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Raster dimensions the map canvas should allocate, plus enough context (`step`,
     * `chunk_bbox`, `world_max_z`) for the web app to map a click back to Eden chunk
     * coordinates and size the Z-range sliders.
     */
    map_info_json(): string;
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
 * Return the default block mapping as JSON (for the web UI to display).
 */
export function default_mapping_json(): string;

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
 * Every Minecraft 1.12 block this converter can emit, as JSON `[{"name":…,"id":…}]`.
 * The web UI's block picker is built from this, so it cannot offer a block the writer
 * would reject.
 */
export function known_block_names_json(): string;

/**
 * [`export::MAX_EXPORT_VOXELS`], for the web app's live region-size estimate — so the UI's
 * cap check can't drift from the one the Rust side actually enforces.
 */
export function max_export_voxels(): number;

/**
 * Migrate a mapping file to the current schema and return it as JSON.
 *
 * Accepts either schema: the pre-Phase-6 numeric form (`{"id": 67, "meta": 2}`) or the
 * current named form (`{"name": "minecraft:stone_stairs", "properties": {…}}`). The web
 * app runs every imported file through this rather than migrating in TypeScript, so
 * there is exactly one implementation of the migration.
 */
export function migrate_mapping_json(mapping_json: string): string;

/**
 * The paint colour palette (`colors::PAINT_RGB`, index 0 = no-paint sentinel, 1–54 = the
 * game's paint colours) as JSON `[[r,g,b], ...]`. Added in Phase 9 (region-picker + export
 * work) so the web app's swatch palette has one home — `colors.rs` — rather than a second,
 * hand-copied `EDEN_PAINT_COLORS` table in `web/src/types.ts` that could drift from it.
 */
export function paint_colors_json(): string;

/**
 * Scan a `.eden` world's surface into a [`WorldScan`] handle, for the region-picker map.
 * Runs the *same* container-detection ladder as `convert()` (via `open_source`) so raw/ZIP/
 * gzip worlds are all scannable, not just raw ones.
 */
export function scan_world(eden_bytes: Uint8Array): WorldScan;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_worldscan_free: (a: number, b: number) => void;
    readonly convert: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly default_mapping_json: () => [number, number];
    readonly export_region: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly known_block_names_json: () => [number, number];
    readonly max_export_voxels: () => number;
    readonly migrate_mapping_json: (a: number, b: number) => [number, number, number, number];
    readonly paint_colors_json: () => [number, number];
    readonly scan_world: (a: number, b: number) => [number, number, number];
    readonly worldscan_map_info_json: (a: number) => [number, number];
    readonly worldscan_render_map: (a: number, b: number, c: number) => [number, number];
    readonly worldscan_report_json: (a: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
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
