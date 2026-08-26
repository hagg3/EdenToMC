import React from "react";
import type { ScanReport } from "../hooks/useWorldScan";
import { colors, recessedWell } from "../styles/designSystem";

const EDEN_BLOCK_NAME_FALLBACK = (id: number) => `Block ${id}`;

interface Props {
  report: ScanReport;
}

/** World metadata surfaced from the scan's `ConversionReport` — not shown anywhere in the
 * UI before Phase 9; previously the report existed only for Rust tests to inspect. */
export function ReportPanel({ report }: Props) {
  return (
    <div style={{ ...recessedWell({ padding: 14, borderRadius: 8 }), fontSize: 12 }}>
      <div style={{ fontWeight: 700, color: colors.TEXT, marginBottom: 8, fontSize: 13 }}>
        {report.world_name || "(unnamed world)"}
      </div>
      <Row label="Format version" value={String(report.version)} />
      <Row label="Bands / max height" value={`${report.digest_bands} bands (0–${report.digest_bands * 16 - 1})`} />
      <Row label="Chunk-size rule" value={report.chunk_size_rule} />
      <Row label="Directory rows" value={`${report.directory_rows} (${report.rejected_rows} rejected)`} />
      <Row label="Columns scanned" value={String(report.columns_converted)} />
      {report.columns_truncated > 0 && <Row label="Columns truncated" value={String(report.columns_truncated)} warn />}
      <Row label="Digest sample step" value={`${report.digest_step} block${report.digest_step === 1 ? "" : "s"}/sample`} />

      {report.unknown_block_types.length > 0 && (
        <div style={{ marginTop: 10, paddingTop: 8, borderTop: "1px solid rgba(255,255,255,.08)" }}>
          <div style={{ color: colors.TEXT_MUTED, marginBottom: 4, fontSize: 11, textTransform: "uppercase", letterSpacing: "0.04em" }}>
            Unmapped block types (become stone)
          </div>
          {report.unknown_block_types.slice(0, 8).map(([type, count]) => (
            <div key={type} style={{ display: "flex", justifyContent: "space-between", color: colors.TEXT_DIM, padding: "1px 0" }}>
              <span>{EDEN_BLOCK_NAME_FALLBACK(type)}</span>
              <span style={{ color: colors.TEXT_MUTED }}>{count.toLocaleString()} voxels</span>
            </div>
          ))}
          {report.unknown_block_types.length > 8 && (
            <div style={{ color: colors.TEXT_MUTED, marginTop: 2 }}>
              …and {report.unknown_block_types.length - 8} more
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function Row({ label, value, warn }: { label: string; value: string; warn?: boolean }) {
  return (
    <div style={{ display: "flex", justifyContent: "space-between", padding: "2px 0" }}>
      <span style={{ color: colors.TEXT_MUTED }}>{label}</span>
      <span style={{ color: warn ? "#f2b84b" : colors.TEXT_DIM }}>{value}</span>
    </div>
  );
}
