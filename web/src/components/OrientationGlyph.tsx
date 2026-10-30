import React from "react";
import { glyphSvg, describe, type OrientationEntry } from "../lib/orientationGlyphs";

interface Props {
  entry: OrientationEntry;
  /** Draw the Minecraft 1.12 result (stairs, full block, …) instead of the Eden shape. */
  mc?: boolean;
}

/** Generated isometric glyph + compass rose for one directional Eden block (Stage O.2). */
export const OrientationGlyph: React.FC<Props> = ({ entry, mc }) => {
  const svg = glyphSvg(entry, { mc });
  if (!svg) return null;
  return (
    <figure style={{ margin: 0, display: "inline-block", textAlign: "center" }}>
      <span dangerouslySetInnerHTML={{ __html: svg }} />
      <figcaption style={{ fontSize: 11 }}>{describe(entry)}</figcaption>
    </figure>
  );
};
