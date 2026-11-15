import React, { useRef, useState } from "react";
import { Button } from "../ui";

interface Props {
  onFile: (file: File) => void;
  disabled?: boolean;
  /** Banners (errors, status) render inside the well, under the button. */
  children?: React.ReactNode;
}

export function DropZone({ onFile, disabled, children }: Props) {
  const [over, setOver] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const pick = (f?: File) => { if (f && !disabled) onFile(f); };
  return (
    <div
      className={`well dropwell${over ? " dropwell--over" : ""}${disabled ? " dropwell--off" : ""}`}
      onDragOver={e => { e.preventDefault(); if (!disabled) setOver(true); }}
      onDragLeave={() => setOver(false)}
      onDrop={e => { e.preventDefault(); setOver(false); pick(e.dataTransfer.files[0]); }}
    >
      <p className="dropwell__lead">Drop a <code>.eden</code>, <code>.zip</code> or <code>.gz</code> world here</p>
      <Button tone="go" size="big" icon="upload" disabled={disabled} onClick={() => inputRef.current?.click()}>
        Choose world…
      </Button>
      <p>From Eden or Eden CE. Zipped worlds welcome.</p>
      <input ref={inputRef} type="file" accept=".eden,.zip,.gz" hidden
        onChange={e => { pick(e.target.files?.[0]); e.target.value = ""; }} />
      {children}
    </div>
  );
}
