// Base Design System — "Dark Glass Chrome" — React/TS style recipes.
// Sourced from ~/design-system-veX-older/tokens.tsx; accent rethemed to
// Eden/Minecraft grass green for this project. See tokens.css for the
// class-based globals (scrollbars, focus ring, spinner keyframe) these
// recipes pair with.
import type { CSSProperties, MouseEvent } from "react";

export const ACCENT_RGB = "74,222,128";
export const ACCENT_HEX = "#4ade80";
export const DANGER_RGB = "248,113,113";
export const DANGER_HEX = "#f87171";

const PANEL_TOP = "rgb(30,32,27)";
const PANEL_BOTTOM = "rgb(19,21,17)";
const TEXT = "#ebe9e7";
const TEXT_DIM = "#dad6d2";
const TEXT_MUTED = "#9a9690";
const BUTTON_TOP = "rgb(40,54,46)";
const BUTTON_BOTTOM = "rgb(22,32,26)";

export const colors = { TEXT, TEXT_DIM, TEXT_MUTED, PANEL_TOP, PANEL_BOTTOM };

export const glassBackdrop: CSSProperties = {
  position: "fixed", inset: 0, zIndex: 1000,
  background: "rgba(7,10,8,0.6)",
  backdropFilter: "blur(2px)", WebkitBackdropFilter: "blur(2px)",
  display: "flex", alignItems: "center", justifyContent: "center",
};

export function glassPanel(extra?: CSSProperties): CSSProperties {
  return {
    background: `linear-gradient(180deg, ${PANEL_TOP} 0%, ${PANEL_BOTTOM} 100%)`,
    boxShadow: "inset 0 1px 0 rgba(255,255,255,.06), inset 0 0 30px rgba(0,0,0,.35), 0 20px 50px rgba(0,0,0,.5)",
    borderRadius: 8,
    ...extra,
  };
}

export function chromeButton(disabled = false, extra?: CSSProperties): CSSProperties {
  return {
    background: `linear-gradient(180deg, ${BUTTON_TOP} 0%, ${BUTTON_BOTTOM} 100%)`,
    border: "none",
    boxShadow: "inset 0 0 0 1px rgba(0,0,0,.5), 0 .5px .5px rgba(255,255,255,.15)",
    color: TEXT_DIM, borderRadius: 8,
    cursor: disabled ? "not-allowed" : "pointer",
    opacity: disabled ? 0.5 : 1,
    outline: "none",
    transition: "filter 150ms ease",
    ...extra,
  };
}

export function chromeButtonAccent(disabled = false, rgb: string = ACCENT_RGB, accent: string = ACCENT_HEX, extra?: CSSProperties): CSSProperties {
  return {
    background: `linear-gradient(180deg, rgba(${rgb},0.32) 0%, rgba(${rgb},0.10) 100%)`,
    border: "none",
    boxShadow: `inset 0 0 0 1px ${accent}, 0 .5px .5px rgba(255,255,255,.2)`,
    color: TEXT, borderRadius: 8,
    cursor: disabled ? "not-allowed" : "pointer",
    opacity: disabled ? 0.5 : 1,
    outline: "none",
    transition: "filter 150ms ease",
    ...extra,
  };
}

/**
 * Accent hairline overlay for a `chromeButton`. Chrome buttons set
 * `border: none` and draw their outline as an inset box-shadow, so a
 * `borderColor` override spread over one is inert. Spread this instead.
 */
export function accentRing(accent: string = ACCENT_HEX, extra?: CSSProperties): CSSProperties {
  return {
    boxShadow: `inset 0 0 0 1px ${accent}, 0 .5px .5px rgba(255,255,255,.2)`,
    ...extra,
  };
}

export function recessedWell(extra?: CSSProperties): CSSProperties {
  return {
    background: "rgba(0,0,0,0.35)", border: "none",
    boxShadow: "inset 0 0 0 1px rgba(0,0,0,.4), inset 0 2px 3px rgba(0,0,0,.35)",
    color: TEXT, borderRadius: 6,
    ...extra,
  };
}

export const glassMenuPanel: CSSProperties = {
  background: "linear-gradient(180deg, rgba(30,32,27,.95) 0%, rgba(17,19,16,.95) 100%)",
  backdropFilter: "blur(12px)", WebkitBackdropFilter: "blur(12px)",
  border: "1px solid rgba(255,255,255,.12)",
  borderRadius: 8,
  boxShadow: "0 10px 28px rgba(0,0,0,0.75), inset 0 1px 0 rgba(255,255,255,.06)",
};

export function menuHoverOn(e: MouseEvent<HTMLElement>) { e.currentTarget.style.background = `rgba(${ACCENT_RGB},0.18)`; }
export function menuHoverOff(e: MouseEvent<HTMLElement>) { e.currentTarget.style.background = ""; }

/** Shared accent-tinted loading spinner style — pairs with the `chrome-spin`
 * keyframe in tokens.css. */
export function spinnerStyle(size = 20, extra?: CSSProperties): CSSProperties {
  return {
    width: size, height: size,
    border: "2px solid rgba(255,255,255,0.08)",
    borderTopColor: ACCENT_HEX,
    borderRadius: "50%",
    animation: "chrome-spin 0.7s linear infinite",
    flexShrink: 0,
    ...extra,
  };
}

/** Status banner — info/success/error variants sharing the recessed-well vocabulary. */
export function bannerStyle(kind: "info" | "success" | "error"): CSSProperties {
  const rgb = kind === "error" ? DANGER_RGB : ACCENT_RGB;
  const hex = kind === "error" ? DANGER_HEX : ACCENT_HEX;
  return {
    marginTop: 16,
    padding: "12px 16px",
    borderRadius: 8,
    background: `rgba(${rgb}, ${kind === "info" ? 0.08 : 0.12})`,
    boxShadow: `inset 0 0 0 1px rgba(${rgb}, 0.35)`,
    color: kind === "info" ? TEXT_DIM : hex,
    fontSize: 13,
    lineHeight: 1.5,
  };
}
