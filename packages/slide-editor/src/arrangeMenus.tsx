/** Arrange, Align, Rotate and Group of BlueSlide: the entries of their menus, the same on every tab. */
import type { ReactNode } from 'react';
import { Icon, type RibbonItem } from '@blueoffice/ui';
import { Flyout, type FlyoutEntry, type FlyoutRow } from './flyout';
import type { RibbonContext } from './ribbonTabs';

type P = { d: string; fill?: string };
const BLUE = '#4a86c8';
const GREY = '#7a7f87';
const SOFT = '#c9ced6';

/** A 16 px drawing of filled parts and lines. */
const pic = (parts: P[]) => (
  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
    {parts.map((p) => (
      <path
        key={p.d}
        d={p.d}
        fill={p.fill ?? 'none'}
        stroke={p.fill ? undefined : 'currentColor'}
      />
    ))}
  </svg>
);

const ICONS: Record<string, ReactNode> = {
  'arrange.front': pic([
    { d: 'M1 1h7v7H1zM8 8h7v7H8z', fill: SOFT },
    { d: 'M4 4h8v8H4z', fill: BLUE },
  ]),
  'arrange.back': pic([
    { d: 'M4 4h8v8H4z', fill: BLUE },
    { d: 'M1 1h7v7H1zM8 8h7v7H8z', fill: SOFT },
  ]),
  'arrange.forward': pic([
    { d: 'M6 6h9v9H6z', fill: SOFT },
    { d: 'M1 1h9v9H1z', fill: BLUE },
  ]),
  'arrange.backward': pic([
    { d: 'M1 1h9v9H1z', fill: BLUE },
    { d: 'M6 6h9v9H6z', fill: SOFT },
  ]),
  'arrange.group': pic([{ d: 'M3 3h6v6H3zM7 7h6v6H7z', fill: SOFT }, { d: 'M1.5 1.5h13v13h-13z' }]),
  'arrange.ungroup': pic([
    { d: 'M2 2h6v6H2zM8 8h6v6H8z', fill: SOFT },
    { d: 'M1.5 1.5h7v7h-7zM7.5 7.5h7v7h-7z' },
  ]),
  'arrange.regroup': pic([
    { d: 'M3 6h5v5H3zM8 9h5v5H8z', fill: SOFT },
    { d: 'M3 4a6 4 0 0 1 10 1M13 1.5V5H9.5' },
  ]),
  'arrange.align.left': pic([
    { d: 'M1.5 1v14' },
    { d: 'M3 3h6v4H3z', fill: BLUE },
    { d: 'M3 9h10v4H3z', fill: GREY },
  ]),
  'arrange.align.center': pic([
    { d: 'M8 1v14' },
    { d: 'M5 3h6v4H5z', fill: BLUE },
    { d: 'M3 9h10v4H3z', fill: GREY },
  ]),
  'arrange.align.right': pic([
    { d: 'M14.5 1v14' },
    { d: 'M7 3h6v4H7z', fill: BLUE },
    { d: 'M3 9h10v4H3z', fill: GREY },
  ]),
  'arrange.align.top': pic([
    { d: 'M1 1.5h14' },
    { d: 'M3 3h4v6H3z', fill: BLUE },
    { d: 'M9 3h4v10H9z', fill: GREY },
  ]),
  'arrange.align.middle': pic([
    { d: 'M1 8h14' },
    { d: 'M3 5h4v6H3z', fill: BLUE },
    { d: 'M9 3h4v10H9z', fill: GREY },
  ]),
  'arrange.align.bottom': pic([
    { d: 'M1 14.5h14' },
    { d: 'M3 7h4v6H3z', fill: BLUE },
    { d: 'M9 3h4v10H9z', fill: GREY },
  ]),
  'arrange.distributeH': pic([{ d: 'M1.5 1v14M14.5 1v14' }, { d: 'M5.5 4h5v8h-5z', fill: BLUE }]),
  'arrange.distributeV': pic([{ d: 'M1 1.5h14M1 14.5h14' }, { d: 'M4 5.5h8v5H4z', fill: BLUE }]),
  'arrange.rotate.right': pic([
    { d: 'M2 14h8L2 6z', fill: SOFT },
    { d: 'M6 5a6 6 0 0 1 7 5M10.5 8l2.5 2.5L15.5 8' },
  ]),
  'arrange.rotate.left': pic([
    { d: 'M14 14H6l8-8z', fill: SOFT },
    { d: 'M10 5a6 6 0 0 0-7 5M5.5 8L3 10.5.5 8' },
  ]),
  'arrange.flip.vertical': pic([
    { d: 'M3 7h11L3 1z', fill: BLUE },
    { d: 'M3 9h11L3 15z', fill: SOFT },
  ]),
  'arrange.flip.horizontal': pic([
    { d: 'M7 13V2L1 13z', fill: SOFT },
    { d: 'M9 13V2l6 11z', fill: BLUE },
  ]),
};

