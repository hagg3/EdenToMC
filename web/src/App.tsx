import React, { useEffect, useState, useRef, useCallback, useMemo } from "react";
import { DropZone } from "./components/DropZone";
import { BlockMappingEditor } from "./components/BlockMappingEditor";
import { WorldMap, RegionBox } from "./components/WorldMap";
import { parseOrientationTable, type OrientationEntry } from "./lib/orientationGlyphs";
import { ReportPanel } from "./components/ReportPanel";
import { ColumnInspector } from "./components/ColumnInspector";
import { RegionControls } from "./components/RegionControls";
import { BlockMapping } from "./types";
import { WorldScanHandle, useWorldScan, type ColumnInspection } from "./hooks/useWorldScan";
import {
  chromeButton, chromeButtonAccent, glassPanel, recessedWell,
  spinnerStyle, bannerStyle, colors, ACCENT_HEX,
} from "./styles/designSystem";

type Phase = "idle" | "working" | "done" | "error";
type ExportFormat = "mc" | "obj" | "vmf" | "json" | "vox";

type WasmModule = {
  convert: (bytes: Uint8Array, mappingJson?: string | null, optionsJson?: string | null) => Uint8Array<ArrayBufferLike>;
  migrate_mapping_json: (json: string) => string;
  default_mapping_json: () => string;
  paint_colors_json: () => string;
  max_export_voxels: () => number;
  scan_world: (bytes: Uint8Array) => WorldScanHandle;
  orientation_table_json: () => string;
  export_region: (bytes: Uint8Array, format: string, optionsJson?: string | null) => Uint8Array<ArrayBufferLike>;
};

const FORMAT_LABELS: { value: ExportFormat; label: string }[] = [
  { value: "mc", label: "Minecraft world (ZIP)" },
  { value: "obj", label: "Wavefront OBJ" },
  { value: "vmf", label: "Source Engine VMF" },
  { value: "json", label: "JSON block dump" },
  { value: "vox", label: "MagicaVoxel VOX" },
];

