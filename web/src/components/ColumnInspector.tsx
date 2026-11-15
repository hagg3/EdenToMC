import React, { useEffect, useMemo, useState } from "react";
import type { ColumnInspection, InspectionRun } from "../hooks/useWorldScan";
import { glyphSvg, describe, type OrientationEntry } from "../lib/orientationGlyphs";
import { PAINT_LABELS, EDEN_BLOCK_NAMES, blockLabel } from "../types";
import { Button, Swatch, Table, type Column } from "../ui";

interface Props {
  inspection: ColumnInspection | null;
  error: string | null;
  orientations: OrientationEntry[];
  /** `colors::PAINT_RGB`; index 0 is the no-paint sentinel. */
  paintRgb: [number, number, number][];
  onClose: () => void;
}

const NOTE_TEXT: Record<NonNullable<InspectionRun["note"]>, string> = {
  unknown_type: "not in the mapping, so it becomes stone",
  orphan_door: "no matching door half above or below, so it becomes air",
};

/**
 * Column inspector (Stage O.4), shown as a strip under the map: the clicked block column,
 * top-down. Each run of identical blocks shows its height range, Eden block and paint,
 * orientation glyph, and the Minecraft block the current mapping turns it into.
 */
export function ColumnInspector({ inspection, error, orientations, paintRgb, onClose }: Props) {
  const byId = useMemo(() => new Map(orientations.map(o => [o.id, o])), [orientations]);
  const [copied, setCopied] = useState(false);

  // Esc closes the strip, unless something else (an open popover or dialog, a select) already took it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const t = e.target as HTMLElement | null;
      if (t?.closest("select, [role=dialog], [role=listbox]")) return;
      onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const tp = inspection
    ? `/tp @p ${inspection.mc_x} ${inspection.runs.length ? inspection.runs[0].z_top + 1 : "~"} ${inspection.mc_z}`
    : "";

  const copyTp = () => {
    navigator.clipboard?.writeText(tp).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    }).catch(() => { /* clipboard unavailable, the command is still visible */ });
  };

  const columns: Column<InspectionRun>[] = [
    {
      key: "z", header: "Z", num: true,
      render: run => run.z_top === run.z_bottom ? `${run.z_top}` : `${run.z_bottom}–${run.z_top}`,
    },
    {
      key: "n", header: "×", num: true,
      render: run => run.z_top - run.z_bottom + 1,
    },
    {
      key: "eden", header: "Eden block",
      render: run => {
        const entry = byId.get(run.block_type);
        const glyph = entry ? glyphSvg(entry, { width: 40 }) : null;
        const name = EDEN_BLOCK_NAMES[run.block_type] ?? `Block ${run.block_type}`;
        const rgb = paintRgb[run.paint];
        const paintLabel = run.paint === 0 ? null : PAINT_LABELS[run.paint - 1] ?? `Paint ${run.paint}`;
        return (
          <>
            {glyph && <span className="glyph" title={entry ? describe(entry) : undefined} dangerouslySetInnerHTML={{ __html: glyph }} />}
            <b>{name}</b>
            {paintLabel && <> <Swatch size="sm" color={rgb ? `rgb(${rgb.join(",")})` : undefined} /> {paintLabel}</>}
            {entry && <div>{describe(entry)}</div>}
          </>
        );
      },
    },
    {
      key: "mc", header: "Becomes",
      render: run => (
        <>
          {blockLabel(run.mc)}
          {run.note && <div className="warn">{"⚠"} {NOTE_TEXT[run.note]}</div>}
        </>
      ),
    },
  ];

  return (
    <section className="strip" aria-label="Column inspector">
      <div className="strip__head">
        <div className="grow">
          {inspection ? (
            <>
              Eden <b>{inspection.x}, {inspection.y}</b> <span className="strip__muted">chunk {inspection.cx}, {inspection.cz}</span>
              {" · "}Minecraft <b>x {inspection.mc_x}, z {inspection.mc_z}</b>
            </>
          ) : "Column inspector"}
        </div>
        {inspection?.present && (
          <Button icon="copy" onClick={copyTp} title={tp}>{copied ? "Copied" : "Copy /tp"}</Button>
        )}
        <Button icon="x" aria-label="Close column inspector" onClick={onClose} />
      </div>

      {error && <div role="alert" className="banner banner--error">{error}</div>}

      {inspection && (!inspection.present ? (
        <div className="strip__muted">The world never saved this chunk, so nothing converts here.</div>
      ) : inspection.runs.length === 0 ? (
        <div className="strip__muted">All air, 0{"–"}{inspection.height - 1}.</div>
      ) : (
        <>
          <Table columns={columns} rows={inspection.runs} rowKey={r => String(r.z_top)} label="Blocks, top down" />
          <div className="strip__muted">Height is Eden z, which becomes Minecraft y. North is map-up.</div>
        </>
      ))}
    </section>
  );
}
