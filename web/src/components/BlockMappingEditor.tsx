import React, { useState } from "react";
import {
  BlockMapping, BlockEntry, BlockRef, PaintedFamily, blockKey, blockLabel,
  EDEN_BLOCK_NAMES, MC_BLOCK_OPTIONS, PAINTED_FAMILIES, EDEN_PAINT_COLORS,
} from "../types";

interface Props {
  mapping: BlockMapping;
  onChange: (m: BlockMapping) => void;
  /** Runs an imported mapping through the converter's own migration (`migrate_mapping_json`). */
  migrate?: (json: string) => string;
}

/** Look a block state up by its key, for turning a `<select>` value back into a state. */
const OPTIONS_BY_KEY = new Map(MC_BLOCK_OPTIONS.map(o => [blockKey(o.block), o.block]));

/**
 * The picker's options, plus the block currently selected if it is not one of them —
 * which happens for an imported mapping that names a block this list does not offer, and
 * for a numeric pair the converter could not migrate. Without this the `<select>` would
 * silently show the first option and overwrite the user's choice on the next edit.
 */
function BlockSelect({ value, onChange, style }: {
  value: BlockRef;
  onChange: (b: BlockRef) => void;
  style?: React.CSSProperties;
}) {
  const key = blockKey(value);
  const known = OPTIONS_BY_KEY.has(key);
  return (
    <select
      value={key}
      onChange={e => {
        const picked = OPTIONS_BY_KEY.get(e.target.value);
        if (picked) onChange(picked);
      }}
      style={{ ...selectStyle, ...style }}
    >
      {!known && <option value={key}>{blockLabel(value)} (from file)</option>}
      {MC_BLOCK_OPTIONS.map(o => (
        <option key={blockKey(o.block)} value={blockKey(o.block)}>{o.label}</option>
      ))}
    </select>
  );
}

const GROUP_LABELS: [string, number[]][] = [
  ["Core Blocks", [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23]],
  ["Ramps", [24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39]],
  ["Side Ramps / Wedges", [40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55]],
  ["Special Blocks", [56,57,58,59,60,61,62,63,64,65,66,67,68,69,70,71,72,73,74,75,76,77,78,79,80,81]],
  ["Expansion Blocks", [82,83,84,85,86,87,88,89,90,91,92,93,94,95,96,97,98,99,100,101,102,103,104,105,106,107,108,109,110,111]],
  ["New Blocks (2026-08 update)", [112,113,114,115,116,117,118,119,120,121,122,123,124,125,126,127]],
];

function PaintOverrideRow({ paintByte, block, onUpdate, onRemove }: {
  paintByte: number;
  block: BlockRef;
  onUpdate: (b: BlockRef) => void;
  onRemove: () => void;
}) {
  const color = EDEN_PAINT_COLORS[paintByte - 1];
  const [r, g, b] = color.rgb;
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 4 }}>
      <span style={{
        display: "inline-block", width: 14, height: 14, borderRadius: 3, flexShrink: 0,
        background: `rgb(${r},${g},${b})`, border: "1px solid #1a6b3a",
      }} />
      <span style={{ color: "#4d9970", fontSize: 11, minWidth: 100, flexShrink: 0 }}>
        {paintByte} – {color.label}
      </span>
      <span style={{ color: "#3d7a5a", fontSize: 11 }}>→</span>
      <BlockSelect value={block} onChange={onUpdate} style={{ flex: 1 }} />
      <button onClick={onRemove} style={{
        background: "none", border: "none", color: "#ef4444", cursor: "pointer",
        fontSize: 14, padding: "0 2px", lineHeight: 1, flexShrink: 0,
      }}>✕</button>
    </div>
  );
}

