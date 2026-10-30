import React, { useRef, useState } from "react";
import { ACCENT_HEX, colors, recessedWell } from "../styles/designSystem";

interface Props {
  onFile: (file: File) => void;
  disabled?: boolean;
}

export function DropZone({ onFile, disabled }: Props) {
  const [dragging, setDragging] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  const open = () => !disabled && inputRef.current?.click();

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setDragging(false);
    if (disabled) return;
    const file = e.dataTransfer.files[0];
    if (file) onFile(file);
  };

  return (
    <div
      role="button"
      tabIndex={disabled ? -1 : 0}
      aria-disabled={disabled}
      aria-label="Drop your .eden file here, or press Enter to browse for a file"
      onClick={open}
      onKeyDown={e => {
        if (e.key === "Enter" || e.key === " ") { e.preventDefault(); open(); }
      }}
      onDragOver={e => { e.preventDefault(); if (!disabled) setDragging(true); }}
      onDragLeave={() => setDragging(false)}
      onDrop={handleDrop}
      style={{
        ...recessedWell({
          borderRadius: 12,
          padding: "48px 32px",
          textAlign: "center",
          cursor: disabled ? "not-allowed" : "pointer",
          opacity: disabled ? 0.5 : 1,
          transition: "box-shadow 150ms ease, background 150ms ease",
        }),
        boxShadow: dragging
          ? `inset 0 0 0 2px ${ACCENT_HEX}, inset 0 2px 3px rgba(0,0,0,.35)`
          : "inset 0 0 0 1px rgba(0,0,0,.4), inset 0 2px 3px rgba(0,0,0,.35)",
        background: dragging ? "rgba(74,222,128,0.08)" : "rgba(0,0,0,0.35)",
      }}
    >
      <div style={{ fontSize: 40, marginBottom: 12 }} aria-hidden="true">📂</div>
      <div style={{ fontSize: 18, fontWeight: 600, color: colors.TEXT }}>
        Drop your <code>.eden</code> or zipped <code>.eden</code> here
      </div>
      <div style={{ fontSize: 14, color: colors.TEXT_MUTED, marginTop: 8 }}>
        or click to browse
      </div>
      <input
        ref={inputRef}
        type="file"
        accept=".eden,.zip,.gz"
        aria-hidden="true"
        tabIndex={-1}
        style={{ display: "none" }}
        onChange={e => { const f = e.target.files?.[0]; if (f) onFile(f); }}
      />
    </div>
  );
}
