import React, { useEffect, useId, useRef, useState } from "react";
import { ICONS, type IconName } from "./icons";

const cx = (...a: (string | false | undefined | null)[]) => a.filter(Boolean).join(" ");

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d={ICONS[name]} />
    </svg>
  );
}

// ── Button ──────────────────────────────────────────────────────────────────
type ButtonProps = Omit<React.ButtonHTMLAttributes<HTMLButtonElement>, "className"> & {
  tone?: "default" | "go" | "danger";
  size?: "sm" | "md" | "big";
  pressed?: boolean;
  icon?: IconName;
};
export function Button({ tone = "default", size = "sm", pressed, icon, children, ...rest }: ButtonProps) {
  if (!children && !rest["aria-label"]) console.warn("Icon-only Button needs aria-label");
  return (
    <button
      type="button"
      {...rest}
      aria-pressed={pressed}
      className={cx("btn", tone !== "default" && `btn--${tone}`, size !== "sm" && `btn--${size}`, !children && "btn--icon")}
    >
      {icon && <Icon name={icon} />}
      {children}
    </button>
  );
}

// ── TabRail / Segmented (roving tabindex, arrows, Home/End) ─────────────────
export type TabItem = { id: string; label: string; icon?: IconName; badge?: string | number; disabled?: boolean };
function RovingRail({ items, value, onChange, role, className, label }: {
  items: TabItem[]; value: string; onChange: (id: string) => void;
  role: "tablist" | "radiogroup"; className: string; label: string;
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const enabled = items.map((t, i) => (t.disabled ? -1 : i)).filter(i => i >= 0);
  const onKey = (e: React.KeyboardEvent, i: number) => {
    const pos = enabled.indexOf(i);
    let next = -1;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") next = enabled[(pos + 1) % enabled.length];
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") next = enabled[(pos - 1 + enabled.length) % enabled.length];
    else if (e.key === "Home") next = enabled[0];
    else if (e.key === "End") next = enabled[enabled.length - 1];
    if (next < 0) return;
    e.preventDefault();
    refs.current[next]?.focus();
    onChange(items[next].id);
  };
  const itemRole = role === "tablist" ? "tab" : "radio";
  return (
    <div role={role} aria-label={label} className={className}>
      {items.map((t, i) => {
        const sel = t.id === value;
        return (
          <button
            key={t.id}
            ref={el => (refs.current[i] = el)}
            type="button"
            role={itemRole}
            {...(role === "tablist" ? { "aria-selected": sel } : { "aria-checked": sel, "aria-pressed": sel })}
            tabIndex={sel ? 0 : -1}
            disabled={t.disabled}
            className="btn"
            onClick={() => onChange(t.id)}
            onKeyDown={e => onKey(e, i)}
          >
            {t.icon && <Icon name={t.icon} />}
            {t.label}
            {t.badge !== undefined && <span className="badge">{t.badge}</span>}
          </button>
        );
      })}
    </div>
  );
}
export const TabRail = (p: { items: TabItem[]; value: string; onChange: (id: string) => void; label: string }) =>
  <RovingRail {...p} role="tablist" className="tabs" />;
export const Segmented = (p: { items: TabItem[]; value: string; onChange: (id: string) => void; label: string }) =>
  <RovingRail {...p} role="radiogroup" className="seg" />;

// ── Surfaces ────────────────────────────────────────────────────────────────
export const Box = ({ title, children }: { title?: string; children: React.ReactNode }) => (
  <section className="box">{title && <h3 className="box__t">{title}</h3>}{children}</section>
);
export const Panel = ({ children }: { children: React.ReactNode }) => <div className="panel">{children}</div>;
export const Well = ({ dark, pressed, children }: { dark?: boolean; pressed?: boolean; children?: React.ReactNode }) => (
  <div className={cx("well", dark && "well--dark eden-dark", pressed && "well--pressed")}>{children}</div>
);

// ── Fields ──────────────────────────────────────────────────────────────────
type FieldProps = Omit<React.InputHTMLAttributes<HTMLInputElement>, "className"> & { label?: string; invalid?: boolean };
export function Field({ label, invalid, ...rest }: FieldProps) {
  const id = useId();
  return (
    <div>
      {label && <label className="label" htmlFor={id}>{label}</label>}
      <input id={id} className="field" aria-invalid={invalid || undefined} {...rest} />
    </div>
  );
}
export function NumberField({ label, ...rest }: Omit<FieldProps, "type">) {
  const id = useId();
  return (
    <div>
      {label && <label className="label" htmlFor={id}>{label}</label>}
      <input id={id} type="number" className="field num" {...rest} />
    </div>
  );
}
export function Select({ label, children, ...rest }: Omit<React.SelectHTMLAttributes<HTMLSelectElement>, "className"> & { label?: string }) {
  const id = useId();
  return (
    <div>
      {label && <label className="label" htmlFor={id}>{label}</label>}
      <select id={id} className="select" {...rest}>{children}</select>
    </div>
  );
}
type BoolProps = Omit<React.InputHTMLAttributes<HTMLInputElement>, "className" | "type"> & { label: string };
export const Checkbox = ({ label, ...rest }: BoolProps) =>
  <label className="check"><input type="checkbox" {...rest} />{label}</label>;
export const Radio = ({ label, ...rest }: BoolProps) =>
  <label className="radio"><input type="radio" {...rest} />{label}</label>;
export const Toggle = ({ label, ...rest }: BoolProps) => (
  <label className="check">
    <span className="toggle">
      <input type="checkbox" role="switch" {...rest} />
      <span className="toggle__half toggle__half--on">On</span>
      <span className="toggle__half toggle__half--off">Off</span>
    </span>
    {label}
  </label>
);

export const Slider = (p: Omit<React.InputHTMLAttributes<HTMLInputElement>, "className" | "type">) =>
  <input type="range" className="slider" {...p} />;

export function RangeSlider({ min, max, lo, hi, onChange, onCommit, label, disabled }: {
  min: number; max: number; lo: number; hi: number; onChange: (lo: number, hi: number) => void;
  /** Fires on pointer release / key release, for consumers where each change is costly. */
  onCommit?: (lo: number, hi: number) => void; label: string; disabled?: boolean;
}) {
  return (
    <div className="range" role="group" aria-label={label}
      onPointerUp={onCommit && (() => onCommit(lo, hi))} onKeyUp={onCommit && (() => onCommit(lo, hi))}>
      <input type="range" className="slider" min={min} max={max} value={lo} disabled={disabled} aria-label={`${label} minimum`}
        onChange={e => onChange(Math.min(+e.target.value, hi), hi)} />
      <input type="range" className="slider" min={min} max={max} value={hi} disabled={disabled} aria-label={`${label} maximum`}
        onChange={e => onChange(lo, Math.max(+e.target.value, lo))} />
    </div>
  );
}

// ── Table ───────────────────────────────────────────────────────────────────
export type Column<T> = { key: string; header: string; render: (row: T) => React.ReactNode; num?: boolean; sort?: "ascending" | "descending" };
export function Table<T>({ columns, rows, rowKey, selected, onSelect, label }: {
  columns: Column<T>[]; rows: T[]; rowKey: (r: T) => string; selected?: string; onSelect?: (key: string) => void; label: string;
}) {
  return (
    <div className="table-wrap">
      <table className="table" aria-label={label}>
        <thead>
          <tr>{columns.map(c => <th key={c.key} className={c.num ? "num" : undefined} aria-sort={c.sort}>{c.header}</th>)}</tr>
        </thead>
        <tbody>
          {rows.map(r => {
            const k = rowKey(r);
            return (
              <tr key={k} aria-selected={onSelect ? k === selected : undefined} onClick={onSelect && (() => onSelect(k))}>
                {columns.map(c => <td key={c.key} className={c.num ? "num" : undefined}>{c.render(r)}</td>)}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

export function Disclosure({ title, defaultOpen, children }: { title: string; defaultOpen?: boolean; children: React.ReactNode }) {
  const [open, setOpen] = useState(!!defaultOpen);
  const id = useId();
  return (
    <div>
      <button type="button" className="disclosure" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <Icon name={open ? "chevron-down" : "chevron-right"} />{title}
      </button>
      {open && <div id={id}>{children}</div>}
    </div>
  );
}

// ── Popover / Dialog ────────────────────────────────────────────────────────
function useDismiss(ref: React.RefObject<HTMLElement>, onClose: () => void) {
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const el = ref.current;
    el?.querySelector<HTMLElement>("button, input, select, [tabindex]")?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { onClose(); return; }
      if (e.key !== "Tab" || !el) return;
      const f = [...el.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), select, [tabindex='0']")];
      if (!f.length) return;
      const first = f[0], last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    };
    const down = (e: MouseEvent) => { if (el && !el.contains(e.target as Node)) onClose(); };
    document.addEventListener("keydown", key);
    document.addEventListener("mousedown", down);
    return () => { document.removeEventListener("keydown", key); document.removeEventListener("mousedown", down); prev?.focus(); };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
}
/** Rendered inside a `position: relative` wrapper; sits just below it. */
export function Popover({ onClose, label, children }: { onClose: () => void; label: string; children: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(ref, onClose);
  return <div ref={ref} className="popover" role="dialog" aria-label={label} style={{ top: "100%", left: 0, marginTop: 4 }}>{children}</div>;
}
export function Dialog({ title, onClose, children, buttons }: { title: string; onClose: () => void; children: React.ReactNode; buttons: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(ref, onClose);
  return (
    <>
      <div className="scrim" />
      <div ref={ref} className="dialog" role="alertdialog" aria-label={title}>
        <h2 className="dialog__title">{title}</h2>
        {children}
        <div className="dialog__btns">{buttons}</div>
      </div>
    </>
  );
}

// ── Feedback ────────────────────────────────────────────────────────────────
export const Banner = ({ tone = "info", children }: { tone?: "info" | "ok" | "error"; children: React.ReactNode }) => (
  <div className={cx("banner", tone !== "info" && `banner--${tone}`)} role={tone === "error" ? "alert" : "status"}>{children}</div>
);
export function Progress({ value, max = 1, label }: { value?: number; max?: number; label: string }) {
  const indet = value === undefined;
  return (
    <div className={cx("progress", indet && "progress--indeterminate")} role="progressbar" aria-label={label}
      aria-valuemin={0} aria-valuemax={max} aria-valuenow={indet ? undefined : value}>
      <div className="progress__fill" style={indet ? undefined : { width: `${Math.min(100, (value / max) * 100)}%` }} />
    </div>
  );
}
export const Badge = ({ children }: { children: React.ReactNode }) => <span className="badge">{children}</span>;
export const Chip = ({ children, onRemove }: { children: React.ReactNode; onRemove: () => void }) => (
  <span className="chip">{children}<Button icon="x" aria-label="Remove" onClick={onRemove} /></span>
);
export function Swatch({ color, size = "md", title }: { color?: string; size?: "sm" | "md" | "lg"; title?: string }) {
  return (
    <span className={cx("swatch", size !== "md" && `swatch--${size}`)} title={title} role={title ? "img" : undefined} aria-label={title}>
      {color && <i style={{ background: color }} />}
    </span>
  );
}
export const Kbd = ({ children }: { children: React.ReactNode }) => <kbd>{children}</kbd>;
