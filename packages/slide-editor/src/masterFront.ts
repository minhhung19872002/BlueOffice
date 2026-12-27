import { useState } from 'react';
import type { RibbonTab } from '@blueoffice/ui';

/** Tabs without use in a master view: they design or show the slides, not their masters. */
const NOT_ON_MASTERS = ['design', 'slideShow', 'record'];
/** Handout and notes pages have no transitions and no effects either. */
const NOT_ON_PAGES = [...NOT_ON_MASTERS, 'transitions', 'animations'];
/** What the slide master tab takes over from the Design tab, which is away. */
const THEME_ITEMS = [
  'design.themes',
  'design.colorsMenu',
  'design.fontsMenu',
  'design.effectsMenu',
];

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
  const theme = THEME_ITEMS.flatMap((id) => {
    const found = design.find((i) => i.id === id);
    // A menu button here: the gallery in the ribbon would take the place of the master commands.
    return found ? [{ ...found, render: undefined, menuOnly: true }] : [];
  });
  return tabs
    .filter((t) => !away.includes(t.id))
    .map((t) => {
      if (t.id !== 'slideMaster' || theme.length === 0) return t;
      const at = t.groups.findIndex((g) => g.id === 'masterBackground');
      const groups = [...t.groups];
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
 * view opens; closing the view from that tab goes back to the tab that was open before.
 */
export function useMasterTabInFront(
  /** Id of the tab of the open master view, null in the other views. */
  master: string | null,
  tab: string,
  setTab: (id: string) => void,
): void {
  const [seen, setSeen] = useState<{ master: string | null; back: string }>({
    master: null,
    back: tab,
  });
  if (seen.master === master) return;
  setSeen({ master, back: seen.master === null ? tab : seen.back });
  if (master !== null) setTab(master);
  else if (tab === seen.master) setTab(seen.back);
}
