import React from "react";
import { Box, Button, Disclosure, Panel, TabRail, type TabItem } from "../ui";
import eden88 from "../ui/assets/b88-eden.png";
import discord88 from "../ui/assets/b88-discord.png";
import github88 from "../ui/assets/b88-github.png";
import { NEWS } from "../news";

export const EDEN_CE = "https://hagg3.github.io/edencom/";
export const GITHUB = "https://github.com/hagg3/EdenToMC";
export const DISCORD = "https://discord.gg/SgEQfurMmj";

export function Masthead({ facts, onClose, closeDisabled }: { facts?: string; onClose?: () => void; closeDisabled?: boolean }) {
  if (!facts) {
    return (
      <header className="mast">
        <div>
          <h1 className="mast__title">Eden to Minecraft</h1>
          <p className="mast__tag">Convert Eden worlds, right in your browser</p>
        </div>
        <div className="mast__right">Minecraft Java 1.12<br />Nothing is uploaded</div>
      </header>
    );
  }
  return (
    <header className="mast mast--compact">
      <div className="mast__left">
        <h1 className="mast__title">Eden to Minecraft</h1>
        <span className="mast__facts">{facts}</span>
      </div>
      <Button icon="x" onClick={onClose} disabled={closeDisabled}>Close world</Button>
    </header>
  );
}

export const Tabs = (p: { items: TabItem[]; value: string; onChange: (id: string) => void }) =>
  <TabRail {...p} label="Sections" />;

export function Footer() {
  return (
    <footer className="foot">
      <span>Eden by Ari Ronen. Not affiliated with Mojang or Microsoft. Runs entirely in your browser.</span>
      <span className="foot__badges">
        <a href={EDEN_CE}><img src={eden88} width={88} height={31} alt="Eden CE, community fork" /></a>
        <a href={DISCORD}><img src={discord88} width={88} height={31} alt="Eden CE Discord" /></a>
        <a href={GITHUB}><img src={github88} width={88} height={31} alt="EdenToMC on GitHub" /></a>
      </span>
    </footer>
  );
}

function HowItWorks() {
  return (
    <Box title="How it works">
      <ol>
        <li>Drop your world</li>
        <li>Check the region and blocks</li>
        <li>Convert, then unzip into <code>saves/</code></li>
      </ol>
    </Box>
  );
}
function WhatsNew() {
  return (
    <Box title="What's new">
      <ul className="news">
        {NEWS.map(n => (
          <li key={n.date + n.text}><time>{n.date}</time>{n.href ? <a href={n.href}>{n.text}</a> : n.text}</li>
        ))}
      </ul>
    </Box>
  );
}
function HelpBox() {
  return (
    <Box title="Help">
      <ul>
        <li><a href="#help">FAQ and install steps</a></li>
        <li><a href={DISCORD}>Discord</a></li>
        <li><a href={EDEN_CE}>Eden CE</a></li>
      </ul>
    </Box>
  );
}

/** Main column + sidebar of RAISED boxes (landing and Help). */
export function MainSide({ children }: { children: React.ReactNode }) {
  return (
    <div className="cols">
      <Panel>{children}</Panel>
      <aside><HowItWorks /><WhatsNew /><HelpBox /></aside>
    </div>
  );
}

export function LandingMain({ drop }: { drop: React.ReactNode }) {
  return (
    <>
      <h1>Convert your Eden world</h1>
      {drop}
      <Disclosure title="Where do I find my world file?">
        <p>Eden saves worlds as <code>.eden</code> files in its save folder, and exports them from the world menu. A zipped or gzipped world works as it is.</p>
      </Disclosure>
      <Disclosure title="What does it convert?">
        <p>Blocks and paint, ramps and wedges with their direction, doors, fluid levels, and your spawn point. Anything without a Minecraft match becomes stone and is listed in the Report tab.</p>
      </Disclosure>
      <p>It also exports a region as OBJ, VMF, JSON or VOX.</p>
    </>
  );
}

export function HelpMain() {
  return (
    <>
      <h1>Help</h1>
      <h2>Install your world</h2>
      <ol>
        <li>Extract the ZIP. You get <code>level.dat</code> and a <code>region/</code> folder.</li>
        <li>Open your Minecraft saves folder, <code>~/.minecraft/saves/</code> (<code>%appdata%\.minecraft\saves</code> on Windows).</li>
        <li>Create a new folder and put both inside it.</li>
        <li>Start Minecraft Java 1.12.2, then Singleplayer. Newer versions upgrade the world when they open it.</li>
      </ol>
      <h2>Orientation</h2>
      <p>North is map-up. A ramp rises away from you as you place it, and the converted stairs face the same way. Door halves are paired from the lower half up.</p>
      <h2>FAQ</h2>
      <Disclosure title="Is my world uploaded?"><p>No. Everything runs in this page; the file never leaves your computer.</p></Disclosure>
      <Disclosure title="My file is over 2 GB"><p>Raw files that large cannot be loaded in a browser. Use the zipped version of the world.</p></Disclosure>
      <Disclosure title="Why is the sky or terrain empty?"><p>Unconverted chunks are void by default. Turn on vanilla terrain in the World tab to fill them.</p></Disclosure>
      <Disclosure title="Why did some blocks become stone?"><p>Block types the mapping does not cover fall back to stone. The Report tab lists them.</p></Disclosure>
      <Disclosure title="Which export formats are there?"><p>Minecraft world (ZIP), Wavefront OBJ, Source VMF, JSON block dump and MagicaVoxel VOX. The last four export the region you select on the map.</p></Disclosure>
      <h2>Credits</h2>
      <p>Eden is by Ari Ronen. This tool is not affiliated with Mojang or Microsoft. Community: <a href={DISCORD}>Discord</a>, <a href={EDEN_CE}>Eden CE</a>.</p>
    </>
  );
}
