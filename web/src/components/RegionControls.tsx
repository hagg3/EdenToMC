import React from "react";
import type { RegionBox } from "./WorldMap";
import type { MapInfo } from "../hooks/useWorldScan";
import { Banner, Box } from "../ui";

interface Props {
  region: RegionBox;
  mapInfo: MapInfo;
  /** From `max_export_voxels()`, so the live cap check can't drift from what Rust enforces. */
  maxExportVoxels: number;
  /** Only OBJ/VMF/JSON/VOX enforce the voxel cap; a Minecraft-ZIP conversion has no such
   * limit, so the estimate reads informational there, not blocking. */
  capApplies: boolean;
}

/**
 * The World tab's Region section: a read-only mirror of the map's region box and Z range
 * (both are edited on the map; the Z slider lives in the map toolbar) plus a live voxel
 * estimate.
 */
export function RegionControls({ region, mapInfo, maxExportVoxels, capApplies }: Props) {
  const widthBlocks = (region.cx_max - region.cx_min + 1) * 16;
  const depthBlocks = (region.cz_max - region.cz_min + 1) * 16;
  const heightBlocks = Math.max(0, region.z_max - region.z_min + 1);
  const voxelCount = widthBlocks * depthBlocks * heightBlocks;
  const overCap = capApplies && voxelCount > maxExportVoxels;

  return (
    <Box title="Region">
      <div className="stack">
        <dl className="facts">
          <dt>X (chunks)</dt><dd>{region.cx_min} {"…"} {region.cx_max}</dd>
          <dt>Y (chunks)</dt><dd>{region.cz_min} {"…"} {region.cz_max}</dd>
          <dt>Blocks (X {"×"} Y)</dt><dd>{widthBlocks} {"×"} {depthBlocks}</dd>
          <dt>Height (Z)</dt><dd>{region.z_min} {"–"} {region.z_max} of 0{"–"}{mapInfo.world_max_z}</dd>
          <dt>Estimate</dt>
          <dd>
            {voxelCount.toLocaleString()} voxels
            {capApplies && !overCap && ` (limit ${maxExportVoxels.toLocaleString()})`}
          </dd>
        </dl>
        {overCap && (
          <Banner tone="error">
            Over the {maxExportVoxels.toLocaleString()} voxel limit for this format. Shrink the region on the map.
          </Banner>
        )}
      </div>
    </Box>
  );
}
