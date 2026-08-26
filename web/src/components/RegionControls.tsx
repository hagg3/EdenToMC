import React, { useState, useEffect } from "react";
import type { RegionBox } from "./WorldMap";
import type { MapInfo } from "../hooks/useWorldScan";
import { colors, recessedWell, ACCENT_HEX, DANGER_HEX } from "../styles/designSystem";

interface Props {
  region: RegionBox;
  mapInfo: MapInfo;
  onRegionChange: (r: RegionBox) => void;
  /** From `max_export_voxels()` — the live cap check can't drift from what Rust enforces. */
  maxExportVoxels: number;
  /** Only OBJ/VMF/JSON/VOX enforce the voxel cap — a Minecraft-ZIP conversion has no such
   * limit (region is optional there), so the estimate reads informational, not blocking. */
  capApplies: boolean;
}

/**
 * Numeric mirror of the map's region box, plus the Z-range sliders (block-granular — see
 * `region.rs`'s asymmetry note) and a live voxel-count estimate. Sliders use a display/commit
 * split: dragging updates the visible number immediately, but `onRegionChange` (which drives
 * a `render_map` WASM call) only fires on release — the same "sliders driving a
 * render/IPC call commit on pointer-up" convention VuencEdit documents for exactly this
 * reason (cheap-but-not-free per tick).
 */
export function RegionControls({ region, mapInfo, onRegionChange, maxExportVoxels, capApplies }: Props) {
  const [zMinDisplay, setZMinDisplay] = useState(region.z_min);
  const [zMaxDisplay, setZMaxDisplay] = useState(region.z_max);

  useEffect(() => { setZMinDisplay(region.z_min); setZMaxDisplay(region.z_max); }, [region.z_min, region.z_max]);

  const widthBlocks = (region.cx_max - region.cx_min + 1) * 16;
  const depthBlocks = (region.cz_max - region.cz_min + 1) * 16;
  const heightBlocks = Math.max(0, region.z_max - region.z_min + 1);
  const voxelCount = widthBlocks * depthBlocks * heightBlocks;
  const overCap = capApplies && voxelCount > maxExportVoxels;

  const commitZ = (zMin: number, zMax: number) => {
    const lo = Math.min(zMin, zMax);
    const hi = Math.max(zMin, zMax);
    onRegionChange({ ...region, z_min: lo, z_max: hi });
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div style={{ ...recessedWell({ padding: 12, borderRadius: 8 }), fontSize: 12 }}>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "2px 12px", color: colors.TEXT_DIM }}>
          <span>X (chunks)</span><span>{region.cx_min} … {region.cx_max}</span>
          <span>Z (chunks)</span><span>{region.cz_min} … {region.cz_max}</span>
          <span>Blocks (X × Y)</span><span>{widthBlocks} × {depthBlocks}</span>
        </div>
        <div
          style={{
            marginTop: 8, paddingTop: 8, borderTop: "1px solid rgba(255,255,255,.08)",
            color: overCap ? DANGER_HEX : colors.TEXT_MUTED, fontSize: 11,
          }}
        >
          ≈ {voxelCount.toLocaleString()} voxels
          {capApplies && (overCap
            ? ` — over the ${maxExportVoxels.toLocaleString()} limit for this format. Shrink the region.`
            : ` (limit ${maxExportVoxels.toLocaleString()})`)}
        </div>
      </div>

      <div style={{ fontSize: 11, color: colors.TEXT_MUTED, textTransform: "uppercase", letterSpacing: "0.04em" }}>
        Z range (block-exact, 0–{mapInfo.world_max_z})
      </div>
      <label style={{ fontSize: 11, color: colors.TEXT_DIM, display: "flex", justifyContent: "space-between" }}>
        <span>Min</span><span>{zMinDisplay}</span>
      </label>
      <input
        type="range"
        min={0}
        max={mapInfo.world_max_z}
        value={zMinDisplay}
        onChange={e => setZMinDisplay(Number(e.target.value))}
        onPointerUp={() => commitZ(zMinDisplay, zMaxDisplay)}
        style={{ accentColor: ACCENT_HEX, width: "100%" }}
        aria-label="Region minimum Z"
      />
      <label style={{ fontSize: 11, color: colors.TEXT_DIM, display: "flex", justifyContent: "space-between" }}>
        <span>Max</span><span>{zMaxDisplay}</span>
      </label>
      <input
        type="range"
        min={0}
        max={mapInfo.world_max_z}
        value={zMaxDisplay}
        onChange={e => setZMaxDisplay(Number(e.target.value))}
        onPointerUp={() => commitZ(zMinDisplay, zMaxDisplay)}
        style={{ accentColor: ACCENT_HEX, width: "100%" }}
        aria-label="Region maximum Z"
      />
    </div>
  );
}
