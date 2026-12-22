import type { MenuBarLayout } from "./config";

export const statusKeys = ["widgets","taskView","overflow","tray","input","accessories","mouse","headset","keyboard","power","display","sound","network","bluetooth","search","camera","microphone","center","clock","notifications"];
export const centerKeys = ["wifi","media","bluetooth","nearby","airplane","projection","display","sound","focus","audio","power","accessories","accessibility","privacy","capture","record","calendar","input"];

export function defaultLayout(): MenuBarLayout {
  return {
    order: [...statusKeys], hidden: [], shown: [], center: [...centerKeys], centerHidden: [],
    height: 28, labels: true, percent: true, combined: false, batteryPercent: null,
    animations: true, opacity: null, blur: 100, lunar: false, world: false,
  };
}

export function layoutFrom(saved?: Partial<MenuBarLayout>): MenuBarLayout {
  const all = defaultLayout();
  const normalized = (order: string[] | undefined, keys: string[]) =>
    [...new Set([...(order ?? []).filter((id) => keys.includes(id)), ...keys])];
  return { ...all, ...saved, order: normalized(saved?.order, statusKeys), center: normalized(saved?.center, centerKeys) };
}

/** The indices in the editor refer to rows that are currently relevant.
 * Keep individual device positions while the combined option is enabled. */
export function moveItem(order: string[], id: string, target: string): string[] {
  const from = order.indexOf(id), to = order.indexOf(target);
  if (from < 0 || to < 0 || from === to) return order;
  const next = order.slice();
  next.splice(from, 1);
  next.splice(to, 0, id);
  return next;
}

export function visibility(layout: MenuBarLayout, id: string, value: "on" | "off" | "auto", center: boolean): MenuBarLayout {
  const mark = (items: string[], add: boolean) => add
    ? [...new Set([...items, id])]
    : items.filter((name) => name !== id);
  if (center) return { ...layout, centerHidden: mark(layout.centerHidden, value === "off") };
  return { ...layout, hidden: mark(layout.hidden, value === "off"), shown: mark(layout.shown, value === "on") };
}
