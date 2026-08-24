import React, { useEffect, useState, useRef } from "react";
import { DropZone } from "./components/DropZone";
import { BlockMappingEditor } from "./components/BlockMappingEditor";
import { BlockMapping } from "./types";
import {
  chromeButton, chromeButtonAccent, glassPanel, recessedWell,
  spinnerStyle, bannerStyle, colors, ACCENT_HEX,
} from "./styles/designSystem";

type Phase = "idle" | "converting" | "done" | "error";

type WasmModule = {
  convert: (
    bytes: Uint8Array,
    mapping?: string | null,
    vanillaTerrain?: boolean | null,
    fullBright?: boolean | null,
  ) => Uint8Array<ArrayBufferLike>;
  migrate_mapping_json: (json: string) => string;
};

export default function App() {
  const wasmRef = useRef<WasmModule | null>(null);
  const [wasmReady, setWasmReady] = useState(false);

  const [file, setFile] = useState<File | null>(null);
  const [fileBytes, setFileBytes] = useState<Uint8Array | null>(null);
  const [phase, setPhase] = useState<Phase>("idle");
  const [status, setStatus] = useState("");
  const [zipBlob, setZipBlob] = useState<Blob | null>(null);
  const [mapping, setMapping] = useState<BlockMapping | null>(null);
  const [showMapping, setShowMapping] = useState(false);
  const [vanillaTerrain, setVanillaTerrain] = useState(false);
  const [fullBright, setFullBright] = useState(true);

  useEffect(() => {
    import("./wasm/eden_converter.js").then(async (mod) => {
      await mod.default();
      const jsonStr: string = mod.default_mapping_json();
      setMapping(JSON.parse(jsonStr));
      // Read the exports through a cast: `web/src/wasm/` is a build artefact regenerated
      // by CI on push (and by `wasm-pack build` locally), so the committed typings lag
      // behind `converter/src`. A stale bundle surfaces as a missing function at the call
      // site rather than a silently wrong conversion.
      const api = mod as unknown as WasmModule;
      wasmRef.current = { convert: api.convert, migrate_mapping_json: api.migrate_mapping_json };
      setWasmReady(true);
    }).catch(e => {
      setStatus("Failed to load converter: " + e);
      setPhase("error");
    });
  }, []);

  const handleFile = async (f: File) => {
    setFile(f); setFileBytes(null); setZipBlob(null); setPhase("idle"); setStatus("Reading file…");

    // Raw .eden files larger than ~2 GB cannot fit in a browser ArrayBuffer, and
    // even if they could, WASM would OOM duplicating them in linear memory.
    // ZIP-compressed worlds are fine — their compressed payload is tiny.
    const TWO_GB = 2 * 1024 * 1024 * 1024;
    if (f.size > TWO_GB) {
      try {
        const peek = new Uint8Array(await f.slice(0, 4).arrayBuffer());
        const isZip = peek[0] === 0x50 && peek[1] === 0x4B; // PK magic
        if (!isZip) {
          setPhase("error");
          setStatus(
            `File is ${(f.size / 1e9).toFixed(2)} GB — too large to load uncompressed in-browser. ` +
            `Please use the ZIP-compressed version of this world (the .eden file exported from the Eden app is usually already compressed).`
          );
          return;
        }
      } catch { /* fall through; arrayBuffer() will surface the real error */ }
    }

    try {
      const bytes = new Uint8Array(await f.arrayBuffer());
      setFileBytes(bytes);
      setStatus("");
    } catch (e) {
      setPhase("error");
      const msg = String(e);
      setStatus("Error reading file: " + msg +
        (msg.includes("NotReadable") || msg.includes("permission")
          ? " — ensure the file is not being synced by cloud storage or open in another app."
          : ""));
    }
  };

  const handleConvert = async () => {
    if (!fileBytes || !wasmRef.current || !mapping) return;
    setPhase("converting"); setStatus("Converting — this may take a moment for large worlds…");
    try {
      const bytes = fileBytes;
      await new Promise(r => setTimeout(r, 0));
      const result = wasmRef.current.convert(bytes, JSON.stringify(mapping), vanillaTerrain, fullBright);
      const blob = new Blob([new Uint8Array(result)], { type: "application/zip" });
      setZipBlob(blob); setPhase("done");
      setStatus(`Done! ${(blob.size / 1024).toFixed(1)} KB zip ready.`);
    } catch (e) {
      setPhase("error"); setStatus("Error: " + String(e));
    }
  };

  const handleDownload = () => {
    if (!zipBlob || !file) return;
    triggerDownload(zipBlob, file.name.replace(/\.eden$/i, "") + "-minecraft.zip");
  };

  const converting = phase === "converting";

  return (
    <div style={{ minHeight: "100vh", padding: "40px 16px 64px" }}>
      <div style={{ maxWidth: 820, margin: "0 auto" }}>

        {/* Header */}
        <header style={{ marginBottom: 32, textAlign: "center" }}>
          <h1 style={{ fontSize: 32, fontWeight: 800, color: colors.TEXT, letterSpacing: "-0.02em", margin: 0 }}>
            Eden → Minecraft Converter
          </h1>
          <p style={{ color: colors.TEXT_MUTED, marginTop: 8, fontSize: 15 }}>
            Convert <code>.eden</code> worlds to Java Minecraft 1.12 format, entirely in your browser.
          </p>
        </header>

        <main>
          {/* WASM loading */}
          {!wasmReady && phase !== "error" && (
            <div style={bannerStyle("info")} role="status" aria-live="polite">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 10 }}>
                <span style={spinnerStyle(16)} aria-hidden="true" />
                Loading converter…
              </span>
            </div>
          )}

          <section aria-label="File upload" style={{ marginTop: !wasmReady && phase !== "error" ? 16 : 0 }}>
            <DropZone onFile={handleFile} disabled={!wasmReady || converting} />
          </section>

          <fieldset style={{ marginTop: 20, border: "none", padding: 0, display: "flex", flexDirection: "column", gap: 10 }}>
            <legend style={{ fontSize: 12, fontWeight: 600, color: colors.TEXT_MUTED, textTransform: "uppercase", letterSpacing: "0.05em", marginBottom: 4, padding: 0 }}>
              Options
            </legend>
            <OptionToggle
              id="opt-vanilla-terrain"
              checked={vanillaTerrain}
              onChange={setVanillaTerrain}
              disabled={converting}
              label="Fill empty chunks with vanilla Minecraft terrain"
              hint="Default: void — leaves unconverted chunks empty."
            />
            <OptionToggle
              id="opt-full-bright"
              checked={fullBright}
              onChange={setFullBright}
              disabled={converting}
              label="Fully lit caves and interiors"
              hint="Uncheck to relight on load instead — slower first load, physically correct lighting."
            />
          </fieldset>

          {file && (
            <div style={{ marginTop: 24, display: "flex", gap: 12, alignItems: "center", flexWrap: "wrap" }}>
              <div style={{ ...recessedWell({ padding: "8px 14px", borderRadius: 8 }), flex: 1, minWidth: 200, fontSize: 14, color: colors.TEXT_DIM }}>
                <span aria-hidden="true">📄</span>{" "}
                <strong style={{ color: colors.TEXT }}>{file.name}</strong>{" "}
                <span style={{ color: colors.TEXT_MUTED }}>({(file.size / 1024).toFixed(1)} KB)</span>
              </div>
              <button
                onClick={handleConvert}
                disabled={!wasmReady || !fileBytes || converting}
                style={chromeButtonAccent(!wasmReady || !fileBytes || converting, undefined, undefined, { padding: "10px 22px", fontWeight: 700, fontSize: 14 })}
              >
                {converting && <span style={spinnerStyle(14, { marginRight: 8, verticalAlign: "-2px" })} aria-hidden="true" />}
                {converting ? "Converting…" : "Convert"}
              </button>
              {phase === "done" && (
                <button
                  onClick={handleDownload}
                  style={chromeButtonAccent(false, undefined, undefined, { padding: "10px 22px", fontWeight: 700, fontSize: 14 })}
                >
                  ⬇ Download ZIP
                </button>
              )}
            </div>
          )}

          {status && (
            <div
              style={bannerStyle(phase === "error" ? "error" : phase === "done" ? "success" : "info")}
              role={phase === "error" ? "alert" : "status"}
              aria-live={phase === "error" ? "assertive" : "polite"}
            >
              {status}
            </div>
          )}

          {phase === "done" && <InstallInstructions />}

          <div style={{ marginTop: 32 }}>
            <button
              onClick={() => setShowMapping(v => !v)}
              aria-expanded={showMapping}
              aria-controls="block-mapping-editor"
              style={chromeButton(false, { padding: "8px 16px", fontSize: 13 })}
            >
              {showMapping ? "▲ Hide" : "▼ Show"} block mapping editor
            </button>
          </div>
          {showMapping && mapping && (
            <div id="block-mapping-editor" style={{ marginTop: 16 }}>
              <BlockMappingEditor
                mapping={mapping}
                onChange={setMapping}
                migrate={json => wasmRef.current!.migrate_mapping_json(json)}
              />
            </div>
          )}
        </main>
      </div>
    </div>
  );
}