export default function App() {
  const wasmRef = useRef<WasmModule | null>(null);
  const [wasmReady, setWasmReady] = useState(false);

  const [file, setFile] = useState<File | null>(null);
  const [fileBytes, setFileBytes] = useState<Uint8Array | null>(null);
  const [phase, setPhase] = useState<Phase>("idle");
  const [status, setStatus] = useState("");
  const [zipBlob, setZipBlob] = useState<Blob | null>(null);
  const [mapping, setMapping] = useState<BlockMapping | null>(null);
  const [showMapping, setShowMapping] = useState(false);
  const [vanillaTerrain, setVanillaTerrain] = useState(false);
  const [paintRgb, setPaintRgb] = useState<[number, number, number][]>([]);
  const [maxExportVoxels, setMaxExportVoxels] = useState(24_000_000);

  const [format, setFormat] = useState<ExportFormat>("mc");
  const [region, setRegion] = useState<RegionBox | null>(null);
  const [mapRgba, setMapRgba] = useState<Uint8Array | null>(null);
  const [orientations, setOrientations] = useState<OrientationEntry[]>([]);
  const [mapIds, setMapIds] = useState<Uint8Array | null>(null);
  const [inspectAt, setInspectAt] = useState<{ x: number; y: number } | null>(null);
  const [inspection, setInspection] = useState<ColumnInspection | null>(null);
  const [inspectError, setInspectError] = useState<string | null>(null);

  // VMF-only tuning.
  const [unitsPerBlock, setUnitsPerBlock] = useState(40);
  const [vmfTextureMode, setVmfTextureMode] = useState<"dev" | "flat">("dev");
  const [vmfMergeAcrossMaterials, setVmfMergeAcrossMaterials] = useState(false);
  const [vmfShell, setVmfShell] = useState(false);

  const scanWorldFn = useCallback((bytes: Uint8Array) => wasmRef.current!.scan_world(bytes), []);
  const { scan, renderMap, renderIds, inspectColumn, mapInfo, report, error: scanError, clear: clearScan } =
    useWorldScan(wasmReady ? scanWorldFn : null);

  useEffect(() => {
    import("./wasm/eden_converter.js").then(async (mod) => {
      await mod.default();
      const jsonStr: string = mod.default_mapping_json();
      setMapping(JSON.parse(jsonStr));
      // Read the exports through a cast: `web/src/wasm/` is a build artefact regenerated
      // by CI on push (and by `wasm-pack build` locally), so the committed typings lag
      // behind `converter/src`. A stale bundle surfaces as a missing function at the call
      // site rather than a silently wrong conversion.
      const api = mod as unknown as WasmModule;
      wasmRef.current = {
        convert: api.convert,
        migrate_mapping_json: api.migrate_mapping_json,
        default_mapping_json: api.default_mapping_json,
        paint_colors_json: api.paint_colors_json,
        max_export_voxels: api.max_export_voxels,
        scan_world: api.scan_world,
        orientation_table_json: api.orientation_table_json,
        export_region: api.export_region,
      };
      try {
        setOrientations(parseOrientationTable(api.orientation_table_json()));
      } catch { /* non-fatal — the map just draws no arrows */ }
      try {
        setPaintRgb(JSON.parse(api.paint_colors_json()));
      } catch { /* non-fatal — mapping editor falls back to grey swatches */ }
      try {
        setMaxExportVoxels(api.max_export_voxels());
      } catch { /* keep the mirrored default */ }
      setWasmReady(true);
    }).catch(e => {
      setStatus("Failed to load converter: " + e);
      setPhase("error");
    });
  }, []);

  // A freshly scanned world resets the region to "whole world" and (re)renders the map at
  // the full Z range.
  useEffect(() => {
    if (!mapInfo) { setRegion(null); setMapRgba(null); setMapIds(null); return; }
    const [cxMin, czMin, cxMax, czMax] = mapInfo.chunk_bbox;
    const whole: RegionBox = { cx_min: cxMin, cx_max: cxMax, cz_min: czMin, cz_max: czMax, z_min: 0, z_max: mapInfo.world_max_z };
    setRegion(whole);
    setMapRgba(renderMap(0, mapInfo.world_max_z));
    setMapIds(mapInfo.step === 1 ? renderIds(0, mapInfo.world_max_z) : null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mapInfo]);

  // Column inspector (O.4): re-read on a new click, and again when the mapping changes so the
  // "→ Minecraft" results track the editor. A new scan clears the inspected spot.
  useEffect(() => {
    if (!inspectAt || !fileBytes) { setInspection(null); setInspectError(null); return; }
    try {
      setInspection(inspectColumn(fileBytes, inspectAt.x, inspectAt.y, mapping ? JSON.stringify(mapping) : null));
      setInspectError(null);
    } catch (e) {
      setInspection(null);
      setInspectError(String(e));
    }
  }, [inspectAt, fileBytes, mapping, inspectColumn]);
  useEffect(() => { setInspectAt(null); }, [mapInfo]);

  const lastZRangeRef = useRef<[number, number] | null>(null);
  const handleRegionChange = useCallback((r: RegionBox) => {
    setRegion(r);
    const key: [number, number] = [r.z_min, r.z_max];
    const prev = lastZRangeRef.current;
    if (!prev || prev[0] !== key[0] || prev[1] !== key[1]) {
      lastZRangeRef.current = key;
      setMapRgba(renderMap(r.z_min, r.z_max));
      setMapIds(mapInfo?.step === 1 ? renderIds(r.z_min, r.z_max) : null);
    }
  }, [renderMap, renderIds, mapInfo]);

  const handleFile = async (f: File) => {
    setFile(f); setFileBytes(null); setZipBlob(null); setPhase("idle"); setStatus("Reading file…");
    clearScan();

    // Raw .eden files larger than ~2 GB cannot fit in a browser ArrayBuffer, and
    // even if they could, WASM would OOM duplicating them in linear memory.
    // ZIP-compressed worlds are fine — their compressed payload is tiny.
    const TWO_GB = 2 * 1024 * 1024 * 1024;
    if (f.size > TWO_GB) {
      try {
        const peek = new Uint8Array(await f.slice(0, 4).arrayBuffer());
        const isZip = peek[0] === 0x50 && peek[1] === 0x4B; // PK magic
        if (!isZip) {
          setPhase("error");
          setStatus(
            `File is ${(f.size / 1e9).toFixed(2)} GB — too large to load uncompressed in-browser. ` +
            `Please use the ZIP-compressed version of this world (the .eden file exported from the Eden app is usually already compressed).`
          );
          return;
        }
      } catch { /* fall through; arrayBuffer() will surface the real error */ }
    }

    try {
      const bytes = new Uint8Array(await f.arrayBuffer());
      setFileBytes(bytes);
      setStatus("Scanning world…");
      await new Promise(r => setTimeout(r, 0));
      scan(bytes);
      setStatus("");
    } catch (e) {
      setPhase("error");
      const msg = String(e);
      setStatus("Error reading file: " + msg +
        (msg.includes("NotReadable") || msg.includes("permission")
          ? " — ensure the file is not being synced by cloud storage or open in another app."
          : ""));
    }
  };

  const capApplies = format !== "mc";
  const voxelEstimate = useMemo(() => {
    if (!region) return 0;
    const w = (region.cx_max - region.cx_min + 1) * 16;
    const h = (region.cz_max - region.cz_min + 1) * 16;
    const d = Math.max(0, region.z_max - region.z_min + 1);
    return w * h * d;
  }, [region]);
  const overCap = capApplies && voxelEstimate > maxExportVoxels;

  const handleRun = async () => {
    if (!fileBytes || !wasmRef.current || !mapping || !region) return;
    if (overCap) {
      setPhase("error");
      setStatus(`Region is too large for ${format.toUpperCase()} export (${voxelEstimate.toLocaleString()} voxels, limit ${maxExportVoxels.toLocaleString()}). Shrink the region on the map first.`);
      return;
    }
    setPhase("working");
    setStatus(format === "mc" ? "Converting — this may take a moment for large worlds…" : "Exporting…");
    try {
      const bytes = fileBytes;
      await new Promise(r => setTimeout(r, 0));
      let result: Uint8Array<ArrayBufferLike>;
      if (format === "mc") {
        const options = { vanilla_terrain: vanillaTerrain, region };
        result = wasmRef.current.convert(bytes, JSON.stringify(mapping), JSON.stringify(options));
      } else if (format === "vmf") {
        const options = {
          region,
          units_per_block: unitsPerBlock,
          texture_mode: vmfTextureMode,
          merge_across_materials: vmfMergeAcrossMaterials,
          include_shell: vmfShell,
        };
        result = wasmRef.current.export_region(bytes, "vmf", JSON.stringify(options));
      } else {
        result = wasmRef.current.export_region(bytes, format, JSON.stringify({ region }));
      }
      const blob = new Blob([new Uint8Array(result)], { type: "application/zip" });
      setZipBlob(blob); setPhase("done");
      setStatus(`Done! ${(blob.size / 1024).toFixed(1)} KB zip ready.`);
    } catch (e) {
      setPhase("error"); setStatus("Error: " + String(e));
    }
  };

  const handleDownload = () => {
    if (!zipBlob || !file) return;
    const suffix = format === "mc" ? "-minecraft" : `-${format}`;
    triggerDownload(zipBlob, file.name.replace(/\.eden$/i, "") + suffix + ".zip");
  };

  const working = phase === "working";
  const actionLabel = format === "mc" ? (working ? "Converting…" : "Convert") : (working ? "Exporting…" : "Export");

  const workspaceActive = !!(mapInfo && region);

  return (
    <div style={{ minHeight: "100vh", padding: "24px 16px 48px" }}>
      <div style={{ maxWidth: workspaceActive ? 1280 : 820, margin: "0 auto" }}>

        {/* Header */}
        <header style={{ marginBottom: workspaceActive ? 16 : 32, textAlign: "center" }}>
          <h1 style={{ fontSize: workspaceActive ? 22 : 32, fontWeight: 800, color: colors.TEXT, letterSpacing: "-0.02em", margin: 0 }}>
            Eden → Minecraft Converter
          </h1>
          {!workspaceActive && (
            <p style={{ color: colors.TEXT_MUTED, marginTop: 8, fontSize: 15 }}>
              Convert <code>.eden</code> worlds to Java Minecraft 1.12 format — or export OBJ, Source VMF, JSON,
              or VOX geometry for a picked region — entirely in your browser.
            </p>
          )}
        </header>

        {!wasmReady && phase !== "error" && (
          <div style={bannerStyle("info")} role="status" aria-live="polite">
            <span style={{ display: "inline-flex", alignItems: "center", gap: 10 }}>
              <span style={spinnerStyle(16)} aria-hidden="true" />
              Loading converter…
            </span>
          </div>
        )}

        {!workspaceActive ? (
          <main>
            <section aria-label="File upload" style={{ marginTop: !wasmReady && phase !== "error" ? 16 : 0 }}>
              <DropZone onFile={handleFile} disabled={!wasmReady || working} />
            </section>
            {status && (
              <div
                style={bannerStyle(phase === "error" ? "error" : "info")}
                role={phase === "error" ? "alert" : "status"}
                aria-live={phase === "error" ? "assertive" : "polite"}
              >
                {status}
              </div>
            )}
            {scanError && <div style={bannerStyle("error")} role="alert">{scanError}</div>}
          </main>
        ) : (
          <main style={{ display: "grid", gridTemplateColumns: "1fr 320px", gap: 16, alignItems: "start" }}>
            {/* Map panel */}
            <div style={{ ...glassPanel({ padding: 12 }), height: "min(70vh, 720px)", display: "flex", flexDirection: "column" }}>
              <WorldMap
                mapInfo={mapInfo!} rgba={mapRgba} ids={mapIds} orientations={orientations}
                region={region!} onRegionChange={handleRegionChange}
                onInspect={(x, y) => setInspectAt({ x, y })} marker={inspectAt}
              />
            </div>

            {/* Right rail */}
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {inspectAt && (
                <ColumnInspector
                  inspection={inspection}
                  error={inspectError}
                  orientations={orientations}
                  paintRgb={paintRgb}
                  onClose={() => setInspectAt(null)}
                />
              )}
              {report && <ReportPanel report={report} />}

              <div style={{ ...glassPanel({ padding: 14 }) }}>
                <RegionControls
                  region={region!}
                  mapInfo={mapInfo!}
                  onRegionChange={handleRegionChange}
                  maxExportVoxels={maxExportVoxels}
                  capApplies={capApplies}
                />
              </div>

              <fieldset style={{ ...glassPanel({ padding: 14 }), border: "none" }}>
                <legend style={legendStyle}>Options</legend>
                <OptionToggle
                  id="opt-vanilla-terrain"
                  checked={vanillaTerrain}
                  onChange={setVanillaTerrain}
                  disabled={working || format !== "mc"}
                  label="Fill empty chunks with vanilla Minecraft terrain"
                  hint="Minecraft ZIP only. Default: void — leaves unconverted chunks empty."
                />
                {format === "vmf" && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 8, marginTop: 8, paddingTop: 8, borderTop: "1px solid rgba(255,255,255,.08)" }}>
                    <label style={{ fontSize: 12, color: colors.TEXT_DIM, display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      Units per block
                      <input
                        type="number"
                        min={1}
                        value={unitsPerBlock}
                        onChange={e => setUnitsPerBlock(Math.max(1, Number(e.target.value) || 1))}
                        style={{ ...recessedWell({ padding: "3px 6px", borderRadius: 4 }), width: 64, fontSize: 12 }}
                      />
                    </label>
                    <label style={{ fontSize: 12, color: colors.TEXT_DIM, display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      Texture mode
                      <select
                        value={vmfTextureMode}
                        onChange={e => setVmfTextureMode(e.target.value as "dev" | "flat")}
                        style={{ ...recessedWell({ padding: "3px 6px", borderRadius: 4 }), fontSize: 12 }}
                      >
                        <option value="dev">Dev texture (no sidecar)</option>
                        <option value="flat">Flat color (writes materials)</option>
                      </select>
                    </label>
                    <OptionToggle
                      id="opt-vmf-merge"
                      checked={vmfMergeAcrossMaterials}
                      onChange={setVmfMergeAcrossMaterials}
                      disabled={working}
                      label="Merge across materials"
                      hint="Fuse adjacent cells into boxes regardless of block type — fewer, bigger brushes."
                    />
                    <OptionToggle
                      id="opt-vmf-shell"
                      checked={vmfShell}
                      onChange={setVmfShell}
                      disabled={working}
                      label="Add skybox shell"
                      hint="Wraps the export in a hollow tools/toolsskybox box + sun + spawn."
                    />
                  </div>
                )}
              </fieldset>

              <div style={{ ...glassPanel({ padding: 14 }) }}>
                <div style={legendStyle}>Output format</div>
                <select
                  value={format}
                  onChange={e => setFormat(e.target.value as ExportFormat)}
                  disabled={working}
                  style={{ ...recessedWell({ padding: "6px 8px", borderRadius: 6 }), width: "100%", fontSize: 13 }}
                >
                  {FORMAT_LABELS.map(f => <option key={f.value} value={f.value}>{f.label}</option>)}
                </select>

                <div style={{ display: "flex", gap: 8, marginTop: 12 }}>
                  <button
                    onClick={handleRun}
                    disabled={!wasmReady || !fileBytes || working || overCap}
                    style={{ ...chromeButtonAccent(!wasmReady || !fileBytes || working || overCap, undefined, undefined, { padding: "10px 18px", fontWeight: 700, fontSize: 13, flex: 1 }) }}
                  >
                    {working && <span style={spinnerStyle(14, { marginRight: 8, verticalAlign: "-2px" })} aria-hidden="true" />}
                    {actionLabel}
                  </button>
                  {phase === "done" && (
                    <button
                      onClick={handleDownload}
                      style={chromeButtonAccent(false, undefined, undefined, { padding: "10px 18px", fontWeight: 700, fontSize: 13 })}
                    >
                      ⬇
                    </button>
                  )}
                </div>

                <button
                  onClick={() => { setFile(null); setFileBytes(null); setZipBlob(null); setPhase("idle"); setStatus(""); clearScan(); }}
                  style={{ ...chromeButton(working, { padding: "6px 12px", fontSize: 12, marginTop: 8, width: "100%" }) }}
                  disabled={working}
                >
                  ← Load a different world
                </button>

                {status && (
                  <div
                    style={{ ...bannerStyle(phase === "error" ? "error" : phase === "done" ? "success" : "info"), marginTop: 12 }}
                    role={phase === "error" ? "alert" : "status"}
                    aria-live={phase === "error" ? "assertive" : "polite"}
                  >
                    {status}
                  </div>
                )}
                {phase === "done" && format === "mc" && <InstallInstructions />}
              </div>

              <div>
                <button
                  onClick={() => setShowMapping(v => !v)}
                  aria-expanded={showMapping}
                  aria-controls="block-mapping-editor"
                  style={chromeButton(false, { padding: "8px 16px", fontSize: 12, width: "100%" })}
                >
                  {showMapping ? "▲ Hide" : "▼ Show"} block mapping editor
                </button>
              </div>
            </div>

            {showMapping && mapping && (
              <div id="block-mapping-editor" style={{ gridColumn: "1 / -1" }}>
                <BlockMappingEditor
                  mapping={mapping}
                  onChange={setMapping}
                  migrate={json => wasmRef.current!.migrate_mapping_json(json)}
                  paintRgb={paintRgb}
                />
              </div>
            )}
          </main>
        )}
      </div>
    </div>
  );
}

const legendStyle: React.CSSProperties = {
  fontSize: 11, fontWeight: 600, color: colors.TEXT_MUTED, textTransform: "uppercase",
  letterSpacing: "0.05em", marginBottom: 8,
};

function OptionToggle({ id, checked, onChange, disabled, label, hint }: {
  id: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  label: string;
  hint?: string;
}) {
  return (
    <label
      htmlFor={id}
      style={{
        display: "flex", alignItems: "flex-start", gap: 10,
        cursor: disabled ? "not-allowed" : "pointer",
        opacity: disabled ? 0.6 : 1,
        marginTop: 6,
      }}
    >
      <input
        id={id}
        type="checkbox"
        checked={checked}
        onChange={e => onChange(e.target.checked)}
        disabled={disabled}
        style={{ marginTop: 3, width: 16, height: 16, accentColor: ACCENT_HEX, flexShrink: 0 }}
      />
      <span style={{ fontSize: 12, color: colors.TEXT_DIM, lineHeight: 1.5 }}>
        {label}
        {hint && <span style={{ display: "block", color: colors.TEXT_MUTED, fontSize: 11, marginTop: 1 }}>{hint}</span>}
      </span>
    </label>
  );
}

function InstallInstructions() {
  return (
    <div style={{ marginTop: 12, fontSize: 12 }}>
      <div style={{ fontWeight: 700, marginBottom: 6, color: colors.TEXT }}>How to install in Minecraft</div>
      <ol style={{ color: colors.TEXT_DIM, fontSize: 12, paddingLeft: 18, lineHeight: 1.8, margin: 0 }}>
        <li>Extract the ZIP — you'll get <code>level.dat</code> and a <code>region/</code> folder.</li>
        <li>Open your Minecraft saves folder: <code>~/.minecraft/saves/</code></li>
        <li>Create a new folder and paste everything inside it.</li>
        <li>Launch Minecraft 1.12.2 → Singleplayer.</li>
      </ol>
    </div>
  );
}

function triggerDownload(blob: Blob, filename: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
}
