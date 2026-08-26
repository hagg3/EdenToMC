import React, { useState } from "react";
import {
  BlockMapping, BlockEntry, BlockRef, PaintedFamily, blockKey, blockLabel,
  EDEN_BLOCK_NAMES, MC_BLOCK_OPTIONS, PAINTED_FAMILIES, PAINT_LABELS,
} from "../types";
import { chromeButton, chromeButtonAccent, recessedWell, colors, ACCENT_HEX, DANGER_HEX } from "../styles/designSystem";

interface Props {
  mapping: BlockMapping;
  onChange: (m: BlockMapping) => void;
  /** Runs an imported mapping through the converter's own migration (`migrate_mapping_json`). */
  migrate?: (json: string) => string;
  /**
   * `colors::PAINT_RGB` from the converter (`paint_colors_json()`), index 0 = the no-paint
   * sentinel, 1–54 = the game's paint colours — see `types.ts`'s `PAINT_LABELS` doc comment
   * for why RGB no longer lives in this file. Falls back to plain grey swatches if the WASM
   * module hasn't finished loading yet (shouldn't normally happen — this panel only renders
   * once `mapping` itself, also WASM-sourced, is available).
   */
  paintRgb?: [number, number, number][];
}

const FALLBACK_RGB: [number, number, number] = [128, 128, 128];

/** Look a block state up by its key, for turning a `<select>` value back into a state. */
const OPTIONS_BY_KEY = new Map(MC_BLOCK_OPTIONS.map(o => [blockKey(o.block), o.block]));

/**
 * The picker's options, plus the block currently selected if it is not one of them —
 * which happens for an imported mapping that names a block this list does not offer, and
 * for a numeric pair the converter could not migrate. Without this the `<select>` would
 * silently show the first option and overwrite the user's choice on the next edit.
 */
function BlockSelect({ value, onChange, style, ariaLabel }: {
  value: BlockRef;
  onChange: (b: BlockRef) => void;
  style?: React.CSSProperties;
  ariaLabel: string;
}) {
  const key = blockKey(value);
  const known = OPTIONS_BY_KEY.has(key);
  return (
    <select
      value={key}
      aria-label={ariaLabel}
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

function PaintOverrideRow({ paintByte, block, paintRgb, onUpdate, onRemove }: {
  paintByte: number;
  block: BlockRef;
  paintRgb: [number, number, number][];
  onUpdate: (b: BlockRef) => void;
  onRemove: () => void;
}) {
  const label = PAINT_LABELS[paintByte - 1] ?? `Paint ${paintByte}`;
  const [r, g, b] = paintRgb[paintByte] ?? FALLBACK_RGB;
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 4 }}>
      <span aria-hidden="true" style={{
        display: "inline-block", width: 14, height: 14, borderRadius: 3, flexShrink: 0,
        background: `rgb(${r},${g},${b})`, boxShadow: "inset 0 0 0 1px rgba(0,0,0,.4)",
      }} />
      <span style={{ color: colors.TEXT_MUTED, fontSize: 11, minWidth: 100, flexShrink: 0 }}>
        {paintByte} – {label}
      </span>
      <span aria-hidden="true" style={{ color: colors.TEXT_MUTED, fontSize: 11 }}>→</span>
      <BlockSelect value={block} onChange={onUpdate} style={{ flex: 1 }} ariaLabel={`Block for paint ${paintByte} – ${label}`} />
      <button
        onClick={onRemove}
        aria-label={`Remove override for paint ${paintByte} – ${label}`}
        style={{
          background: "none", border: "none", color: DANGER_HEX, cursor: "pointer",
          fontSize: 14, padding: "0 2px", lineHeight: 1, flexShrink: 0,
        }}
      >✕</button>
    </div>
  );
}

