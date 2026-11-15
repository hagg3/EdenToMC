import React, { useState } from "react";
import "./eden.css";
import { ICONS, type IconName } from "./icons";
import {
  Badge, Banner, Box, Button, Checkbox, Chip, Dialog, Disclosure, Field, Icon, Kbd, NumberField, Panel, Popover,
  Progress, Radio, RangeSlider, Segmented, Select, Slider, Swatch, TabRail, Table, Toggle, Well,
} from "./index";

const TABS = [
  { id: "world", label: "World", icon: "map" as const },
  { id: "blocks", label: "Blocks", icon: "layers" as const, badge: "⚠ 1" },
  { id: "rules", label: "Rules", icon: "list" as const, badge: 3 },
  { id: "report", label: "Report", icon: "file-text" as const, disabled: true },
  { id: "help", label: "Help", icon: "help-circle" as const },
];
const ROWS = [
  { id: "2", name: "Stone", mc: "stone", n: 1204512 },
  { id: "3", name: "Dirt", mc: "dirt", n: 804211 },
  { id: "24", name: "Ramp S", mc: "stone_stairs", n: 4120 },
];

/** Every primitive in every state. Hover and keyboard focus are live: point at / tab to a control. */
function Sheet({ dark }: { dark?: boolean }) {
  const [tab, setTab] = useState("world");
  const [seg, setSeg] = useState("a");
  const [sel, setSel] = useState("3");
  const [pop, setPop] = useState(false);
  const [range, setRange] = useState<[number, number]>([10, 60]);
  const [on, setOn] = useState(true);
  return (
    <div className={dark ? "well well--dark eden-dark" : "stack"} style={{ padding: 10, display: "flex", flexDirection: "column", gap: 12 }}>
      <h2 className="box__t" style={{ color: dark ? "var(--gray-50)" : undefined, textShadow: "none" }}>{dark ? "Dark map well" : "Light window"}</h2>

      <div className="row">
        <Button>Default</Button>
        <Button pressed>Pressed</Button>
        <Button disabled>Disabled</Button>
        <Button tone="go">Go</Button>
        <Button tone="danger">Danger</Button>
        <Button icon="upload">Icon + label</Button>
        <Button icon="x" aria-label="Close" />
        <Button size="md">Md</Button>
      </div>
      <Button size="big" tone="go" icon="upload">Choose world…</Button>

      <TabRail label="Specimen tabs" items={TABS} value={tab} onChange={setTab} />
      <Segmented label="Specimen segmented" items={[{ id: "a", label: "Name" }, { id: "b", label: "Count" }, { id: "c", label: "Shape" }]} value={seg} onChange={setSeg} />

      <div className="row">
        <div style={{ width: 160 }}><Field label="Default" placeholder="Search…" /></div>
        <div style={{ width: 160 }}><Field label="Error" defaultValue="oops" invalid /></div>
        <div style={{ width: 160 }}><Field label="Disabled" defaultValue="locked" disabled /></div>
        <div style={{ width: 90 }}><NumberField label="Number" defaultValue={412} /></div>
        <div style={{ width: 160 }}><Select label="Select"><option>Minecraft world</option><option>Wavefront OBJ</option></Select></div>
        <div style={{ width: 160 }}><Select label="Disabled" disabled><option>Locked</option></Select></div>
      </div>

      <div className="row">
        <Checkbox label="Checked" defaultChecked /><Checkbox label="Unchecked" /><Checkbox label="Disabled" disabled />
        <Radio name={dark ? "rd" : "rl"} label="One" defaultChecked /><Radio name={dark ? "rd" : "rl"} label="Two" />
        <Toggle label="Toggle" checked={on} onChange={e => setOn(e.target.checked)} />
        <Toggle label="Disabled" disabled />
      </div>

      <div className="row">
        <div style={{ width: 200 }}><Slider min={0} max={100} defaultValue={40} aria-label="Slider" /></div>
        <div style={{ width: 200 }}><RangeSlider label="Z range" min={0} max={255} lo={range[0]} hi={range[1]} onChange={(a, b) => setRange([a, b])} /></div>
        <span className="value">{range[0]}–{range[1]}</span>
        <div style={{ width: 120 }}><Slider min={0} max={100} defaultValue={40} disabled aria-label="Disabled slider" /></div>
      </div>

      <Table label="Specimen table" rowKey={r => r.id} selected={sel} onSelect={setSel}
        columns={[
          { key: "sw", header: "", render: () => <Swatch color="var(--gray-300)" /> },
          { key: "id", header: "Id", num: true, render: r => r.id },
          { key: "name", header: "Eden block", render: r => r.name, sort: "ascending" },
          { key: "mc", header: "Minecraft", render: r => <code>{r.mc}</code> },
          { key: "n", header: "Voxels", num: true, render: r => r.n.toLocaleString() },
        ]}
        rows={ROWS} />

      <div className="row">
        <Disclosure title="Disclosure">Hidden content.</Disclosure>
        <span style={{ position: "relative" }}>
          <Button pressed={pop} onClick={() => setPop(!pop)}>Popover</Button>
          {pop && <Popover label="Specimen popover" onClose={() => setPop(false)}><p style={{ margin: 0 }}>Esc or click outside closes me.</p><Button>Focusable</Button></Popover>}
        </span>
        <Badge>3</Badge><Chip onRemove={() => {}}>Chip</Chip><Kbd>Ctrl</Kbd>
        <Swatch size="sm" color="var(--danger-500)" title="14 px" /><Swatch color="var(--green-500)" title="16 px" /><Swatch size="lg" color="var(--gray-800)" title="24 px" />
        <Swatch size="lg" title="Transparent" />
      </div>

      <Banner>Info banner.</Banner>
      <Banner tone="ok">OK banner.</Banner>
      <Banner tone="error">Error banner.</Banner>
      <Progress label="Determinate" value={0.4} />
      <Progress label="Indeterminate" />

      <div className="row">
        {(Object.keys(ICONS) as IconName[]).map(n => <span key={n} title={n}><Icon name={n} /></span>)}
      </div>
    </div>
  );
}

export default function Specimen() {
  const [dlg, setDlg] = useState(false);
  return (
    <div className="page">
      <header className="mast"><div><h1 className="mast__title">Specimen</h1><p className="mast__tag">Every primitive × state</p></div>
        <div className="mast__right">Dev only · #specimen</div></header>
      <Panel>
        <Button onClick={() => setDlg(true)}>Open Dialog</Button>
        {dlg && (
          <Dialog title="Discard rules?" onClose={() => setDlg(false)}
            buttons={<><Button onClick={() => setDlg(false)}>Cancel</Button><Button tone="danger" onClick={() => setDlg(false)}>Discard</Button><Button tone="go" onClick={() => setDlg(false)}>Keep editing</Button></>}>
            <p>Three rules haven't been exported.</p>
          </Dialog>
        )}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12, marginTop: 12 }}>
          <Sheet />
          <Sheet dark />
        </div>
      </Panel>
      <Box title="A sidebar box"><p>RAISED panel with a Jersey title strip.</p></Box>
      <Well><div style={{ padding: 20, textAlign: "center" }}>SUNKEN well</div></Well>
    </div>
  );
}
