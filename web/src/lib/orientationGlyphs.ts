// Stage O.2 — glyph generator. Isometric SVGs for the directional Eden blocks (ramp, wedge,
// door, portal) and their Minecraft 1.12 counterparts, generated from the O.1 orientation
// table (`orientation_table_json()`), never from textures.
//
// Frame: north = map-up = MC −Z, east = +X. Coordinates below are (x, y, z) with y up, z
// pointing south. The camera sits at the south-east, so the visible faces are top, south, east;
// solid faces that land on the hidden north/west side are drawn as dashed outlines instead.

export type Dir = "N" | "NE" | "E" | "SE" | "S" | "SW" | "W" | "NW";
export type Side = "N" | "E" | "S" | "W";
export type Shape = "ramp" | "wedge" | "door" | "door_top" | "portal" | "portal_top";

/** One row of `orientation_table_json()`. */
export interface OrientationEntry {
  id: number;
  shape: Shape;
  family: string;
  offset: number | null;
  direction: Dir | null;
  solid_sides: Side[];
}

type V3 = [number, number, number];
interface Face {
  pts: V3[];
  normal: V3;
  /** The face the glyph is calling out (ramp's high edge, wedge's solid sides, …). */
  hot: boolean;
}
interface Piece {
  faces: Face[];
  center: V3;
}

const S = 40; // px per block edge
const OX = 45;
const OY = 52;

function proj([x, y, z]: V3): [number, number] {
  return [OX + (x - z) * 0.866 * S, OY + ((x + z) * 0.5 - y) * S];
}

const DIR_VEC: Record<Dir, [number, number]> = {
  N: [0, -1], NE: [1, -1], E: [1, 0], SE: [1, 1], S: [0, 1], SW: [-1, 1], W: [-1, 0], NW: [-1, -1],
};
const CARDINALS: Dir[] = ["N", "E", "S", "W"];
const DIAGONALS: Dir[] = ["NE", "SE", "SW", "NW"];

/** One clockwise (seen from above) quarter turn about the cell's vertical axis. */
function turn(p: V3, centered: boolean): V3 {
  const c = centered ? 0.5 : 0;
  const u = p[0] - c;
  const w = p[2] - c;
  return [-w + c, p[1], u + c];
}
function turnN(p: V3, k: number, centered: boolean): V3 {
  let r = p;
  for (let i = 0; i < ((k % 4) + 4) % 4; i++) r = turn(r, centered);
  return r;
}
function rotFace(f: Face, k: number): Face {
  return { pts: f.pts.map((p) => turnN(p, k, true)), normal: turnN(f.normal, k, false), hot: f.hot };
}

function box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number, hot: (n: V3) => boolean = () => false): Face[] {
  const f = (pts: V3[], normal: V3): Face => ({ pts, normal, hot: hot(normal) });
  return [
    f([[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], [0, 1, 0]),
    f([[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]], [0, -1, 0]),
    f([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0, 0, 1]),
    f([[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]], [0, 0, -1]),
    f([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], [1, 0, 0]),
    f([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [-1, 0, 0]),
  ];
}

/** Quarter turns that carry canonical direction `from` onto `to`. */
function quarters(order: Dir[], from: Dir, to: Dir): number {
  return order.indexOf(to) - order.indexOf(from);
}

/** Eden ramp, canonical high edge S: full back face at z = 1, slope down to z = 0. */
function edenRamp(d: Dir): Piece {
  const faces: Face[] = [
    { pts: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]], normal: [0, 0, 1], hot: true },
    { pts: [[0, 0, 0], [1, 0, 0], [1, 1, 1], [0, 1, 1]], normal: [0, 1, -1], hot: false },
    { pts: [[1, 0, 0], [1, 0, 1], [1, 1, 1]], normal: [1, 0, 0], hot: false },
    { pts: [[0, 0, 0], [0, 1, 1], [0, 0, 1]], normal: [-1, 0, 0], hot: false },
    { pts: [[0, 0, 0], [0, 0, 1], [1, 0, 1], [1, 0, 0]], normal: [0, -1, 0], hot: false },
  ];
  const k = quarters(CARDINALS, "S", d);
  return { faces: faces.map((f) => rotFace(f, k)), center: [0.5, 0.5, 0.5] };
}

