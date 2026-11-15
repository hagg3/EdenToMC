/** Hand-kept "What's new" list for the landing page (newest first). */
export type NewsItem = { date: string; text: string; href?: string };
export const NEWS: NewsItem[] = [
  { date: "15 Nov", text: "New look, tabbed workspace around the map." },
  { date: "30 Oct", text: "Door facing and the 1.12 block registry." },
  { date: "22 Aug", text: "256z worlds, region export to OBJ, VMF, JSON and VOX." },
];
