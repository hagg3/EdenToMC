import React, { useEffect, useState, useRef, useCallback, useMemo } from "react";
import { DropZone } from "./components/DropZone";
import { BlockMappingEditor } from "./components/BlockMappingEditor";
import { WorldMap, RegionBox } from "./components/WorldMap";
import { parseOrientationTable, type OrientationEntry } from "./lib/orientationGlyphs";
import { ReportPanel } from "./components/ReportPanel";
import { ColumnInspector } from "./components/ColumnInspector";
import { RegionControls } from "./components/RegionControls";
import { BlockMapping, MappingCheck } from "./types";
import { WorldScanHandle, useWorldScan, type ColumnInspection } from "./hooks/useWorldScan";
import { Banner, Box, Button, Checkbox, NumberField, Progress, Select, Well, type TabItem } from "./ui";
import { Footer, HelpMain, LandingMain, MainSide, Masthead, Tabs } from "./shell/Shell";
import { useHashTab, type TabId } from "./shell/useHashTab";

type Phase = "idle" | "working" | "done" | "error";
type ExportFormat = "mc" | "obj" | "vmf" | "json" | "vox";

type WasmModule = {
  convert: (bytes: Uint8Array, mappingJson?: string | null, optionsJson?: string | null) => Uint8Array<ArrayBufferLike>;
  migrate_mapping_json: (json: string) => string;
  check_mapping_json: (json: string) => string;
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
        check_mapping_json: api.check_mapping_json,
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
  // "to Minecraft" results track the editor. A new scan clears the inspected spot.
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
  const [hashTab, goTab] = useHashTab();
  const tab: TabId = !workspaceActive && (hashTab === "blocks" || hashTab === "report") ? "world" : hashTab;
  const loading = !wasmReady && phase !== "error";
  const unknownCount = report?.unknown_block_types.length ?? 0;
  const closeWorld = () => { setFile(null); setFileBytes(null); setZipBlob(null); setPhase("idle"); setStatus(""); clearScan(); };

  const tabItems: TabItem[] = [
    { id: "world", label: "World", icon: "map" },
    { id: "blocks", label: "Blocks", icon: "layers", disabled: !workspaceActive },
    { id: "report", label: "Report", icon: "file-text", disabled: !workspaceActive, badge: unknownCount ? `⚠ ${unknownCount}` : undefined },
    { id: "help", label: "Help", icon: "help-circle" },
  ];
  const facts = workspaceActive
    ? [file?.name, report && `${report.columns_converted.toLocaleString()} columns`, report && `${report.digest_bands * 16}z`].filter(Boolean).join(" · ")
    : undefined;

  const banner = status && (
    <Banner tone={phase === "error" ? "error" : phase === "done" ? "ok" : "info"}>
      {status}
      {phase === "done" && format === "mc" && <> <a href="#help">How to install it</a></>}
    </Banner>
  );

  const convertBox = (
    <Box title="Convert">
      <div className="stack">
        <Select label="Output" value={format} onChange={e => setFormat(e.target.value as ExportFormat)} disabled={working}>
          {FORMAT_LABELS.map(f => <option key={f.value} value={f.value}>{f.label}</option>)}
        </Select>
        <div className="row">
          <div className="grow">
            <Button tone="go" size="big" onClick={handleRun} disabled={!wasmReady || !fileBytes || working || overCap}>{actionLabel}</Button>
          </div>
          {phase === "done" && <Button tone="go" size="big" icon="download" aria-label="Download" onClick={handleDownload} />}
        </div>
        {working && <Progress label={format === "mc" ? "Converting" : "Exporting"} />}
        {banner}
      </div>
    </Box>
  );

  const optionsBox = (
    <Box title="Options">
      <div className="stack">
        <Checkbox checked={vanillaTerrain} onChange={e => setVanillaTerrain(e.target.checked)}
          disabled={working || format !== "mc"} label="Fill empty chunks with vanilla terrain (Minecraft ZIP only)" />
        {format === "vmf" && (
          <>
            <NumberField label="Units per block" min={1} value={unitsPerBlock}
              onChange={e => setUnitsPerBlock(Math.max(1, Number(e.target.value) || 1))} />
            <Select label="Texture mode" value={vmfTextureMode} onChange={e => setVmfTextureMode(e.target.value as "dev" | "flat")}>
              <option value="dev">Dev texture (no sidecar)</option>
              <option value="flat">Flat color (writes materials)</option>
            </Select>
            <Checkbox checked={vmfMergeAcrossMaterials} onChange={e => setVmfMergeAcrossMaterials(e.target.checked)}
              disabled={working} label="Merge across materials" />
            <Checkbox checked={vmfShell} onChange={e => setVmfShell(e.target.checked)} disabled={working} label="Add skybox shell" />
          </>
        )}
      </div>
    </Box>
  );

  const panelBody = () => {
    if (tab === "blocks") {
      return mapping && (
        <BlockMappingEditor
          mapping={mapping}
          onChange={setMapping}
          migrate={json => wasmRef.current!.migrate_mapping_json(json)}
          check={json => JSON.parse(wasmRef.current!.check_mapping_json(json)) as MappingCheck}
          paintRgb={paintRgb}
        />
      );
    }
    if (tab === "report") return report && <ReportPanel report={report} />;
    return (
      <>
        {report && (
          <Box title="World">
            <dl className="facts">
              <dt>Name</dt><dd>{report.world_name || "(unnamed)"}</dd>
              <dt>Format</dt><dd>v{report.version}, {report.digest_bands * 16}z</dd>
              <dt>Columns</dt><dd>{report.columns_converted.toLocaleString()}</dd>
            </dl>
          </Box>
        )}
        <RegionControls region={region!} mapInfo={mapInfo!}
          maxExportVoxels={maxExportVoxels} capApplies={capApplies} />
        {optionsBox}
      </>
    );
  };

  let content: React.ReactNode;
  if (tab === "help") {
    content = <MainSide><HelpMain /></MainSide>;
  } else if (!workspaceActive) {
    content = (
      <MainSide>
        <LandingMain drop={
          <DropZone onFile={handleFile} disabled={!wasmReady || working}>
            {loading && <Banner>Loading converter…</Banner>}
            {!loading && banner}
            {scanError && <Banner tone="error">{scanError}</Banner>}
          </DropZone>
        } />
      </MainSide>
    );
  } else {
    content = (
      <div className="ws">
        <div className="ws__map">
          <Well dark>
            <WorldMap
              mapInfo={mapInfo!} rgba={mapRgba} ids={mapIds} orientations={orientations}
              region={region!} onRegionChange={handleRegionChange}
              onInspect={(x, y) => setInspectAt({ x, y })} marker={inspectAt}
            />
            {inspectAt && (
              <ColumnInspector inspection={inspection} error={inspectError} orientations={orientations}
                paintRgb={paintRgb} onClose={() => setInspectAt(null)} />
            )}
          </Well>
        </div>
        <div className="ws__side">
          <div className="ws__scroll">
            {panelBody()}
          </div>
          <div className="ws__pin">{convertBox}</div>
        </div>
      </div>
    );
  }

  return (
    <div className="page">
      <Masthead facts={facts} onClose={closeWorld} closeDisabled={working} />
      <Tabs items={tabItems} value={tab} onChange={id => goTab(id as TabId)} />
      {content}
      <Footer />
    </div>
  );
}

function triggerDownload(blob: Blob, filename: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
}