/** Eden wedge, canonical corner SE: a full-height prism with solid +X and +Z faces. */
function edenWedge(d: Dir): Piece {
  const faces: Face[] = [
    { pts: [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]], normal: [1, 0, 0], hot: true },
    { pts: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]], normal: [0, 0, 1], hot: true },
    { pts: [[0, 0, 1], [0, 1, 1], [1, 1, 0], [1, 0, 0]], normal: [-1, 0, -1], hot: false },
    { pts: [[1, 1, 1], [1, 1, 0], [0, 1, 1]], normal: [0, 1, 0], hot: false },
    { pts: [[1, 0, 1], [0, 0, 1], [1, 0, 0]], normal: [0, -1, 0], hot: false },
  ];
  const k = quarters(DIAGONALS, "SE", d);
  return { faces: faces.map((f) => rotFace(f, k)), center: [0.5, 0.5, 0.5] };
}

/** A thin full-height slab hugging side `d` of the cell (canonical: N). */
function slab(d: Dir, thick: number, inset: number): Piece {
  const n = quarters(CARDINALS, "N", d);
  const faces = box(0, 0, inset, 1, 1, inset + thick, (nm) => nm[2] === -1).map((f) => rotFace(f, n));
  return { faces, center: [0.5, 0.5, 0.5] };
}

/** Minecraft stairs ascending toward `d` (the stair's `facing`). */
function mcStairs(d: Dir): Piece[] {
  const k = quarters(CARDINALS, "S", d);
  // canonical: upper half at the back (z 0.5–1), lower slab under the whole footprint
  const lower = box(0, 0, 0, 1, 0.5, 1).map((f) => rotFace(f, k));
  const upper = box(0, 0.5, 0.5, 1, 1, 1, (n) => n[2] === 1).map((f) => rotFace(f, k));
  const centre = (z: number): V3 => turnN([0.5, 0.5, z], k, true);
  return [{ faces: lower, center: centre(0.5) }, { faces: upper, center: centre(0.75) }];
}

function pieces(e: OrientationEntry, mc: boolean): Piece[] {
  const d = e.direction;
  if (!d) return [];
  switch (e.shape) {
    case "ramp": return mc ? mcStairs(d) : [edenRamp(d)];
    case "wedge":
      // 1.12 has no corner stair that survives without neighbours: the converter's default is
      // a full block (UX-AUDIT §3.1).
      return mc ? [{ faces: box(0, 0, 0, 1, 1, 1), center: [0.5, 0.5, 0.5] }] : [edenWedge(d)];
    case "door": return [slab(d, 0.18, 0)];
    case "portal":
      return mc
        ? [{ faces: box(0, 0, 0, 1, 0.8, 1, (n) => n[2] === -1).map((f) => rotFace(f, quarters(CARDINALS, "N", d))), center: [0.5, 0.4, 0.5] }]
        : [slab(d, 0.08, 0.46)];
    default: return [];
  }
}

const L: V3 = (() => {
  const v: V3 = [-0.3, 0.8, 0.5];
  const m = Math.hypot(...v);
  return [v[0] / m, v[1] / m, v[2] / m];
})();
const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const VIEW: V3 = [1, 1, 1];

function shade(base: [number, number, number], n: V3): string {
  const m = Math.hypot(...n) || 1;
  const t = 0.5 + 0.5 * Math.max(0, dot([n[0] / m, n[1] / m, n[2] / m], L));
  return `rgb(${base.map((c) => Math.round(c * t)).join(",")})`;
}

const EDEN_BASE: [number, number, number] = [190, 184, 170];
const MC_BASE: [number, number, number] = [150, 150, 160];
const ACCENT = "#4ade80";

const pts2 = (ps: V3[]) => ps.map((p) => proj(p).map((n) => n.toFixed(1)).join(",")).join(" ");