function OptionToggle({ id, checked, onChange, disabled, label, hint }: {
  id: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  label: string;
  hint?: string;
}) {
  return (
    <label
      htmlFor={id}
      style={{
        display: "flex", alignItems: "flex-start", gap: 10,
        cursor: disabled ? "not-allowed" : "pointer",
        opacity: disabled ? 0.6 : 1,
      }}
    >
      <input
        id={id}
        type="checkbox"
        checked={checked}
        onChange={e => onChange(e.target.checked)}
        disabled={disabled}
        style={{ marginTop: 3, width: 16, height: 16, accentColor: ACCENT_HEX, flexShrink: 0 }}
      />
      <span style={{ fontSize: 13, color: colors.TEXT_DIM, lineHeight: 1.5 }}>
        {label}
        {hint && <span style={{ display: "block", color: colors.TEXT_MUTED, fontSize: 12, marginTop: 1 }}>{hint}</span>}
      </span>
    </label>
  );
}

function InstallInstructions() {
  return (
    <div style={{ ...glassPanel({ padding: 20 }), marginTop: 16 }}>
      <div style={{ fontWeight: 700, marginBottom: 10, color: colors.TEXT }}>How to install in Minecraft</div>
      <ol style={{ color: colors.TEXT_DIM, fontSize: 13, paddingLeft: 20, lineHeight: 1.9, margin: 0 }}>
        <li>Extract the ZIP — you'll get <code>level.dat</code> and a <code>region/</code> folder.</li>
        <li>Open your Minecraft saves folder: <code>~/.minecraft/saves/</code></li>
        <li>Create a new folder (e.g. <code>MyEdenWorld</code>) and paste everything inside it.</li>
        <li>Launch Minecraft 1.12.2 → Singleplayer — the world will appear in the list.</li>
      </ol>
    </div>
  );
}

function triggerDownload(blob: Blob, filename: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
}