function AddOverrideRow({ existingKeys, paintRgb, onAdd }: {
  existingKeys: Set<number>;
  paintRgb: [number, number, number][];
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
  void paintRgb; // swatch colour is shown per-row elsewhere; kept as a prop for symmetry/future use

  return (
    <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 6, paddingTop: 6, borderTop: "1px solid rgba(255,255,255,.08)" }}>
      <select
        value={paintByte}
        aria-label="Paint color to add an override for"
        onChange={e => setPaintByte(Number(e.target.value))}
        style={{ ...selectStyle, width: 160, flexShrink: 0 }}
      >
        {availablePaints.map(p => (
          <option key={p} value={p}>{p} – {PAINT_LABELS[p - 1] ?? `Paint ${p}`}</option>
        ))}
      </select>
      <span aria-hidden="true" style={{ color: colors.TEXT_MUTED, fontSize: 11 }}>→</span>
      <BlockSelect value={block} onChange={setBlock} style={{ flex: 1 }} ariaLabel="Block for new paint override" />
      <button onClick={handleAdd} style={{ ...chromeButtonAccent(false, undefined, undefined, { padding: "3px 10px", fontSize: 11, fontWeight: 600 }), flexShrink: 0 }}>
        + Add
      </button>
    </div>
  );
}

function BlockRow({ edenId, entry, paintRgb, onUpdate }: {
  edenId: number;
  entry: BlockEntry;
  paintRgb: [number, number, number][];
  onUpdate: (e: BlockEntry) => void;
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false);

  const setUnpainted = (block: BlockRef) => onUpdate({ ...entry, unpainted: block });
  const setPaintedFamily = (f: PaintedFamily) =>
    onUpdate({ ...entry, painted_family: f });

  const paintColors = entry.paint_colors ?? {};
  const overrideCount = Object.keys(paintColors).length;
  const blockName = EDEN_BLOCK_NAMES[edenId] ?? `Block ${edenId}`;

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
      <tr style={{ borderBottom: advancedOpen ? "none" : "1px solid rgba(255,255,255,.06)" }}>
        <td style={{ padding: "6px 8px", color: colors.TEXT_DIM, fontSize: 12, whiteSpace: "nowrap" }}>
          <span style={{ color: colors.TEXT_MUTED, marginRight: 6 }}>{edenId}</span>
          {blockName}
        </td>
        <td style={{ padding: "6px 8px" }}>
          <BlockSelect value={entry.unpainted} onChange={setUnpainted} ariaLabel={`Unpainted Minecraft block for ${blockName}`} />
        </td>
        <td style={{ padding: "6px 8px" }}>
          <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
            <select
              value={entry.painted_family}
              aria-label={`Painted Minecraft block family for ${blockName}`}
              onChange={e => setPaintedFamily(e.target.value as PaintedFamily)}
              style={{ ...selectStyle, flex: 1, color: entry.painted_family !== "none" ? ACCENT_HEX : colors.TEXT_MUTED }}
            >
              {PAINTED_FAMILIES.map(f => (
                <option key={f.value} value={f.value}>{f.label}</option>
              ))}
            </select>
            <button
              onClick={() => setAdvancedOpen(o => !o)}
              aria-expanded={advancedOpen}
              aria-label={`${advancedOpen ? "Hide" : "Show"} per-color overrides for ${blockName}${overrideCount > 0 ? ` (${overrideCount} set)` : ""}`}
              style={{
                ...chromeButton(false, { padding: "3px 7px", fontSize: 11, borderRadius: 5 }),
                ...(overrideCount > 0 || advancedOpen ? { boxShadow: `inset 0 0 0 1px ${ACCENT_HEX}, 0 .5px .5px rgba(255,255,255,.2)`, color: ACCENT_HEX } : {}),
                flexShrink: 0, whiteSpace: "nowrap",
              }}
            >
              {advancedOpen ? "▲" : "⚙"}{overrideCount > 0 ? ` ${overrideCount}` : ""}
            </button>
          </div>
        </td>
      </tr>
      {advancedOpen && (
        <tr style={{ borderBottom: "1px solid rgba(255,255,255,.06)" }}>
          <td colSpan={3} style={{ padding: "6px 12px 10px 24px", background: "rgba(0,0,0,.2)" }}>
            <div style={{ fontSize: 11, color: colors.TEXT_MUTED, marginBottom: 4 }}>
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
                  paintRgb={paintRgb}
                  onUpdate={b => setOverride(paintByte, b)}
                  onRemove={() => removeOverride(paintByte)}
                />
              ))}
            <AddOverrideRow
              existingKeys={new Set(Object.keys(paintColors).map(Number))}
              paintRgb={paintRgb}
              onAdd={setOverride}
            />
          </td>
        </tr>
      )}
    </>
  );
}

