import { useCallback, useEffect, useState } from "react";

export type TabId = "world" | "blocks" | "report" | "help";
const IDS: TabId[] = ["world", "blocks", "report", "help"];
const read = (): TabId => {
  const h = location.hash.slice(1) as TabId;
  return IDS.includes(h) ? h : "world";
};

/** Tab state lives in the URL hash: back/forward move between tabs and a reload keeps the tab. */
export function useHashTab(): [TabId, (t: TabId) => void] {
  const [tab, setTab] = useState<TabId>(read);
  useEffect(() => {
    const on = () => setTab(read());
    window.addEventListener("hashchange", on);
    return () => window.removeEventListener("hashchange", on);
  }, []);
  const go = useCallback((t: TabId) => { if (location.hash.slice(1) !== t) location.hash = t; }, []);
  return [tab, go];
}