function AddOverrideRow({ existingKeys, onAdd }: {
  existingKeys: Set<number>;
  onAdd: (paintByte: number, block: BlockRef) => void;
}) {
  const [paintByte, setPaintByte] = useState<number>(() => {
    for (let i = 1; i <= 54; i++) if (!existingKeys.has(i)) return i;
    return 1;
  });
  const [block, setBlock] = useState<BlockRef>(MC_BLOCK_OPTIONS[1].block); // Stone

  const availablePaints = Array.from({ length: 54 }, (_, i) => i + 1).filter(p => !existingKeys.has(p));
  if (availablePaints.length === 0) return null;

  const handleAdd = () => {
    onAdd(paintByte, block);
    const next = availablePaints.find(p => p !== paintByte && !existingKeys.has(p));
    if (next) setPaintByte(next);
  };

  return (
    <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 6, paddingTop: 6, borderTop: "1px solid #1a6b3a" }}>
      <select
        value={paintByte}
        onChange={e => setPaintByte(Number(e.target.value))}
        style={{ ...selectStyle, width: 160, flexShrink: 0 }}
      >
        {availablePaints.map(p => {
          const c = EDEN_PAINT_COLORS[p - 1];
          return <option key={p} value={p}>{p} – {c.label}</option>;
        })}
      </select>
      <span style={{ color: "#3d7a5a", fontSize: 11 }}>→</span>
      <BlockSelect value={block} onChange={setBlock} style={{ flex: 1 }} />
      <button onClick={handleAdd} style={{
        background: "#15803d", color: "#f1f5f9", border: "none", borderRadius: 5,
        padding: "3px 8px", fontSize: 11, cursor: "pointer", fontWeight: 600, flexShrink: 0,
      }}>+ Add</button>
    </div>
  );
}

function BlockRow({ edenId, entry, onUpdate }: {
  edenId: number;
  entry: BlockEntry;
  onUpdate: (e: BlockEntry) => void;
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false);

  const setUnpainted = (block: BlockRef) => onUpdate({ ...entry, unpainted: block });
  const setPaintedFamily = (f: PaintedFamily) =>
    onUpdate({ ...entry, painted_family: f });

  const paintColors = entry.paint_colors ?? {};
  const overrideCount = Object.keys(paintColors).length;

  const setOverride = (paintByte: number, block: BlockRef) => {
    onUpdate({ ...entry, paint_colors: { ...paintColors, [String(paintByte)]: block } });
  };
  const removeOverride = (paintByte: number) => {
    const next = { ...paintColors };
    delete next[String(paintByte)];
    onUpdate({ ...entry, paint_colors: Object.keys(next).length > 0 ? next : undefined });
  };

  return (
    <>
      <tr style={{ borderBottom: advancedOpen ? "none" : "1px solid #1a6b3a" }}>
        <td style={{ padding: "6px 8px", color: "#86efac", fontSize: 12, whiteSpace: "nowrap" }}>
          <span style={{ color: "#3d7a5a", marginRight: 6 }}>{edenId}</span>
          {EDEN_BLOCK_NAMES[edenId] ?? `Block ${edenId}`}
        </td>
        <td style={{ padding: "6px 8px" }}>
          <BlockSelect value={entry.unpainted} onChange={setUnpainted} />
        </td>
        <td style={{ padding: "6px 8px" }}>
          <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
            <select
              value={entry.painted_family}
              onChange={e => setPaintedFamily(e.target.value as PaintedFamily)}
              style={{ ...selectStyle, flex: 1, color: entry.painted_family !== "none" ? "#34d399" : "#4d9970" }}
            >
              {PAINTED_FAMILIES.map(f => (
                <option key={f.value} value={f.value}>{f.label}</option>
              ))}
            </select>
            <button
              onClick={() => setAdvancedOpen(o => !o)}
              title={advancedOpen ? "Close overrides" : "Add per-color overrides"}
              style={{
                background: advancedOpen ? "#166534" : (overrideCount > 0 ? "#166534" : "#14532d"),
                border: `1px solid ${overrideCount > 0 ? "#22c55e" : "#1a6b3a"}`,
                color: overrideCount > 0 ? "#4ade80" : "#4d9970",
                borderRadius: 5, padding: "3px 7px", fontSize: 11,
                cursor: "pointer", whiteSpace: "nowrap", flexShrink: 0,
              }}
            >
              {advancedOpen ? "▲" : "⚙"}{overrideCount > 0 ? ` ${overrideCount}` : ""}
            </button>
          </div>
        </td>
      </tr>
      {advancedOpen && (
        <tr style={{ borderBottom: "1px solid #1a6b3a" }}>
          <td colSpan={3} style={{ padding: "6px 12px 10px 24px", background: "#052e16" }}>
            <div style={{ fontSize: 11, color: "#3d7a5a", marginBottom: 4 }}>
              Per-color overrides — these take priority over the family setting above.
            </div>
            {Object.entries(paintColors)
              .map(([k, v]) => ({ paintByte: Number(k), block: v }))
              .sort((a, b) => a.paintByte - b.paintByte)
              .map(({ paintByte, block }) => (
                <PaintOverrideRow
                  key={paintByte}
                  paintByte={paintByte}
                  block={block}
                  onUpdate={b => setOverride(paintByte, b)}
                  onRemove={() => removeOverride(paintByte)}
                />
              ))}
            <AddOverrideRow
              existingKeys={new Set(Object.keys(paintColors).map(Number))}
              onAdd={setOverride}
            />
          </td>
        </tr>
      )}
    </>
  );
}