function entries(c: RibbonContext, close: () => void) {
  const of = (id: string, label: string, enabled = true): FlyoutRow => {
    const item = c.item(id, label, null);
    return {
      id,
      label,
      icon: ICONS[id],
      enabled: enabled && item.enabled,
      onSelect: () => {
        close();
        item.onSelect();
      },
    };
  };
  return { of, ed: (id: string, key: string) => of(id, c.t(`slideEditor.${key}`)) };
}

export function alignEntries(c: RibbonContext, close: () => void): FlyoutEntry[] {
  const { t, state } = c;
  const { of, ed } = entries(c, close);
  const slide = !!state.alignToSlide || !state.multi;
  return [
    ed('arrange.align.left', 'objLeft'),
    ed('arrange.align.center', 'objCenter'),
    ed('arrange.align.right', 'objRight'),
    'line',
    ed('arrange.align.top', 'objTop'),
    ed('arrange.align.middle', 'objMiddle'),
    ed('arrange.align.bottom', 'objBottom'),
    'line',
    ed('arrange.distributeH', 'distributeH'),
    ed('arrange.distributeV', 'distributeV'),
    'line',
    { ...of('arrange.toSlide', t('slideArrange.toSlide')), checked: slide },
    { ...of('arrange.toObjects', t('slideArrange.toObjects')), checked: !slide },
  ];
}

export function rotateEntries(c: RibbonContext, close: () => void): FlyoutEntry[] {
  const { t } = c;
  const { of } = entries(c, close);
  return [
    of('arrange.rotate.right', t('slideObject.rotateRight')),
    of('arrange.rotate.left', t('slideObject.rotateLeft')),
    of('arrange.flip.vertical', t('slideObject.flipVertical')),
    of('arrange.flip.horizontal', t('slideObject.flipHorizontal')),
    'line',
    of('format.sizePane', t('slideArrange.moreRotation')),
  ];
}

export function groupEntries(c: RibbonContext, close: () => void): FlyoutEntry[] {
  const { of, ed } = entries(c, close);
  return [
    ed('arrange.group', 'group'),
    ed('arrange.ungroup', 'ungroup'),
    of('arrange.regroup', c.t('slideArrange.regroup')),
  ];
}

/** The commands of a menu for the search and the simplified ribbon. */
export function commandsOf(c: RibbonContext, rows: readonly FlyoutEntry[]): RibbonItem[] {
  return rows.flatMap((r) =>
    typeof r === 'object' && 'id' in r && r.onSelect ? [c.item(r.id, r.label, null)] : [],
  );
}

const nothing = () => {};

export function arrangeCommands(c: RibbonContext): RibbonItem[] {
  const { ed } = entries(c, nothing);
  return commandsOf(c, [
    ...orderEntries(ed),
    ...groupEntries(c, nothing),
    ...alignEntries(c, nothing),
    ...rotateEntries(c, nothing),
    ed('view.selectionPane', 'selectionPane'),
  ]);
}

const orderEntries = (ed: (id: string, key: string) => FlyoutRow): FlyoutEntry[] => [
  ed('arrange.front', 'bringToFront'),
  ed('arrange.back', 'sendToBack'),
  ed('arrange.forward', 'bringForward'),
  ed('arrange.backward', 'sendBackward'),
];

/** Arrange ▾ of the Home tab: order, group, then position with menus of their own. */
export function ArrangeMenu({ c, close }: { c: RibbonContext; close: () => void }) {
  const { t, state } = c;
  const { ed } = entries(c, close);
  const align = t('slideEditor.groupAlign');
  const rotate = t('slideObject.rotate');
  return (
    <Flyout
      label={t('slideEditor.arrangeTab')}
      entries={[
        { heading: t('slideArrange.order') },
        ...orderEntries(ed),
        { heading: t('slideArrange.group') },
        ...groupEntries(c, close),
        { heading: t('slideArrange.position') },
        {
          id: 'align',
          label: align,
          icon: <Icon name="doc.align" size={16} />,
          enabled: state.hasSelection,
          content: () => <Flyout label={align} entries={alignEntries(c, close)} />,
        },
        {
          id: 'rotate',
          label: rotate,
          icon: <Icon name="doc.rotate" size={16} />,
          enabled: state.hasSelection && c.item('arrange.rotate.right', '', null).enabled,
          content: () => <Flyout label={rotate} entries={rotateEntries(c, close)} />,
        },
        'line',
        {
          ...ed('view.selectionPane', 'selectionPane'),
          icon: <Icon name="doc.selectionPane" size={16} />,
        },
      ]}
    />
  );
}