const selectStyle: React.CSSProperties = {
  ...recessedWell({ borderRadius: 6, padding: "4px 6px" }),
  fontSize: 12,
  width: "100%",
};

export function BlockMappingEditor({ mapping, onChange, migrate, paintRgb }: Props) {
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({ "Core Blocks": true });
  const rgb = paintRgb ?? [];

  const update = (id: number, entry: BlockEntry) => {
    // Bug fix (Phase 9): this used to omit `mapping.version`, so an edited mapping exported
    // without its schema version — round-tripping it back through `migrate_mapping_json`
    // would still work (an absent version is treated as the pre-Phase-6 schema and migrated),
    // but the exported file silently lost the version tag it came in with.
    onChange({ version: mapping.version, blocks: { ...mapping.blocks, [String(id)]: entry } });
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
      <div style={{ display: "flex", gap: 8, marginBottom: 16, alignItems: "center", flexWrap: "wrap" }}>
        <span style={{ color: colors.TEXT_DIM, fontSize: 13, flex: 1, minWidth: 200 }}>
          Customise how each Eden block maps to Minecraft. Use ⚙ for per-color overrides.
        </span>
        <button onClick={exportJson} style={chromeButtonAccent(false, undefined, undefined, { padding: "6px 14px", fontSize: 12 })}>
          Export JSON
        </button>
        <label style={{ ...chromeButton(false, { padding: "6px 14px", fontSize: 12, display: "inline-block" }) }}>
          Import JSON
          <input type="file" accept=".json" style={{ display: "none" }} onChange={importJson} />
        </label>
      </div>

      {GROUP_LABELS.map(([label, ids]) => {
        const open = openGroups[label] ?? false;
        const panelId = `group-${label.replace(/\s+/g, "-").toLowerCase()}`;
        return (
          <div key={label} style={{ marginBottom: 8, borderRadius: 8, overflow: "hidden", boxShadow: "inset 0 0 0 1px rgba(255,255,255,.08)" }}>
            <button
              onClick={() => setOpenGroups(g => ({ ...g, [label]: !open }))}
              aria-expanded={open}
              aria-controls={panelId}
              style={{
                width: "100%", textAlign: "left", padding: "10px 14px",
                background: "rgba(255,255,255,.04)",
                border: "none", color: colors.TEXT, fontSize: 13, fontWeight: 600, cursor: "pointer",
                display: "flex", justifyContent: "space-between",
              }}
            >
              {label} <span aria-hidden="true" style={{ color: colors.TEXT_MUTED }}>{open ? "▲" : "▼"}</span>
            </button>
            {open && (
              <table id={panelId} style={{ width: "100%", borderCollapse: "collapse" }}>
                <thead>
                  <tr style={{ background: "rgba(0,0,0,.2)" }}>
                    <th style={thStyle}>Eden Block</th>
                    <th style={thStyle}>MC block (unpainted)</th>
                    <th style={thStyle}>MC block (if painted)</th>
                  </tr>
                </thead>
                <tbody>
                  {ids.map(id => {
                    const entry = mapping.blocks[String(id)];
                    if (!entry) return null;
                    return <BlockRow key={id} edenId={id} entry={entry} paintRgb={rgb} onUpdate={e => update(id, e)} />;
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
  color: colors.TEXT_MUTED, fontWeight: 600, textTransform: "uppercase", letterSpacing: "0.05em",
};
