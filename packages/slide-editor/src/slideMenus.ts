/**
 * Entries of the slide context menus that open a submenu or have another name there: Layout,
 * Paste Options, and what runs on the selected object.
 */
import type { CommandRegistry } from '@blueoffice/editor';
import type { SlideCommand } from '@blueoffice/platform';
import {
  resolveMenu,
  SLIDE_MENU_OPTIONAL,
  SLIDE_SUBMENUS,
  type MenuEntry,
  type MenuLine,
  type MenuLookup,
  type RibbonItem,
} from '@blueoffice/ui';
import type { ReactNode } from 'react';
import type { SlidePasteChoice } from './pasteOptions';

/** The lines of a ribbon menu as a submenu. */
export function submenuOf(items: readonly RibbonItem[]): MenuLine[] {
  return items.flatMap((i) => [
    ...(i.menuHeading ? [{ heading: i.menuHeading }] : []),
    {
      id: i.id,
      label: i.label,
      enabled: i.enabled !== false,
      ...(i.checked === undefined ? {} : { checked: i.checked }),
      onSelect: i.onSelect,
    },
  ]);
}

export interface SlideMenuExtras {
  /** The name of a submenu (`menu.front`). */
  name: (id: string) => string;
  /** The picture of a button; undefined: there is none of that name. */
  icon?: (name: string) => ReactNode;
  layout: { label: string; items: readonly RibbonItem[] } | null;
  /** Convert to SmartArt: the diagrams the text can become. */
  diagrams?: { label: string; items: readonly RibbonItem[] } | null;
  paste: {
    label: string;
    choices: readonly SlidePasteChoice[];
    name: (c: SlidePasteChoice) => string;
    onPick: (c: SlidePasteChoice) => void;
  };
}

/** `base` with the submenus; an entry without lines is left out, one whose lines cannot
 *  run is greyed. */
export function withSubmenus(base: MenuLookup, x: SlideMenuExtras): MenuLookup {
  return (id) => {
    /** With the picture of its button. */
    const drawn = (e: MenuEntry): MenuEntry => {
      const icon = x.icon?.(e.iconName ?? SUBMENU_ICONS[e.id] ?? e.id);
      return icon ? { ...e, icon } : e;
    };
    if (id === 'slide.layout') {
      if (!x.layout?.items.length) return undefined;
      return drawn(sub(id, x.layout.label, submenuOf(x.layout.items)));
    }
    if (id === 'menu.smartart') {
      if (!x.diagrams?.items.some((i) => i.enabled !== false)) return undefined;
      return drawn(sub(id, x.diagrams.label, submenuOf(x.diagrams.items)));
    }
    if (id === 'edit.pasteOptions') {
      if (!x.paste.choices.length) return undefined;
      return sub(
        id,
        x.paste.label,
        x.paste.choices.map((c) => ({
          id: `${id}.${c}`,
          label: x.paste.name(c),
          onSelect: () => x.paste.onPick(c),
        })),
      );
    }
    const spec = SLIDE_SUBMENUS[id];
    if (spec) {
      const lines = resolveMenu(spec, (k) => {
        const e = base(k);
        return e && drawn(e);
      });
      const enabled = lines.some((l) => 'onSelect' in l && l.enabled !== false);
      return { ...drawn(sub(id, x.name(id), lines)), enabled };
    }
    const e = base(id);
    if (!e || (e.enabled === false && SLIDE_MENU_OPTIONAL.has(id))) return undefined;
    const named = MENU_NAMES[id];
    return drawn(named ? { ...e, label: x.name(named) } : e);
  };
}

const SUBMENU_ICONS: Record<string, string> = {
  'menu.back': 'arrange.back',
  'menu.front': 'arrange.front',
  'menu.group': 'arrange.group',
  'menu.smartart': 'insert.smartart',
  'menu.tableDelete': 'table.deleteTable',
  'menu.tableInsert': 'table.insertRowBelow',
  'menu.tableSelect': 'table.select',
};

const sub = (id: string, label: string, submenu: MenuLine[]): MenuEntry => ({
  id,
  label,
  submenu,
  submenuTestId: `${id}-menu`,
  onSelect: () => undefined,
});

/** Commands whose ribbon button says less than a menu does ("Comment", "Merge"). */
const MENU_NAMES: Record<string, string> = {
  'format.altText': 'picture.altText',
  'format.fontDialog': 'format.fontDialog',
  'format.objectPane': 'shape.formatPane',
  'format.paragraphDialog': 'format.paragraphDialog',
  'format.sizePane': 'picture.sizeDialog',
  'insert.link': 'insert.link',
  'picture.adjust': 'picture.adjust',
  'picture.change': 'picture.change',
  'review.newComment': 'review.newComment',
  'section.add': 'section.add',
  'shape.setDefault': 'shape.setDefault',
  'show.fromCurrent': 'show.fromCurrent',
  'slide.copy': 'slide.copy',
  'slide.cut': 'slide.cut',
  'slide.delete': 'slide.delete',
  'slide.duplicate': 'slide.duplicate',
  'slide.paste': 'slide.paste',
  'table.distributeCols': 'table.distributeColumns',
  'table.distributeRows': 'table.distributeRows',
  'table.merge': 'table.mergeCells',
  'table.split': 'table.splitCell',
};

/** Commands of the menus that are on no tab. */
export function registerMenuCommands<
  S extends { hasSelection: boolean; canEditText?: boolean; oneObject?: boolean },
>(
  reg: CommandRegistry<S>,
  host: {
    run: (cmd: SlideCommand) => void;
    editText: () => void;
    savePicture: () => Promise<void>;
  },
): () => void {
  const off = [
    reg.register({
      id: 'shape.editText',
      isEnabled: (s) => !!s.canEditText,
      run: () => host.editText(),
    }),
    reg.register({
      id: 'shape.savePicture',
      isEnabled: (s) => s.hasSelection,
      run: () => host.savePicture(),
    }),
    reg.register({
      id: 'shape.setDefault',
      isEnabled: (s) => !!s.oneObject,
      run: () => host.run({ cmd: 'setShapeDefault' }),
    }),
  ];
  return () => off.forEach((f) => f());
}
