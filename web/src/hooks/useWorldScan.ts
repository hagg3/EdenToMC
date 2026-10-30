import { useCallback, useEffect, useRef, useState } from "react";
import type { BlockRef } from "../types";

/** Mirrors `lib.rs`'s `MapInfo` (WorldScan::map_info_json). */
export interface MapInfo {
  width: number;
  height: number;
  step: number;
  /** `(cx_min, cz_min, cx_max, cz_max)`. */
  chunk_bbox: [number, number, number, number];
  world_max_z: number;
}

/** Mirrors `pipeline::ConversionReport`, flattened with the digest's own step/bands
 * (`WorldScan::report_json`). */
export interface ScanReport {
  world_name: string;
  version: number;
  chunks_per_column: number;
  chunk_size_rule: string;
  directory_rows: number;
  rejected_rows: number;
  columns_converted: number;
  columns_truncated: number;
  columns_empty: number;
  sections_written: number;
  player_chunk_x: number;
  player_chunk_z: number;
  unknown_block_types: [number, number][];
  columns_skipped_by_region: number;
  digest_step: number;
  digest_bands: number;
}

/** Mirrors `inspect::Run` (Stage O.4): consecutive voxels, top-down, with one conversion. */
export interface InspectionRun {
  /** Inclusive Eden z range = Minecraft y. */
  z_top: number;
  z_bottom: number;
  block_type: number;
  paint: number;
  /** What the run converts to under the mapping passed in. */
  mc: BlockRef;
  /** Why `mc` isn't just the mapping's entry: unmapped type (→ stone), or a door half with no partner (→ air). */
  note: "unknown_type" | "orphan_door" | null;
}

/** Mirrors `inspect::ColumnInspection` (`WorldScan::inspect_column`). */
export interface ColumnInspection {
  /** Absolute Eden block coordinates (`y` = second horizontal axis). */
  x: number;
  y: number;
  cx: number;
  cz: number;
  local_x: number;
  local_y: number;
  /** Minecraft X/Z after the player-chunk recentre every conversion applies. */
  mc_x: number;
  mc_z: number;
  /** `false` = the world never saved this chunk column. */
  present: boolean;
  height: number;
  runs: InspectionRun[];
}

/** The subset of the `WorldScan` WASM class this hook drives. */
export interface WorldScanHandle {
  report_json(): string;
  map_info_json(): string;
  render_map(zMin: number, zMax: number): Uint8Array;
  render_ids(zMin: number, zMax: number): Uint8Array;
  inspect_column(bytes: Uint8Array, x: number, y: number, mappingJson?: string | null): string;
  free(): void;
}

/**
 * Owns a `WorldScan` WASM handle's lifecycle — the one place the memory-leak obligation
 * documented on `WorldScan` in `converter/src/lib.rs` actually gets discharged.
 *
 * ⚠️ `WorldScan` holds tens of MB of WASM linear memory and `wasm-bindgen` does **not**
 * free it when the JS wrapper object is garbage collected — only an explicit `.free()`
 * call does. This hook calls it before installing a new scan and on unmount, so loading a
 * second world (or leaving the page) can't leak the first/last one's digest.
 */
export function useWorldScan(scanWorld: ((bytes: Uint8Array) => WorldScanHandle) | null) {
  const scanRef = useRef<WorldScanHandle | null>(null);
  const [mapInfo, setMapInfo] = useState<MapInfo | null>(null);
  const [report, setReport] = useState<ScanReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const free = useCallback(() => {
    if (scanRef.current) {
      try {
        scanRef.current.free();
      } catch {
        // Already freed (e.g. StrictMode double-invoke) — nothing to do.
      }
      scanRef.current = null;
    }
  }, []);

  // Free on unmount — covers navigating away entirely, not just loading a new world.
  useEffect(() => free, [free]);

  const scan = useCallback(
    (bytes: Uint8Array) => {
      if (!scanWorld) return;
      free(); // release the previous scan's WASM memory before replacing it
      setError(null);
      try {
        const handle = scanWorld(bytes);
        scanRef.current = handle;
        setMapInfo(JSON.parse(handle.map_info_json()) as MapInfo);
        setReport(JSON.parse(handle.report_json()) as ScanReport);
      } catch (e) {
        setMapInfo(null);
        setReport(null);
        setError(String(e));
      }
    },
    [scanWorld, free],
  );

  const renderMap = useCallback((zMin: number, zMax: number): Uint8Array | null => {
    if (!scanRef.current) return null;
    try {
      return scanRef.current.render_map(zMin, zMax);
    } catch (e) {
      setError(String(e));
      return null;
    }
  }, []);

  const renderIds = useCallback((zMin: number, zMax: number): Uint8Array | null => {
    if (!scanRef.current) return null;
    try {
      return scanRef.current.render_ids(zMin, zMax);
    } catch {
      return null;
    }
  }, []);

  /** One block column, top-down (Stage O.4). `bytes` must be the file that was scanned; the
   * Rust side refuses a different one. Throws on a read error, so the caller can show it. */
  const inspectColumn = useCallback(
    (bytes: Uint8Array, x: number, y: number, mappingJson: string | null): ColumnInspection | null => {
      if (!scanRef.current) return null;
      return JSON.parse(scanRef.current.inspect_column(bytes, x, y, mappingJson)) as ColumnInspection;
    },
    [],
  );

  return { scan, renderMap, renderIds, inspectColumn, mapInfo, report, error, clear: free };
}
