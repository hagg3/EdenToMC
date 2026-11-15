import React from "react";
import type { ScanReport } from "../hooks/useWorldScan";
import { EDEN_BLOCK_NAMES } from "../types";
import { Banner, Box, Table } from "../ui";

interface Props {
  report: ScanReport;
}

/** The Report tab: what the scan found, and which block types the mapping does not cover. */
export function ReportPanel({ report }: Props) {
  const unknown = report.unknown_block_types;
  return (
    <>
      <Box title={report.world_name || "(unnamed world)"}>
        <dl className="facts">
          <dt>Format version</dt><dd>{report.version}</dd>
          <dt>Bands / max height</dt><dd>{report.digest_bands} bands (0{"–"}{report.digest_bands * 16 - 1})</dd>
          <dt>Chunk-size rule</dt><dd>{report.chunk_size_rule}</dd>
          <dt>Directory rows</dt><dd>{report.directory_rows} ({report.rejected_rows} rejected)</dd>
          <dt>Columns scanned</dt><dd>{report.columns_converted}</dd>
          {report.columns_truncated > 0 && <><dt>Columns truncated</dt><dd className="warn">{"⚠"} {report.columns_truncated}</dd></>}
          <dt>Digest sample step</dt><dd>{report.digest_step} block{report.digest_step === 1 ? "" : "s"}/sample</dd>
        </dl>
      </Box>
      <Box title="Unmapped block types">
        {unknown.length === 0 ? (
          <Banner tone="ok">Every block type in this world has a mapping.</Banner>
        ) : (
          <div className="stack">
            <p style={{ margin: 0 }}>These become stone.</p>
            <Table
              label="Unmapped block types"
              rows={unknown}
              rowKey={([type]) => String(type)}
              columns={[
                { key: "n", header: "Block", render: ([type]) => EDEN_BLOCK_NAMES[type] ?? `Block ${type}` },
                { key: "c", header: "Voxels", num: true, render: ([, count]) => count.toLocaleString() },
              ]}
            />
          </div>
        )}
      </Box>
    </>
  );
}