const selectStyle: React.CSSProperties = {
  background: "#0d3d26",
  color: "#e2e8f0",
  border: "1px solid #1a6b3a",
  borderRadius: 6,
  padding: "4px 6px",
  fontSize: 12,
  width: "100%",
};

export function BlockMappingEditor({ mapping, onChange, migrate }: Props) {
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({ "Core Blocks": true });

  const update = (id: number, entry: BlockEntry) => {
    onChange({ blocks: { ...mapping.blocks, [String(id)]: entry } });
  };

  const exportJson = () => {
    const blob = new Blob([JSON.stringify(mapping, null, 2)], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "eden-mapping.json";
    a.click();
  };

  const importJson = (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    if (!f) return;
    f.text().then(txt => {
      try {
        // Mapping files exported before the block names replaced numeric (id, meta) pairs
        // are migrated by the converter itself, so there is one implementation of it.
        onChange(JSON.parse(migrate ? migrate(txt) : txt));
      } catch (err) {
        alert("Could not load mapping: " + err);
      }
    });
  };

  return (
    <div>
      <div style={{ display: "flex", gap: 8, marginBottom: 16, alignItems: "center" }}>
        <span style={{ color: "#86efac", fontSize: 13, flex: 1 }}>
          Customise how each Eden block maps to Minecraft. Use ⚙ for per-color overrides.
        </span>
        <button onClick={exportJson} style={btnStyle("#15803d")}>Export JSON</button>
        <label style={{ ...btnStyle("#14532d"), cursor: "pointer" }}>
          Import JSON
          <input type="file" accept=".json" style={{ display: "none" }} onChange={importJson} />
        </label>
      </div>

      {GROUP_LABELS.map(([label, ids]) => {
        const open = openGroups[label] ?? false;
        return (
          <div key={label} style={{ marginBottom: 8, border: "1px solid #1a6b3a", borderRadius: 8, overflow: "hidden" }}>
            <button
              onClick={() => setOpenGroups(g => ({ ...g, [label]: !open }))}
              style={{ width: "100%", textAlign: "left", padding: "10px 14px", background: "#14532d",
                border: "none", color: "#e2e8f0", fontSize: 13, fontWeight: 600, cursor: "pointer",
                display: "flex", justifyContent: "space-between" }}
            >
              {label} <span style={{ color: "#4d9970" }}>{open ? "▲" : "▼"}</span>
            </button>
            {open && (
              <table style={{ width: "100%", borderCollapse: "collapse" }}>
                <thead>
                  <tr style={{ background: "#0d3d26" }}>
                    <th style={thStyle}>Eden Block</th>
                    <th style={thStyle}>MC block (unpainted)</th>
                    <th style={thStyle}>MC block (if painted)</th>
                  </tr>
                </thead>
                <tbody>
                  {ids.map(id => {
                    const entry = mapping.blocks[String(id)];
                    if (!entry) return null;
                    return <BlockRow key={id} edenId={id} entry={entry} onUpdate={e => update(id, e)} />;
                  })}
                </tbody>
              </table>
            )}
          </div>
        );
      })}
    </div>
  );
}

const thStyle: React.CSSProperties = {
  padding: "6px 8px", textAlign: "left", fontSize: 11,
  color: "#4d9970", fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.05em",
};

function btnStyle(bg: string): React.CSSProperties {
  return {
    background: bg, color: "#f1f5f9", border: "none", borderRadius: 6,
    padding: "6px 12px", fontSize: 12, cursor: "pointer", fontWeight: 600,
  };
}
