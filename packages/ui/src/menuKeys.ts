/** Letters, search field and paste choices of the context menus of every app. */
import type { ReactNode } from 'react';
import { isEntry, type MenuEntry, type MenuLine, type MenuSearch } from './ContextMenu';
import type { RibbonTab } from './Ribbon';
import { flattenRibbon, searchCommands } from './searchRank';

/** Letters of the entries of a menu, by entry id. */
export type MenuKeys = Readonly<Record<string, string>>;

/**
 * Gives the entries (those of submenus too) their letters. A label without its letter (another
 * language) takes the first letter of its own that no other entry of the menu has.
 */
export function withAccessKeys(lines: readonly MenuLine[], keys: MenuKeys): MenuLine[] {
  const has = (label: string, key: string) =>
    label.toLocaleLowerCase().includes(key.toLocaleLowerCase());
  const taken = new Set<string>();
  for (const l of lines) {
    const key = isEntry(l) ? (l.accessKey ?? keys[l.id]) : undefined;
    if (isEntry(l) && key && (l.tile || has(l.label, key))) taken.add(key.slice(-1).toLowerCase());
  }
  return lines.map((l) => {
    if (!isEntry(l)) return l;
    const submenu = l.submenu && { submenu: withAccessKeys(l.submenu, keys) };
    const wanted = l.accessKey ?? keys[l.id];
    if (!wanted) return { ...l, ...submenu };
    if (l.tile || has(l.label, wanted)) return { ...l, ...submenu, accessKey: wanted };
    // Letters every keyboard types without a second key.
    const own = [...l.label.toLowerCase()].find((c) => /[a-z]/.test(c) && !taken.has(c));
    if (own) taken.add(own);
    return { ...l, ...submenu, accessKey: own };
  });
}

/**
 * "Search the menus" over the commands of the ribbon that can run now. A name that two groups
 * have (Update Table) says which group it is of; one group shows a name once.
 */
export function menuSearch(
  tabs: readonly RibbonTab[],
  labels: { placeholder: string; noResults: string },
  limit = 8,
): MenuSearch {
  return {
    ...labels,
    find: (query) => {
      const usable = flattenRibbon([...tabs]).filter((e) => e.enabled);
      const found = searchCommands(usable, query, usable.length)
        .filter((e, i, all) => all.findIndex((x) => x.label === e.label && x.path === e.path) === i)
        .slice(0, limit);
      return found.map((e): MenuEntry => ({
        id: e.id,
        label: found.some((x) => x !== e && x.label === e.label)
          ? `${e.label} (${e.path.split(' › ').pop()})`
          : e.label,
        shortcut: e.shortcut,
        onSelect: e.onSelect,
      }));
    },
  };
}

export interface PasteWay {
  id: string;
  label: string;
  icon: ReactNode;
  accessKey?: string;
  onSelect: () => void;
  onHover?: (over: boolean) => void;
}

/** Paste Options: a heading and one picture button for each way that fits the clipboard. */
export function pasteOptionLines(
  heading: string,
  icon: ReactNode,
  ways: readonly PasteWay[],
): MenuLine[] {
  if (!ways.length) return [];
  return [
    { heading, icon, testId: 'paste-options' },
    ...ways.map((w): MenuEntry => ({ ...w, tile: true })),
  ];
}
