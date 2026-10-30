/* @ts-self-types="./eden_converter.d.ts" */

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
    static __wrap(ptr) {
        const obj = Object.create(WorldScan.prototype);
        obj.__wbg_ptr = ptr;
        WorldScanFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        WorldScanFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_worldscan_free(ptr, 0);
    }
    /**
     * Column inspector (Stage O.4): block column `(x, y)` in absolute Eden block coordinates
     * (`y` = the second horizontal axis), top-down, as JSON ([`inspect::ColumnInspection`]).
     * `eden_bytes` must be the file this scan was built from. `mapping_json` is the mapping
     * to resolve Minecraft blocks with (absent = the default mapping), so the result tracks
     * the user's edits.
     *
     * Raw worlds: a slice read. ZIP/gzip: resumes from the nearest seek checkpoint, so at
     * most [`seek::CHECKPOINT_INTERVAL`] bytes are inflated per call.
     * @param {Uint8Array} eden_bytes
     * @param {number} x
     * @param {number} y
     * @param {string | null} [mapping_json]
     * @returns {string}
     */
    inspect_column(eden_bytes, x, y, mapping_json) {
        let deferred4_0;
        let deferred4_1;
        try {
            const ptr0 = passArray8ToWasm0(eden_bytes, wasm.__wbindgen_malloc);
            const len0 = WASM_VECTOR_LEN;
            var ptr1 = isLikeNone(mapping_json) ? 0 : passStringToWasm0(mapping_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            var len1 = WASM_VECTOR_LEN;
            const ret = wasm.worldscan_inspect_column(this.__wbg_ptr, ptr0, len0, x, y, ptr1, len1);
            var ptr3 = ret[0];
            var len3 = ret[1];
            if (ret[3]) {
                ptr3 = 0; len3 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred4_0 = ptr3;
            deferred4_1 = len3;
            return getStringFromWasm0(ptr3, len3);
        } finally {
            wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
        }
    }
    /**
     * Raster dimensions the map canvas should allocate, plus enough context (`step`,
     * `chunk_bbox`, `world_max_z`) for the web app to map a click back to Eden chunk
     * coordinates and size the Z-range sliders.
     * @returns {string}
     */
    map_info_json() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.worldscan_map_info_json(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * Eden block type per map pixel (`width * height` bytes, `0` = empty) for the same
     * range — the map's orientation-arrow overlay reads this (Stage O.3).
     * @param {number} z_min
     * @param {number} z_max
     * @returns {Uint8Array}
     */
    render_ids(z_min, z_max) {
        const ret = wasm.worldscan_render_ids(this.__wbg_ptr, z_min, z_max);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * Re-render the map for `[z_min, z_max]` (inclusive), from the cached digest — no
     * `.eden` re-read. Returns raw RGBA bytes, `width * height * 4` long (see
     * `map_info_json` for the dimensions).
     * @param {number} z_min
     * @param {number} z_max
     * @returns {Uint8Array}
     */
    render_map(z_min, z_max) {
        const ret = wasm.worldscan_render_map(this.__wbg_ptr, z_min, z_max);
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * The scan's [`pipeline::ConversionReport`] (world name, version, chunk-size-detection
     * rule, column counts, etc.) plus the digest's own `step`/`bands`, as JSON.
     * @returns {string}
     */
    report_json() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.worldscan_report_json(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) WorldScan.prototype[Symbol.dispose] = WorldScan.prototype.free;

/**
 * Convert a `.eden` world to a Minecraft world ZIP.
 *
 * `options_json`, when present, deserializes to [`ConvertOptions`] — one evolving JSON blob
 * rather than a growing list of positional args (Phase 9 added `region` alongside the
 * existing `vanilla_terrain`/`full_bright`; `#[serde(default)]` on `ConvertOptions` means an
 * absent key, an absent object entirely, or an old serialized payload missing `region` all
 * still parse to today's defaults). This mirrors how `mapping_json` already crosses the
 * WASM boundary — the established idiom here, not a new one.
 * @param {Uint8Array} eden_bytes
 * @param {string | null} [mapping_json]
 * @param {string | null} [options_json]
 * @returns {Uint8Array}
 */
export function convert(eden_bytes, mapping_json, options_json) {
    const ptr0 = passArray8ToWasm0(eden_bytes, wasm.__wbindgen_malloc);
    const len0 = WASM_VECTOR_LEN;
    var ptr1 = isLikeNone(mapping_json) ? 0 : passStringToWasm0(mapping_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    var len1 = WASM_VECTOR_LEN;
    var ptr2 = isLikeNone(options_json) ? 0 : passStringToWasm0(options_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    var len2 = WASM_VECTOR_LEN;
    const ret = wasm.convert(ptr0, len0, ptr1, len1, ptr2, len2);
    if (ret[3]) {
        throw takeFromExternrefTable0(ret[2]);
    }
    var v4 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
    wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
    return v4;
}

/**
 * Return the default block mapping as JSON (for the web UI to display).
 * @returns {string}
 */
export function default_mapping_json() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.default_mapping_json();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}

/**
 * Export a rectangular region of a `.eden` world to a static-geometry format.
 *
 * `format`: `"obj" | "vmf" | "json" | "vox"`. `options_json` deserializes to
 * [`ExportOptions`] — `region` is required; the rest are VMF-only tuning knobs (ignored by
 * the other three formats). Runs the same container-detection ladder as `convert()`/
 * `scan_world` via `open_source`.
 * @param {Uint8Array} eden_bytes
 * @param {string} format
 * @param {string | null} [options_json]
 * @returns {Uint8Array}
 */
export function export_region(eden_bytes, format, options_json) {
    const ptr0 = passArray8ToWasm0(eden_bytes, wasm.__wbindgen_malloc);
    const len0 = WASM_VECTOR_LEN;
    const ptr1 = passStringToWasm0(format, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len1 = WASM_VECTOR_LEN;
    var ptr2 = isLikeNone(options_json) ? 0 : passStringToWasm0(options_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    var len2 = WASM_VECTOR_LEN;
    const ret = wasm.export_region(ptr0, len0, ptr1, len1, ptr2, len2);
    if (ret[3]) {
        throw takeFromExternrefTable0(ret[2]);
    }
    var v4 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
    wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
    return v4;
}

/**
 * Every Minecraft 1.12 block this converter can emit, as JSON `[{"name":…,"id":…}]`.
 * The web UI's block picker is built from this, so it cannot offer a block the writer
 * would reject.
 * @returns {string}
 */
export function known_block_names_json() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.known_block_names_json();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}

/**
 * [`export::MAX_EXPORT_VOXELS`], for the web app's live region-size estimate — so the UI's
 * cap check can't drift from the one the Rust side actually enforces.
 * @returns {number}
 */
export function max_export_voxels() {
    const ret = wasm.max_export_voxels();
    return ret;
}

/**
 * Migrate a mapping file to the current schema and return it as JSON.
 *
 * Accepts either schema: the pre-Phase-6 numeric form (`{"id": 67, "meta": 2}`) or the
 * current named form (`{"name": "minecraft:stone_stairs", "properties": {…}}`). The web
 * app runs every imported file through this rather than migrating in TypeScript, so
 * there is exactly one implementation of the migration.
 * @param {string} mapping_json
 * @returns {string}
 */
export function migrate_mapping_json(mapping_json) {
    let deferred3_0;
    let deferred3_1;
    try {
        const ptr0 = passStringToWasm0(mapping_json, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.migrate_mapping_json(ptr0, len0);
        var ptr2 = ret[0];
        var len2 = ret[1];
        if (ret[3]) {
            ptr2 = 0; len2 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred3_0 = ptr2;
        deferred3_1 = len2;
        return getStringFromWasm0(ptr2, len2);
    } finally {
        wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
    }
}

/**
 * The orientation table (Stage O.1) as JSON: per directional Eden id, its shape, family,
 * compass direction (north = map-up) and solid sides. See `orientation.rs`.
 * @returns {string}
 */
export function orientation_table_json() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.orientation_table_json();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}

/**
 * The paint colour palette (`colors::PAINT_RGB`, index 0 = no-paint sentinel, 1–54 = the
 * game's paint colours) as JSON `[[r,g,b], ...]`. Added in Phase 9 (region-picker + export
 * work) so the web app's swatch palette has one home — `colors.rs` — rather than a second,
 * hand-copied `EDEN_PAINT_COLORS` table in `web/src/types.ts` that could drift from it.
 * @returns {string}
 */
export function paint_colors_json() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.paint_colors_json();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}

/**
 * The full Minecraft 1.12 registry (R.1) as JSON: one record per block, by its current
 * flattened name — `{name, legacy: {id, name}, properties, category, shapes, tags, rgb,
 * top_rgb}` (`working/rules-engine-plan-2026-10-30.md` §4.5). `properties` lists only what
 * 1.12 can store; `rgb` is `null` until `tools/gen_colors.py` has been run. Will replace
 * [`known_block_names_json`] once the picker moves over (U.3).
 * @returns {string}
 */
export function registry_json() {
    let deferred1_0;
    let deferred1_1;
    try {
        const ret = wasm.registry_json();
        deferred1_0 = ret[0];
        deferred1_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
    }
}

/**
 * Scan a `.eden` world's surface into a [`WorldScan`] handle, for the region-picker map.
 * Runs the *same* container-detection ladder as `convert()` (via `open_indexed_source`) so
 * raw/ZIP/gzip worlds are all scannable, not just raw ones.
 * @param {Uint8Array} eden_bytes
 * @returns {WorldScan}
 */
export function scan_world(eden_bytes) {
    const ptr0 = passArray8ToWasm0(eden_bytes, wasm.__wbindgen_malloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.scan_world(ptr0, len0);
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return WorldScan.__wrap(ret[0]);
}
function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        __wbg___wbindgen_throw_ea4887a5f8f9a9db: function(arg0, arg1) {
            throw new Error(getStringFromWasm0(arg0, arg1));
        },
        __wbindgen_cast_0000000000000001: function(arg0, arg1) {
            // Cast intrinsic for `Ref(String) -> Externref`.
            const ret = getStringFromWasm0(arg0, arg1);
            return ret;
        },
        __wbindgen_init_externref_table: function() {
            const table = wasm.__wbindgen_externrefs;
            const offset = table.grow(4);
            table.set(0, undefined);
            table.set(offset + 0, undefined);
            table.set(offset + 1, null);
            table.set(offset + 2, true);
            table.set(offset + 3, false);
        },
    };
    return {
        __proto__: null,
        "./eden_converter_bg.js": import0,
    };
}

const WorldScanFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_worldscan_free(ptr, 1));

function getArrayU8FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint8ArrayMemory0().subarray(ptr / 1, ptr / 1 + len);
}

function getStringFromWasm0(ptr, len) {
    return decodeText(ptr >>> 0, len);
}

let cachedUint8ArrayMemory0 = null;
function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function isLikeNone(x) {
    return x === undefined || x === null;
}

function passArray8ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 1, 1) >>> 0;
    getUint8ArrayMemory0().set(arg, ptr / 1);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passStringToWasm0(arg, malloc, realloc) {
    if (realloc === undefined) {
        const buf = cachedTextEncoder.encode(arg);
        const ptr = malloc(buf.length, 1) >>> 0;
        getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
        WASM_VECTOR_LEN = buf.length;
        return ptr;
    }

    let len = arg.length;
    let ptr = malloc(len, 1) >>> 0;

    const mem = getUint8ArrayMemory0();

    let offset = 0;

    for (; offset < len; offset++) {
        const code = arg.charCodeAt(offset);
        if (code > 0x7F) break;
        mem[ptr + offset] = code;
    }
    if (offset !== len) {
        if (offset !== 0) {
            arg = arg.slice(offset);
        }
        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
        const ret = cachedTextEncoder.encodeInto(arg, view);

        offset += ret.written;
        ptr = realloc(ptr, len, offset, 1) >>> 0;
    }

    WASM_VECTOR_LEN = offset;
    return ptr;
}

function takeFromExternrefTable0(idx) {
    const value = wasm.__wbindgen_externrefs.get(idx);
    wasm.__externref_table_dealloc(idx);
    return value;
}

let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
cachedTextDecoder.decode();
const MAX_SAFARI_DECODE_BYTES = 2146435072;
let numBytesDecoded = 0;
function decodeText(ptr, len) {
    numBytesDecoded += len;
    if (numBytesDecoded >= MAX_SAFARI_DECODE_BYTES) {
        cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
        cachedTextDecoder.decode();
        numBytesDecoded = len;
    }
    return cachedTextDecoder.decode(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}

const cachedTextEncoder = new TextEncoder();

if (!('encodeInto' in cachedTextEncoder)) {
    cachedTextEncoder.encodeInto = function (arg, view) {
        const buf = cachedTextEncoder.encode(arg);
        view.set(buf);
        return {
            read: arg.length,
            written: buf.length
        };
    };
}

let WASM_VECTOR_LEN = 0;

let wasmModule, wasmInstance, wasm;
function __wbg_finalize_init(instance, module) {
    wasmInstance = instance;
    wasm = instance.exports;
    wasmModule = module;
    cachedUint8ArrayMemory0 = null;
    wasm.__wbindgen_start();
    return wasm;
}

async function __wbg_load(module, imports) {
    if (typeof Response === 'function' && module instanceof Response) {
        if (typeof WebAssembly.instantiateStreaming === 'function') {
            try {
                return await WebAssembly.instantiateStreaming(module, imports);
            } catch (e) {
                const validResponse = module.ok && expectedResponseType(module.type);

                if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                    console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                } else { throw e; }
            }
        }

        const bytes = await module.arrayBuffer();
        return await WebAssembly.instantiate(bytes, imports);
    } else {
        const instance = await WebAssembly.instantiate(module, imports);

        if (instance instanceof WebAssembly.Instance) {
            return { instance, module };
        } else {
            return instance;
        }
    }

    function expectedResponseType(type) {
        switch (type) {
            case 'basic': case 'cors': case 'default': return true;
        }
        return false;
    }
}

function initSync(module) {
    if (wasm !== undefined) return wasm;


    if (module !== undefined) {
        if (Object.getPrototypeOf(module) === Object.prototype) {
            ({module} = module)
        } else {
            console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
        }
    }

    const imports = __wbg_get_imports();
    if (!(module instanceof WebAssembly.Module)) {
        module = new WebAssembly.Module(module);
    }
    const instance = new WebAssembly.Instance(module, imports);
    return __wbg_finalize_init(instance, module);
}

async function __wbg_init(module_or_path) {
    if (wasm !== undefined) return wasm;


    if (module_or_path !== undefined) {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }

    if (module_or_path === undefined) {
        module_or_path = new URL('eden_converter_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync, __wbg_init as default };
