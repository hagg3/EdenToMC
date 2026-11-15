import React, { useRef, useState } from "react";
import {
  BlockMapping, BlockEntry, BlockRef, MappingCheck, PaintedFamily, blockKey, blockLabel,
  EDEN_BLOCK_NAMES, MC_BLOCK_OPTIONS, PAINTED_FAMILIES, PAINT_LABELS,
} from "../types";
import { Box, Button, Disclosure, Select, Swatch } from "../ui";

interface Props {
  mapping: BlockMapping;
  onChange: (m: BlockMapping) => void;
  /** Runs an imported mapping through the converter's own migration (`migrate_mapping_json`). */
  migrate?: (json: string) => string;
  /**
   * The converter's validator (`check_mapping_json`). Since R.2 a bad entry no longer fails
   * the conversion — it's skipped and keeps its default — so import is where to say so.
   */
  check?: (json: string) => MappingCheck;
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
 * The picker's options, plus the block currently selected if it is not one of them,
 * which happens for an imported mapping that names a block this list does not offer, and
 * for a numeric pair the converter could not migrate. Without this the `<select>` would
 * silently show the first option and overwrite the user's choice on the next edit.
 */
function BlockSelect({ value, onChange, label, ariaLabel }: {
  value: BlockRef;
  onChange: (b: BlockRef) => void;
  label?: string;
  ariaLabel: string;
}) {
  const key = blockKey(value);
  const known = OPTIONS_BY_KEY.has(key);
  return (
    <Select
      label={label}
      value={key}
      aria-label={ariaLabel}
      onChange={e => {
        const picked = OPTIONS_BY_KEY.get(e.target.value);
        if (picked) onChange(picked);
      }}
    >
      {!known && <option value={key}>{blockLabel(value)} (from file)</option>}
      {MC_BLOCK_OPTIONS.map(o => (
        <option key={blockKey(o.block)} value={blockKey(o.block)}>{o.label}</option>
      ))}
    </Select>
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
    <div className="row">
      <Swatch size="sm" color={`rgb(${r},${g},${b})`} />
      <span className="mrow__lab" style={{ minWidth: 96 }}>{paintByte} {"\u2013"} {label}</span>
      <div className="grow">
        <BlockSelect value={block} onChange={onUpdate} ariaLabel={`Block for paint ${paintByte} \u2013 ${label}`} />
      </div>
      <Button tone="danger" icon="x" aria-label={`Remove override for paint ${paintByte} \u2013 ${label}`} onClick={onRemove} />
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
    <div className="stack">
      <Select label="Add override for paint" value={paintByte} onChange={e => setPaintByte(Number(e.target.value))}>
        {availablePaints.map(p => (
          <option key={p} value={p}>{p} {"\u2013"} {PAINT_LABELS[p - 1] ?? `Paint ${p}`}</option>
        ))}
      </Select>
      <div className="row">
        <div className="grow"><BlockSelect value={block} onChange={setBlock} ariaLabel="Block for new paint override" /></div>
        <Button tone="go" icon="plus" onClick={handleAdd}>Add</Button>
      </div>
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
  const setPaintedFamily = (f: PaintedFamily) => onUpdate({ ...entry, painted_family: f });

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
    <div className="mrow">
      <div className="mrow__name"><span className="mrow__id">{edenId}</span>{blockName}</div>
      <BlockSelect label="Unpainted" value={entry.unpainted} onChange={setUnpainted} ariaLabel={`Unpainted Minecraft block for ${blockName}`} />
      <div className="mrow__pair">
        <div className="grow">
          <Select
            label="If painted"
            value={entry.painted_family}
            aria-label={`Painted Minecraft block family for ${blockName}`}
            onChange={e => setPaintedFamily(e.target.value as PaintedFamily)}
          >
            {PAINTED_FAMILIES.map(f => <option key={f.value} value={f.value}>{f.label}</option>)}
          </Select>
        </div>
        <Button
          pressed={advancedOpen}
          onClick={() => setAdvancedOpen(o => !o)}
          aria-expanded={advancedOpen}
          aria-label={`${advancedOpen ? "Hide" : "Show"} per-color overrides for ${blockName}${overrideCount > 0 ? ` (${overrideCount} set)` : ""}`}
        >
          Colors{overrideCount > 0 ? ` ${overrideCount}` : ""}
        </Button>
      </div>
      {advancedOpen && (
        <div className="mrow__over">
          <div className="mrow__lab">Per-color overrides take priority over the family setting above.</div>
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
          <AddOverrideRow existingKeys={new Set(Object.keys(paintColors).map(Number))} onAdd={setOverride} />
        </div>
      )}
    </div>
  );
}

export function BlockMappingEditor({ mapping, onChange, migrate, check, paintRgb }: Props) {
  const importRef = useRef<HTMLInputElement>(null);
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
        const problems = check?.(txt).diagnostics.filter(d => d.severity === "error") ?? [];
        if (problems.length > 0) {
          alert(
            `Loaded, but ${problems.length} ${problems.length === 1 ? "entry" : "entries"} will be skipped ` +
            "when converting (those blocks keep their default):\n\n" +
            problems.map(d => "• " + d.message + (d.hint ? ` (did you mean ${d.hint}?)` : "")).join("\n"),
          );
        }
      } catch (err) {
        alert("Could not load mapping: " + err);
      }
    });
  };

  return (
    <Box title="Block mapping">
      <div className="stack">
        <p style={{ margin: 0 }}>Customise how each Eden block maps to Minecraft. Use Colors for per-color overrides.</p>
        <div className="row">
          <Button icon="download" onClick={exportJson}>Export JSON</Button>
          <Button icon="upload" onClick={() => importRef.current?.click()}>Import JSON</Button>
          <input ref={importRef} type="file" accept=".json" hidden onChange={importJson} />
        </div>
        {GROUP_LABELS.map(([label, ids]) => (
          <Disclosure key={label} title={label} defaultOpen={label === "Core Blocks"}>
            <div className="disc-body">
              {ids.map(id => {
                const entry = mapping.blocks[String(id)];
                if (!entry) return null;
                return <BlockRow key={id} edenId={id} entry={entry} paintRgb={rgb} onUpdate={e => update(id, e)} />;
              })}
            </div>
          </Disclosure>
        ))}
      </div>
    </Box>
  );
}
