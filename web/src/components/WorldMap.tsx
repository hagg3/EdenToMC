import React, { useEffect, useRef, useState, useCallback, useMemo } from "react";
import type { MapInfo } from "../hooks/useWorldScan";
import type { OrientationEntry } from "../lib/orientationGlyphs";
import { Button, RangeSlider } from "../ui";

/** The game's lime (--green-100) and map ground (--gray-900), as canvas needs literal colours. */
const LIME = "#c6f175";
const MAP_GROUND = "#1c1c1c";

/** Mirrors the converter's `Region` (snake_case — matches the WASM JSON boundary directly,
 * see `converter/src/region.rs`'s doc comment on why this crate's JSON stays snake_case). */
export interface RegionBox {
  cx_min: number;
  cx_max: number;
  cz_min: number;
  cz_max: number;
  z_min: number;
  z_max: number;
}

interface Props {
  mapInfo: MapInfo;
  /** Raw RGBA bytes, `mapInfo.width * mapInfo.height * 4` long, or null while (re)rendering. */
  rgba: Uint8Array | null;
  /** Eden block type per pixel (same raster as `rgba`), only supplied at step 1; drives arrows. */
  ids?: Uint8Array | null;
  orientations?: OrientationEntry[];
  region: RegionBox;
  onRegionChange: (r: RegionBox) => void;
  /** A click (no drag) outside select mode inspects that block column (Stage O.4). Absolute
   * Eden block coordinates; `y` is the second horizontal axis (map-down = south). */
  onInspect?: (x: number, y: number) => void;
  /** The inspected column, outlined on the map. */
  marker?: { x: number; y: number } | null;
}

const EDGE_HIT_PX = 8; // screen pixels
/** A press that moves less than this (screen px) before release is a click, not a drag. */
const CLICK_SLOP_PX = 4;
/** Arrows appear once one map pixel (one block at step 1) is at least this many screen pixels. */
const ARROW_MIN_PX = 10;

/** Unit vectors in map space (x east, y south = map-down); north is map-up. */
const DIR_VEC: Record<string, [number, number]> = {
  N: [0, -1], NE: [1, -1], E: [1, 0], SE: [1, 1], S: [0, 1], SW: [-1, 1], W: [-1, 0], NW: [-1, -1],
};

type DragMode =
  | { kind: "pan"; startX: number; startY: number; startTx: number; startTy: number }
  | { kind: "draw"; anchorCx: number; anchorCz: number }
  | { kind: "move"; grabDx: number; grabDz: number; base: RegionBox }
  | { kind: "resize"; edge: "n" | "s" | "e" | "w"; base: RegionBox }
  | null;

/**
 * 2D region-picker map: pans/zooms a cached RGBA bitmap (no re-render of the underlying image
 * on pan/zoom, only a canvas transform — see the module doc below for why that matters), and
 * lets the user drag out or adjust a chunk-grid-snapped region box.
 *
 * XZ selection is deliberately chunk-granular (`Region`'s own asymmetry, `region.rs`) — the
 * box always snaps to 16-block cell boundaries, which is why it's drawn as a grid-aligned
 * rectangle rather than a freeform one; that's meant to make the coarseness visible rather
 * than a surprise once a conversion runs.
 */
