import React, { useMemo, useState } from "react";
import type { ColumnInspection, InspectionRun } from "../hooks/useWorldScan";
import { glyphSvg, describe, type OrientationEntry } from "../lib/orientationGlyphs";
import { EDEN_BLOCK_NAMES, PAINT_LABELS, blockLabel } from "../types";
import { colors, recessedWell, glassPanel } from "../styles/designSystem";

interface Props {
  inspection: ColumnInspection | null;
  error: string | null;
  orientations: OrientationEntry[];
  /** `colors::PAINT_RGB`; index 0 is the no-paint sentinel. */
  paintRgb: [number, number, number][];
  onClose: () => void;
}

const WARN = "#f2b84b";

const NOTE_TEXT: Record<NonNullable<InspectionRun["note"]>, string> = {
  unknown_type: "not in the mapping, so it becomes stone",
  orphan_door: "no matching door half above or below, so it becomes air",
};

/**
 * Column inspector (Stage O.4): the clicked block column, top-down. Each run of identical
 * blocks shows its height range, Eden block and paint, orientation glyph, and the Minecraft
 * block the current mapping turns it into. "Make a rule from this" arrives with the rules
 * tab (ROADMAP U.5).
 */
export function ColumnInspector({ inspection, error, orientations, paintRgb, onClose }: Props) {
  const byId = useMemo(() => new Map(orientations.map(o => [o.id, o])), [orientations]);
  const [copied, setCopied] = useState(false);

  const tp = inspection
    ? `/tp @p ${inspection.mc_x} ${inspection.runs.length ? inspection.runs[0].z_top + 1 : "~"} ${inspection.mc_z}`
    : "";

  const copyTp = () => {
    navigator.clipboard?.writeText(tp).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    }).catch(() => { /* clipboard unavailable — the command is still visible */ });
  };

  return (
    <section aria-label="Column inspector" style={{ ...glassPanel({ padding: 14 }), fontSize: 12 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
        <div style={legendStyle}>Column inspector</div>
        <button
          onClick={onClose}
          aria-label="Close column inspector"
          style={{ background: "none", border: "none", color: colors.TEXT_MUTED, cursor: "pointer", fontSize: 16, lineHeight: 1, padding: 2 }}
        >
          ×
        </button>
      </div>

      {error && <div role="alert" style={{ color: WARN }}>{error}</div>}

      {inspection && (
        <>
          <div style={{ color: colors.TEXT_DIM, lineHeight: 1.6 }}>
            <div>
              Eden <b style={{ color: colors.TEXT }}>{inspection.x}, {inspection.y}</b>
              <span style={{ color: colors.TEXT_MUTED }}> · chunk {inspection.cx}, {inspection.cz}</span>
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span>
                Minecraft <b style={{ color: colors.TEXT }}>x {inspection.mc_x}, z {inspection.mc_z}</b>
              </span>
              {inspection.present && (
                <button
                  onClick={copyTp}
                  title={tp}
                  style={{ ...recessedWell({ padding: "1px 6px", borderRadius: 4 }), fontSize: 11, cursor: "pointer", color: colors.TEXT_DIM }}
                >
                  {copied ? "Copied" : "Copy /tp"}
                </button>
              )}
            </div>
          </div>

          {!inspection.present ? (
            <div style={{ marginTop: 10, color: colors.TEXT_MUTED }}>
              The world never saved this chunk, so nothing converts here.
            </div>
          ) : inspection.runs.length === 0 ? (
            <div style={{ marginTop: 10, color: colors.TEXT_MUTED }}>All air, 0–{inspection.height - 1}.</div>
          ) : (
            <ol
              aria-label="Blocks, top down"
              style={{ ...recessedWell({ borderRadius: 6, padding: 0 }), listStyle: "none", margin: "10px 0 0", maxHeight: 380, overflowY: "auto" }}
            >
              {inspection.runs.map(run => (
                <RunRow key={run.z_top} run={run} entry={byId.get(run.block_type)} paintRgb={paintRgb} />
              ))}
            </ol>
          )}
          {inspection.present && (
            <div style={{ marginTop: 6, color: colors.TEXT_MUTED, fontSize: 11 }}>
              Height is Eden z, which becomes Minecraft y. North is map-up.
            </div>
          )}
        </>
      )}
    </section>
  );
}

function RunRow({ run, entry, paintRgb }: { run: InspectionRun; entry?: OrientationEntry; paintRgb: [number, number, number][] }) {
  const name = EDEN_BLOCK_NAMES[run.block_type] ?? `Block ${run.block_type}`;
  const glyph = entry ? glyphSvg(entry, { width: 48 }) : null;
  const rgb = paintRgb[run.paint];
  const paintLabel = run.paint === 0 ? null : PAINT_LABELS[run.paint - 1] ?? `Paint ${run.paint}`;
  const z = run.z_top === run.z_bottom ? `${run.z_top}` : `${run.z_bottom}–${run.z_top}`;
  const count = run.z_top - run.z_bottom + 1;

  return (
    <li style={{ display: "grid", gridTemplateColumns: "52px 1fr", gap: 8, padding: "7px 10px", borderBottom: "1px solid rgba(255,255,255,.05)" }}>
      <div style={{ color: colors.TEXT_MUTED, fontVariantNumeric: "tabular-nums" }}>
        <div style={{ color: colors.TEXT_DIM }}>{z}</div>
        {count > 1 && <div style={{ fontSize: 10 }}>×{count}</div>}
      </div>
      <div style={{ minWidth: 0 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          {glyph && (
            <span title={entry ? describe(entry) : undefined} style={{ flexShrink: 0, lineHeight: 0 }} dangerouslySetInnerHTML={{ __html: glyph }} />
          )}
          <div style={{ minWidth: 0 }}>
            <div style={{ color: colors.TEXT, fontWeight: 600 }}>{name}</div>
            {paintLabel && (
              <div style={{ display: "flex", alignItems: "center", gap: 5, color: colors.TEXT_DIM }}>
                <span
                  aria-hidden="true"
                  style={{
                    width: 10, height: 10, borderRadius: 2, flexShrink: 0,
                    background: rgb ? `rgb(${rgb.join(",")})` : "#777",
                    boxShadow: "inset 0 0 0 1px rgba(0,0,0,.4)",
                  }}
                />
                {paintLabel}
              </div>
            )}
          </div>
        </div>
        {entry && <div style={{ color: colors.TEXT_MUTED, fontSize: 11, marginTop: 2 }}>{describe(entry)}</div>}
        <div style={{ color: colors.TEXT_DIM, marginTop: 2, overflowWrap: "anywhere" }}>
          → {blockLabel(run.mc)}
        </div>
        {run.note && <div style={{ color: WARN, fontSize: 11, marginTop: 1 }}>⚠ {NOTE_TEXT[run.note]}</div>}
      </div>
    </li>
  );
}

const legendStyle: React.CSSProperties = {
  fontSize: 11, fontWeight: 600, color: colors.TEXT_MUTED, textTransform: "uppercase", letterSpacing: "0.05em",
};