/** Small plan-view compass rose with an arrow toward `d` (N is up). */
function rose(d: Dir): string {
  const cx = 100;
  const cy = 26;
  const r = 15;
  const [vx, vz] = DIR_VEC[d];
  const m = Math.hypot(vx, vz);
  const tx = cx + (vx / m) * (r - 3);
  const ty = cy + (vz / m) * (r - 3);
  const ang = Math.atan2(ty - cy, tx - cx);
  const h = (da: number) => `${(tx - 5 * Math.cos(ang + da)).toFixed(1)},${(ty - 5 * Math.sin(ang + da)).toFixed(1)}`;
  const label = (t: string, x: number, y: number) =>
    `<text x="${x}" y="${y}" font-size="7" text-anchor="middle" fill="#9a9690" font-family="sans-serif">${t}</text>`;
  return (
    `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="#5a5852" stroke-width="1"/>` +
    label("N", cx, cy - r - 2) + label("S", cx, cy + r + 8) + label("E", cx + r + 5, cy + 2.5) + label("W", cx - r - 5, cy + 2.5) +
    `<line x1="${cx}" y1="${cy}" x2="${tx.toFixed(1)}" y2="${ty.toFixed(1)}" stroke="${ACCENT}" stroke-width="2"/>` +
    `<polygon points="${tx.toFixed(1)},${ty.toFixed(1)} ${h(0.5)} ${h(-0.5)}" fill="${ACCENT}"/>`
  );
}

/** Self-contained SVG (viewBox 120×100) for one directional block, or `null` for door/portal tops.
 * `width` scales the rendered size (default 120; height follows the 6:5 viewBox). */
export function glyphSvg(e: OrientationEntry, opts: { mc?: boolean; width?: number } = {}): string | null {
  const mc = !!opts.mc;
  const w = opts.width ?? 120;
  const ps = pieces(e, mc);
  if (!ps.length || !e.direction) return null;
  const base = mc ? MC_BASE : EDEN_BASE;
  // far-to-near painter order across pieces; faces inside a convex piece are back-face culled
  const sorted = [...ps].sort((a, b) => a.center[0] + a.center[2] - (b.center[0] + b.center[2]) || a.center[1] - b.center[1]);
  let body = "";
  let hidden = "";
  for (const p of sorted) {
    for (const f of p.faces) {
      if (dot(f.normal, VIEW) > 0) {
        body += `<polygon points="${pts2(f.pts)}" fill="${shade(base, f.normal)}" stroke="${f.hot ? ACCENT : "#2a2925"}" stroke-width="${f.hot ? 1.6 : 0.8}" stroke-linejoin="round"/>`;
      } else if (f.hot) {
        hidden += `<polygon points="${pts2(f.pts)}" fill="none" stroke="${ACCENT}" stroke-width="1.2" stroke-dasharray="3 2"/>`;
      }
    }
  }
  // ground footprint under the glyph
  const ground = `<polygon points="${pts2([[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]])}" fill="#23251f" stroke="#3a3c34" stroke-width="0.8"/>`;
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 100" width="${w}" height="${Math.round((w * 100) / 120)}" role="img" aria-label="${describe(e)}">` +
    ground + body + hidden + rose(e.direction) +
    `</svg>`
  );
}

const DIR_WORD: Record<Dir, string> = {
  N: "N", NE: "NE", E: "E", SE: "SE", S: "S", SW: "SW", W: "W", NW: "NW",
};

/** Plain-language caption, in the map frame (north = map ↑). */
export function describe(e: OrientationEntry): string {
  const d = e.direction ? DIR_WORD[e.direction] : "";
  const up = e.direction === "N" ? " (map ↑)" : "";
  switch (e.shape) {
    case "ramp": return `${e.family} ramp — rises toward ${d}${up}`;
    case "wedge": return `${e.family} wedge — solid corner ${d}`;
    case "door": return `Door — closed slab on the ${d} side`;
    case "portal": return `Portal — front faces ${d}`;
    case "door_top": return "Door, upper half";
    case "portal_top": return "Portal, upper half";
  }
}

/** Which Minecraft block the glyph's `mc: true` variant depicts. */
export function mcLabel(e: OrientationEntry): string | null {
  switch (e.shape) {
    case "ramp": return `stairs, facing ${e.direction}`;
    case "wedge": return "full block (default)";
    case "door": return "door (facing from §4.1)";
    case "portal": return "end portal frame";
    default: return null;
  }
}

export function parseOrientationTable(json: string): OrientationEntry[] {
  return JSON.parse(json) as OrientationEntry[];
}