export function WorldMap({ mapInfo, rgba, ids, orientations, region, onRegionChange, onInspect, marker }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const bitmapRef = useRef<ImageBitmap | null>(null);
  const [bitmapReady, setBitmapReady] = useState(0); // bump to force redraw once bitmap decodes

  const [selectMode, setSelectMode] = useState(false);
  const [transform, setTransform] = useState({ scale: 1, tx: 0, ty: 0 });
  const dragRef = useRef<DragMode>(null);
  /** Where the current press started, to tell a click from a drag on release. */
  const pressRef = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const regionRef = useRef(region);
  regionRef.current = region;

  const dirById = useMemo(() => {
    const m = new Map<number, string>();
    for (const o of orientations ?? []) if (o.direction) m.set(o.id, o.direction);
    return m;
  }, [orientations]);

  const grid = mapInfo.step > 0 ? 16 / mapInfo.step : 16;
  const [bxMin, bzMin] = [mapInfo.chunk_bbox[0], mapInfo.chunk_bbox[1]];

  // Build (or rebuild) the cached bitmap whenever new RGBA bytes arrive. This is the only
  // place the underlying image is re-decoded — pan/zoom below never touches it again.
  useEffect(() => {
    let cancelled = false;
    if (!rgba || mapInfo.width === 0 || mapInfo.height === 0) {
      bitmapRef.current = null;
      setBitmapReady(v => v + 1);
      return;
    }
    // Copy (not a view) — sidesteps a TS/lib.dom mismatch between `Uint8Array`'s
    // `ArrayBufferLike` and `ImageData`'s `ArrayBuffer`-only requirement, and is also just
    // safer if the WASM-returned buffer is ever backed by something growable.
    const clamped = new Uint8ClampedArray(rgba);
    const imgData = new ImageData(clamped, mapInfo.width, mapInfo.height);
    createImageBitmap(imgData).then(bmp => {
      if (cancelled) { bmp.close(); return; }
      bitmapRef.current?.close();
      bitmapRef.current = bmp;
      setBitmapReady(v => v + 1);
    }).catch(() => { /* transient — next render_map call will retry */ });
    return () => { cancelled = true; };
  }, [rgba, mapInfo.width, mapInfo.height]);

  const fit = useCallback(() => {
    const el = containerRef.current;
    if (!el || mapInfo.width === 0 || mapInfo.height === 0) return;
    const pad = 24;
    const scale = Math.min(
      (el.clientWidth - pad) / mapInfo.width,
      (el.clientHeight - pad) / mapInfo.height,
      4,
    );
    const s = Math.max(scale, 0.001);
    setTransform({
      scale: s,
      tx: (el.clientWidth - mapInfo.width * s) / 2,
      ty: (el.clientHeight - mapInfo.height * s) / 2,
    });
  }, [mapInfo.width, mapInfo.height]);

  // Fit-to-view once per new map (dimension change), so a freshly scanned world starts
  // fully visible instead of at 1:1 in the corner.
  useEffect(() => { fit(); }, [fit]);

  const zoomBy = (factor: number) => {
    const el = containerRef.current;
    if (!el) return;
    const mx = el.clientWidth / 2, my = el.clientHeight / 2;
    setTransform(t => {
      const newScale = Math.min(Math.max(t.scale * factor, 0.02), 64);
      const wx = (mx - t.tx) / t.scale, wy = (my - t.ty) / t.scale;
      return { scale: newScale, tx: mx - wx * newScale, ty: my - wy * newScale };
    });
  };

  // Z range: the slider shows the dragged value at once, but a render_map call (via
  // onRegionChange) only fires on release.
  const [zLo, setZLo] = useState(region.z_min);
  const [zHi, setZHi] = useState(region.z_max);
  useEffect(() => { setZLo(region.z_min); setZHi(region.z_max); }, [region.z_min, region.z_max]);

  const draw = useCallback(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container) return;
    const dpr = window.devicePixelRatio || 1;
    const cw = container.clientWidth;
    const ch = container.clientHeight;
    if (canvas.width !== cw * dpr || canvas.height !== ch * dpr) {
      canvas.width = cw * dpr;
      canvas.height = ch * dpr;
      canvas.style.width = `${cw}px`;
      canvas.style.height = `${ch}px`;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = MAP_GROUND;
    ctx.fillRect(0, 0, cw, ch);
    ctx.imageSmoothingEnabled = false;

    const { scale, tx, ty } = transform;
    ctx.setTransform(scale * dpr, 0, 0, scale * dpr, tx * dpr, ty * dpr);
    if (bitmapRef.current) {
      ctx.drawImage(bitmapRef.current, 0, 0);
    }

    // Orientation arrows (O.3): step-1 maps only, and only when zoomed in far enough to read,
    // drawn for the visible viewport's pixels. Arrow points the way the block's Eden direction
    // points (ramp: toward its high edge; north = map-up).
    if (ids && mapInfo.step === 1 && scale >= ARROW_MIN_PX && dirById.size > 0) {
      const x0 = Math.max(0, Math.floor(-tx / scale));
      const y0 = Math.max(0, Math.floor(-ty / scale));
      const x1 = Math.min(mapInfo.width, Math.ceil((cw - tx) / scale));
      const y1 = Math.min(mapInfo.height, Math.ceil((ch - ty) / scale));
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      for (let y = y0; y < y1; y++) {
        for (let x = x0; x < x1; x++) {
          const dir = dirById.get(ids[y * mapInfo.width + x]);
          if (!dir) continue;
          const [dx, dy] = DIR_VEC[dir];
          const len = Math.hypot(dx, dy);
          const ux = dx / len, uy = dy / len;
          const cx = x + 0.5, cy = y + 0.5, r = 0.36, h = 0.2;
          const tipX = cx + ux * r, tipY = cy + uy * r;
          const tailX = cx - ux * r, tailY = cy - uy * r;
          const arrow = () => {
            ctx.beginPath();
            ctx.moveTo(tailX, tailY);
            ctx.lineTo(tipX, tipY);
            ctx.moveTo(tipX - ux * h - uy * h, tipY - uy * h + ux * h);
            ctx.lineTo(tipX, tipY);
            ctx.lineTo(tipX - ux * h + uy * h, tipY - uy * h - ux * h);
            ctx.stroke();
          };
          ctx.strokeStyle = "rgba(0,0,0,0.75)";
          ctx.lineWidth = 3 / scale;
          arrow();
          ctx.strokeStyle = "#fff";
          ctx.lineWidth = 1.5 / scale;
          arrow();
        }
      }
    }

    // Region box overlay, in raster-pixel space (chunk coords * grid).
    const r = regionRef.current;
    const rx0 = (r.cx_min - bxMin) * grid;
    const rz0 = (r.cz_min - bzMin) * grid;
    const rx1 = (r.cx_max - bxMin + 1) * grid;
    const rz1 = (r.cz_max - bzMin + 1) * grid;
    ctx.lineWidth = Math.max(1 / scale, 0.5);
    ctx.strokeStyle = LIME;
    ctx.fillStyle = "rgba(198,241,117,0.14)";
    ctx.fillRect(rx0, rz0, rx1 - rx0, rz1 - rz0);
    ctx.strokeRect(rx0, rz0, rx1 - rx0, rz1 - rz0);

    // Inspected column (O.4): one block is 1/step raster pixels; keep the outline at least
    // ~10 screen px so it stays findable when zoomed out.
    if (marker) {
      const step = mapInfo.step || 1;
      const cx = (marker.x - bxMin * 16 + 0.5) / step;
      const cy = (marker.y - bzMin * 16 + 0.5) / step;
      const half = Math.max(0.5 / step, 5 / scale);
      ctx.lineWidth = 3 / scale;
      ctx.strokeStyle = "rgba(0,0,0,0.8)";
      ctx.strokeRect(cx - half, cy - half, half * 2, half * 2);
      ctx.lineWidth = 1.5 / scale;
      ctx.strokeStyle = "#fff";
      ctx.strokeRect(cx - half, cy - half, half * 2, half * 2);
    }
  }, [transform, grid, bxMin, bzMin, bitmapReady, ids, dirById, mapInfo.step, mapInfo.width, mapInfo.height, marker]);

  useEffect(() => { draw(); }, [draw]);
  useEffect(() => {
    const onResize = () => draw();
    window.addEventListener("resize", onResize);
    // The inspector strip opening or closing resizes the map without a window resize.
    const ro = containerRef.current ? new ResizeObserver(onResize) : null;
    if (ro && containerRef.current) ro.observe(containerRef.current);
    return () => { window.removeEventListener("resize", onResize); ro?.disconnect(); };
  }, [draw]);

  const screenToWorld = (clientX: number, clientY: number) => {
    const canvas = canvasRef.current!;
    const rect = canvas.getBoundingClientRect();
    const { scale, tx, ty } = transform;
    return {
      x: (clientX - rect.left - tx) / scale,
      y: (clientY - rect.top - ty) / scale,
    };
  };

  const worldToChunk = (x: number, y: number) => ({
    cx: bxMin + Math.floor(x / grid),
    cz: bzMin + Math.floor(y / grid),
  });

  const edgeHitTest = (x: number, y: number): "n" | "s" | "e" | "w" | null => {
    const r = regionRef.current;
    const rx0 = (r.cx_min - bxMin) * grid;
    const rz0 = (r.cz_min - bzMin) * grid;
    const rx1 = (r.cx_max - bxMin + 1) * grid;
    const rz1 = (r.cz_max - bzMin + 1) * grid;
    const tol = EDGE_HIT_PX / transform.scale;
    const withinX = x >= rx0 - tol && x <= rx1 + tol;
    const withinZ = y >= rz0 - tol && y <= rz1 + tol;
    if (withinZ && Math.abs(x - rx0) <= tol) return "w";
    if (withinZ && Math.abs(x - rx1) <= tol) return "e";
    if (withinX && Math.abs(y - rz0) <= tol) return "n";
    if (withinX && Math.abs(y - rz1) <= tol) return "s";
    return null;
  };

  const insideRegion = (x: number, y: number): boolean => {
    const r = regionRef.current;
    const rx0 = (r.cx_min - bxMin) * grid;
    const rz0 = (r.cz_min - bzMin) * grid;
    const rx1 = (r.cx_max - bxMin + 1) * grid;
    const rz1 = (r.cz_max - bzMin + 1) * grid;
    return x >= rx0 && x <= rx1 && y >= rz0 && y <= rz1;
  };

  const onWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    const canvas = canvasRef.current!;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    setTransform(t => {
      const factor = Math.exp(-e.deltaY * 0.0015);
      const newScale = Math.min(Math.max(t.scale * factor, 0.02), 64);
      const wx = (mx - t.tx) / t.scale;
      const wy = (my - t.ty) / t.scale;
      return { scale: newScale, tx: mx - wx * newScale, ty: my - wy * newScale };
    });
  };

  const onPointerDown = (e: React.PointerEvent) => {
    (e.target as Element).setPointerCapture(e.pointerId);
    pressRef.current = { x: e.clientX, y: e.clientY, moved: false };
    const { x, y } = screenToWorld(e.clientX, e.clientY);

    if (selectMode) {
      const { cx, cz } = worldToChunk(x, y);
      dragRef.current = { kind: "draw", anchorCx: cx, anchorCz: cz };
      onRegionChange({ cx_min: cx, cx_max: cx, cz_min: cz, cz_max: cz, z_min: region.z_min, z_max: region.z_max });
      return;
    }

    const edge = edgeHitTest(x, y);
    if (edge) {
      dragRef.current = { kind: "resize", edge, base: regionRef.current };
      return;
    }
    if (insideRegion(x, y)) {
      const { cx, cz } = worldToChunk(x, y);
      dragRef.current = { kind: "move", grabDx: cx - region.cx_min, grabDz: cz - region.cz_min, base: regionRef.current };
      return;
    }
    dragRef.current = { kind: "pan", startX: e.clientX, startY: e.clientY, startTx: transform.tx, startTy: transform.ty };
  };

  const onPointerMove = (e: React.PointerEvent) => {
    const press = pressRef.current;
    if (press && Math.hypot(e.clientX - press.x, e.clientY - press.y) >= CLICK_SLOP_PX) press.moved = true;
    const drag = dragRef.current;
    if (!drag) {
      // Hover cursor feedback only.
      const { x, y } = screenToWorld(e.clientX, e.clientY);
      const canvas = canvasRef.current;
      if (canvas) {
        const edge = !selectMode ? edgeHitTest(x, y) : null;
        canvas.style.cursor = selectMode
          ? "crosshair"
          : edge === "e" || edge === "w" ? "ew-resize"
          : edge === "n" || edge === "s" ? "ns-resize"
          : insideRegion(x, y) ? "move"
          : "grab";
      }
      return;
    }

    if (drag.kind === "pan") {
      setTransform(t => ({ ...t, tx: drag.startTx + (e.clientX - drag.startX), ty: drag.startTy + (e.clientY - drag.startY) }));
      return;
    }

    const { x, y } = screenToWorld(e.clientX, e.clientY);
    const { cx, cz } = worldToChunk(x, y);

    if (drag.kind === "draw") {
      onRegionChange({
        cx_min: Math.min(drag.anchorCx, cx), cx_max: Math.max(drag.anchorCx, cx),
        cz_min: Math.min(drag.anchorCz, cz), cz_max: Math.max(drag.anchorCz, cz),
        z_min: region.z_min, z_max: region.z_max,
      });
    } else if (drag.kind === "move") {
      const w = drag.base.cx_max - drag.base.cx_min;
      const h = drag.base.cz_max - drag.base.cz_min;
      const newMinX = cx - drag.grabDx;
      const newMinZ = cz - drag.grabDz;
      onRegionChange({ cx_min: newMinX, cx_max: newMinX + w, cz_min: newMinZ, cz_max: newMinZ + h, z_min: region.z_min, z_max: region.z_max });
    } else if (drag.kind === "resize") {
      const base = drag.base;
      let next = { ...base };
      if (drag.edge === "w") next.cx_min = Math.min(cx, base.cx_max);
      if (drag.edge === "e") next.cx_max = Math.max(cx, base.cx_min);
      if (drag.edge === "n") next.cz_min = Math.min(cz, base.cz_max);
      if (drag.edge === "s") next.cz_max = Math.max(cz, base.cz_min);
      onRegionChange(next);
    }
  };

  const onPointerUp = (e: React.PointerEvent) => {
    (e.target as Element).releasePointerCapture(e.pointerId);
    const drag = dragRef.current;
    const press = pressRef.current;
    dragRef.current = null;
    pressRef.current = null;
    // A click that would have panned or moved the box inspects instead. Drawing and edge
    // resizing keep their meaning even without movement.
    if (onInspect && press && !press.moved && (drag?.kind === "pan" || drag?.kind === "move")) {
      const { x, y } = screenToWorld(e.clientX, e.clientY);
      if (x >= 0 && y >= 0 && x < mapInfo.width && y < mapInfo.height) {
        const step = mapInfo.step || 1;
        onInspect(bxMin * 16 + Math.floor(x * step), bzMin * 16 + Math.floor(y * step));
      }
    }
  };

  const resetWholeWorld = () => {
    const [cxMin, czMin, cxMax, czMax] = mapInfo.chunk_bbox;
    onRegionChange({ cx_min: cxMin, cx_max: cxMax, cz_min: czMin, cz_max: czMax, z_min: 0, z_max: mapInfo.world_max_z });
  };

  return (
    <div className="map">
      <div className="maptool" role="toolbar" aria-label="Map tools">
        <Button icon="plus" aria-label="Zoom in" onClick={() => zoomBy(1.5)} />
        <Button aria-label="Zoom out" onClick={() => zoomBy(1 / 1.5)}>{"\u2212"}</Button>
        <Button onClick={fit}>Fit</Button>
        <Button pressed={selectMode} onClick={() => setSelectMode(v => !v)}>Select region</Button>
        <Button onClick={resetWholeWorld}>Whole world</Button>
        <div className="maptool__z">
          <span aria-hidden="true">Z</span>
          <RangeSlider min={0} max={mapInfo.world_max_z} lo={zLo} hi={zHi} label="Height range"
            onChange={(lo, hi) => { setZLo(lo); setZHi(hi); }}
            onCommit={(lo, hi) => onRegionChange({ ...regionRef.current, z_min: Math.min(lo, hi), z_max: Math.max(lo, hi) })} />
          <span className="value">{zLo}{"\u2013"}{zHi}</span>
        </div>
      </div>
      <p className="maphint">
        Scroll to zoom, drag to pan. {selectMode ? "Drag to draw a region." : "Drag the box or its edges to adjust it. Click to inspect a column."}
      </p>
      <div ref={containerRef} className="mapview">
        <canvas
          ref={canvasRef}
          onWheel={onWheel}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
        />
      </div>
    </div>
  );
}
