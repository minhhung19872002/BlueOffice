import { useState } from 'react';
import type { RibbonItem, RibbonTab } from '@blueoffice/ui';

/** Tabs without use in a master view: they design or show the slides, not their masters. */
const NOT_ON_MASTERS = ['design', 'slideShow', 'record'];
/** Handout and notes pages have no transitions and no effects either. */
const NOT_ON_PAGES = [...NOT_ON_MASTERS, 'transitions', 'animations'];
/** What the slide master tab takes over from the Design tab, which is away: a group of its own … */
const THEME = 'design.themes';
/** … and the first column of the background group. */
const THEME_PARTS = ['design.colorsMenu', 'design.fontsMenu', 'design.effectsMenu'];

/**
 * The ribbon of a master view: the tabs that only work on slides are away, and the theme of the
 * slide master is changed on its own tab.
 */
export function tabsOfMaster(
  tabs: RibbonTab[],
  /** Id of the tab of the open master view, null in the other views. */
  master: string | null,
  /** Name of the group with the theme. */
  themeLabel: string,
): RibbonTab[] {
  if (master === null) return tabs;
  const away = master === 'slideMaster' ? NOT_ON_MASTERS : NOT_ON_PAGES;
  const design = tabs.find((t) => t.id === 'design')?.groups.flatMap((g) => g.items) ?? [];
  const found = design.find((i) => i.id === THEME);
  // A menu button here: the gallery in the ribbon would take the place of the master commands.
  const theme: RibbonItem[] = found
    ? [
        {
          ...found,
          render: undefined,
          menuOnly: true,
          iconName: found.iconName ?? 'slide.themes',
        },
      ]
    : [];
  const parts = THEME_PARTS.flatMap((id) => design.filter((i) => i.id === id)).map(
    (i): RibbonItem => ({ ...i, size: 'small', labelled: true }),
  );
  return tabs
    .filter((t) => !away.includes(t.id))
    .map((t) => {
      if (t.id !== 'slideMaster') return t;
      const at = t.groups.findIndex((g) => g.id === 'masterBackground');
      const groups = t.groups.map((g) =>
        g.id === 'masterBackground' ? { ...g, items: [...parts, ...g.items] } : g,
      );
      if (theme.length === 0) return { ...t, groups };
      groups.splice(at < 0 ? groups.length : at, 0, {
        id: 'masterTheme',
        label: themeLabel,
        items: theme,
      });
      return { ...t, groups };
    });
}

/**
 * The ribbon tab of a master view (slide, handout or notes master) comes to the front when the
 * view opens; closing the view from that tab goes to Home, as in the reference (seen 2026-12-27).
 */
export function useMasterTabInFront(
  /** Id of the tab of the open master view, null in the other views. */
  master: string | null,
  tab: string,
  setTab: (id: string) => void,
): void {
  const [seen, setSeen] = useState<string | null>(null);
  if (seen === master) return;
  setSeen(master);
  if (master !== null) setTab(master);
  else if (tab === seen) setTab('home');
}
