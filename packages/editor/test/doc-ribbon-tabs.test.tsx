// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { hasIcon, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { renderToString } from 'react-dom/server';
import {
  arrangeGroup,
  designTab,
  layoutTab,
  pictureTabGroups,
  referencesTab,
  reviewTab,
  searchOnlyTab,
  viewTab,
  type DocRibbonContext,
} from '../src/docRibbonTabs';
import { createEditorStore } from '../src/store';

const i18n = createI18n('en-US');

afterEach(cleanup);

/** A document of one portrait A4 section, or of what `section` changes. */
function context(section: object = {}) {
  const sent: EditCommand[] = [];
  const exec = vi.fn();
  const run = vi.fn(async (c: EditCommand) => {
    if (c.cmd === 'pageLayout') {
      return {
        pageLayout: { hyphenation: { auto: false, zone: 360, consecutiveLimit: 2, noCaps: true } },
      } as unknown as EditResult;
    }
    sent.push(c);
    return {} as EditResult;
  });
  const t = i18n.t.bind(i18n) as unknown as DocRibbonContext['t'];
  const state = {
    ...createEditorStore('en-US', 'light').getState(),
    doc: { name: 'a.docx' },
    edit: {
      format: {
        section: {
          width: 11906,
          height: 16838,
          marginTop: 1440,
          marginBottom: 1440,
          marginLeft: 1440,
          marginRight: 1440,
          header: 720,
          footer: 720,
          columns: 1,
          columnSpace: 720,
          ...section,
        },
      },
    },
  } as unknown as DocRibbonContext['state'];
  const c: DocRibbonContext = {
    t,
    item: (id, key, icon, size = 'large') => ({
      id,
      label: t(key),
      icon,
      size,
      enabled: true,
      onSelect: () => exec(id),
    }),
    markupEntry: (id, key) => ({
      id,
      label: t(key),
      checked: false,
      enabled: true,
      onSelect: () => exec(id),
    }),
    state,
    canGroup: false,
    run,
    runFocus: run,
    query: run,
    runCite: run,
    runDesign: run,
    exec,
    onStyleSet: vi.fn(),
    onNoteStep: vi.fn(),
    liveCheck: { on: true, toggle: vi.fn() },
    windows: { title: 'a.docx', peers: [{ id: 'p', title: 'b.docx' }], switchTo: exec },
    density: 'normal',
  };
  return { c, sent, exec };
}

const allTabs = (c: DocRibbonContext): RibbonTab[] => [
  designTab(c),
  layoutTab(c, arrangeGroup(c, 'arrange', true)),
  referencesTab(c),
  reviewTab(c),
  viewTab(c),
];
const itemsOf = (tab: RibbonTab): RibbonItem[] => tab.groups.flatMap((g) => g.items);
const find = (tab: RibbonTab, id: string): RibbonItem => {
  const all = itemsOf(tab).flatMap((i) => [i, ...(i.menu ?? [])]);
  const i = all.find((x) => x.id === id);
  if (!i) throw new Error(`no ${id}`);
  return i;
};

describe('Design … View tabs', () => {
  it('order their groups as desktop word processors', () => {
    const { c } = context();
    expect(allTabs(c).map((x) => x.groups.map((g) => g.label))).toEqual([
      ['Document Formatting', 'Page Background'],
      ['Page Setup', 'Paragraph', 'Arrange'],
      [
        'Table of Contents',
        'Footnotes',
        'Citations & Bibliography',
        'Captions',
        'Index',
        'Table of Authorities',
        'Fields',
      ],
      [
        'Proofing',
        'Speech',
        'Accessibility',
        'Language',
        'Comments',
        'Markup',
        'Tracking',
        'Compare',
        'Protect',
        'BlueAI',
      ],
      ['Views', 'Immersive', 'Page Movement', 'Show', 'Zoom', 'Window', 'Macros'],
    ]);
  });

  it('every button has a colour icon and every label a text', () => {
    const { c } = context();
    for (const tab of [...allTabs(c), searchOnlyTab(c)]) {
      for (const i of itemsOf(tab)) {
        for (const x of [i, ...(i.menu ?? [])]) {
          expect(x.label, x.id).not.toMatch(/^[a-z]\w*(\.\w+)+$/i);
          if (x.iconName) expect(hasIcon(x.iconName), `${x.id}: ${x.iconName}`).toBe(true);
        }
        if (!i.render && !i.checkbox && tab.id !== 'more') {
          expect(i.iconName, i.id).toBeTruthy();
        }
      }
    }
  });

  it('commands with no button are still offered by Find a command', () => {
    const { c } = context();
    const ids = itemsOf(searchOnlyTab(c)).map((i) => i.id);
    expect(ids).toEqual(
      expect.arrayContaining([
        'format.phoneticGuide',
        'format.combineChars',
        'format.encloseChars',
      ]),
    );
  });

  it('has each command once per tab', () => {
    const { c } = context();
    for (const tab of allTabs(c)) {
      const ids = itemsOf(tab).map((i) => i.id);
      expect(new Set(ids).size).toBe(ids.length);
    }
  });
});

describe('Layout › Page Setup menus', () => {
  const layout = (c: DocRibbonContext) => layoutTab(c, arrangeGroup(c, 'arrange', true));

  it('margins: the preset of the section is checked, another one is set', () => {
    const { c, sent } = context();
    const tab = layout(c);
    expect(find(tab, 'layout.margins.normal').checked).toBe(true);
    expect(find(tab, 'layout.margins.narrow').checked).toBe(false);
    find(tab, 'layout.margins.moderate').onSelect();
    expect(sent[0]).toMatchObject({
      cmd: 'setPageSetup',
      scope: 'section',
      setup: { width: 11906, marginTop: 1440, marginLeft: 1080, marginRight: 1080 },
    });
  });

  it('margins: the name on one line, the measures under it, a picture beside them', () => {
    const { c } = context();
    const tab = layout(c);
    expect(find(tab, 'layout.margins.normal')).toMatchObject({
      label: 'Normal',
      description: 'Top: 1"\tBottom: 1"\nLeft: 1"\tRight: 1"',
    });
    expect(find(tab, 'layout.margins.mirrored').description).toContain('Inside: 1.25"');
    expect(find(tab, 'layout.margins.wide').picture).toBeTruthy();
    expect(find(tab, 'layout.size.letter')).toMatchObject({
      label: 'Letter',
      description: '8.5" × 11"',
    });
  });

  it('the columns, line numbers and hyphenation in force are checked', () => {
    const now = (section: object) => {
      const tab = layout(context(section).c);
      return ['columns.one', 'columns.two', 'columns.left', 'lineNumbers.none']
        .concat('lineNumbers.newPage', 'hyphenation.none', 'hyphenation.auto')
        .filter((id) => find(tab, `layout.${id}`).checked);
    };
    expect(now({})).toEqual(['columns.one', 'lineNumbers.none', 'hyphenation.none']);
    expect(now({ columns: 2, lineNumbers: 'newPage', autoHyphenation: true })).toEqual([
      'columns.two',
      'lineNumbers.newPage',
      'hyphenation.auto',
    ]);
    expect(now({ columns: 2, columnWidths: [2880, 5760] })[0]).toBe('columns.left');
  });

  it('paper size keeps the orientation', () => {
    const { c, sent } = context({ width: 16838, height: 11906 });
    const tab = layout(c);
    expect(find(tab, 'layout.size.a4').checked).toBe(true);
    find(tab, 'layout.size.a5').onSelect();
    expect(sent[0]).toMatchObject({ setup: { width: 11906, height: 8391 } });
  });

  it('orientation turns the page only when it changes', () => {
    const { c, exec } = context();
    const tab = layout(c);
    expect(find(tab, 'layout.portrait').checked).toBe(true);
    find(tab, 'layout.portrait').onSelect();
    expect(exec).not.toHaveBeenCalled();
    find(tab, 'layout.landscape').onSelect();
    expect(exec).toHaveBeenCalledWith('layout.orientation');
  });

  it('columns, line numbers and hyphenation send their commands', async () => {
    const { c, sent } = context();
    const tab = layout(c);
    find(tab, 'layout.columns.two').onSelect();
    expect(sent[0]).toMatchObject({ cmd: 'setColumns', scope: 'section', columns: { count: 2 } });
    find(tab, 'layout.lineNumbers.newPage').onSelect();
    expect(sent[1]).toMatchObject({ cmd: 'setLineNumbering', numbering: { restart: 'newPage' } });
    find(tab, 'layout.lineNumbers.none').onSelect();
    expect(sent[2]).toMatchObject({ cmd: 'setLineNumbering', numbering: null });
    find(tab, 'layout.hyphenation.auto').onSelect();
    // The zone and the limits of the document stay.
    await vi.waitFor(() =>
      expect(sent[3]).toEqual({
        cmd: 'setHyphenation',
        hyphenation: { auto: true, zone: 360, consecutiveLimit: 2, noCaps: true },
      }),
    );
  });
});

describe('References and View menus', () => {
  it('Add Text sets the heading level, Next Footnote steps', () => {
    const { c, sent } = context();
    const tab = referencesTab(c);
    find(tab, 'references.addText.2').onSelect();
    expect(sent[0]).toEqual({ cmd: 'applyStyle', id: 'Heading2' });
    find(tab, 'references.note.previousEndnote').onSelect();
    expect(c.onNoteStep).toHaveBeenCalledWith('previousEndnote');
  });

  it('Switch Windows lists this document and the others', () => {
    const { c, exec } = context();
    const menu = find(viewTab(c), 'window.switch').menu ?? [];
    expect(menu.map((m) => [m.label, !!m.checked])).toEqual([
      ['1 a.docx', true],
      ['2 b.docx', false],
    ]);
    menu[1]?.onSelect();
    expect(exec).toHaveBeenCalledWith('p');
    // One of the open windows is the current one: a radio item, not a toggle.
    const html = renderToString(<>{find(viewTab(c), 'window.switch').menuContent?.(() => {})}</>);
    expect(html.match(/role="menuitemradio" aria-checked="true"/g)?.length).toBe(1);
    expect(html.match(/role="menuitemradio" aria-checked="false"/g)?.length).toBe(1);
  });

  it('the style-set gallery remembers the picked set', () => {
    const { c } = context();
    const { container } = render(
      <I18nextProvider i18n={i18n}>
        {find(designTab(c), 'design.documentStyleSets').render}
      </I18nextProvider>,
    );
    expect(container.innerHTML.match(/data-document-style-set/g)?.length).toBe(7);
  });
});

describe('Picture Format', () => {
  const panels = { gallery: () => null, crop: () => null, recolor: () => null };
  const info = {
    fx: {},
    shape: 'rect',
    pixelWidth: 10,
    pixelHeight: 10,
    bytes: 1,
    ppi: 96,
    svg: false,
    width: 72,
    height: 36,
  };
  const tab = (c: DocRibbonContext): RibbonTab => ({
    id: 'pictureFormat',
    label: '',
    groups: pictureTabGroups(c, {
      info,
      panels,
      artistic: async () => null,
      onResize: () => undefined,
      preview: () => undefined,
    }),
  });
  const withPicture = (floating: boolean, more: object = {}) => {
    const r = context();
    const drawing = { width: 72, height: 36, rotation: 0, floating };
    Object.assign(r.c.state.edit!.format, { pictureTools: true, drawing, ...more });
    return r;
  };

  it('has the groups and names of a desktop word processor, all with coloured icons', () => {
    const { c } = withPicture(false);
    const groups = tab(c).groups;
    expect(groups.map((g) => g.label)).toEqual([
      'Adjust',
      'Picture Styles',
      'Accessibility',
      'Arrange',
      'Size',
    ]);
    expect(groups[0]?.items.map((i) => i.label)).toEqual([
      'Remove Background',
      'Corrections',
      'Color',
      'Artistic Effects',
      'Transparency',
      'Compress Pictures',
      'Change Picture',
      'Reset Picture',
    ]);
    for (const i of itemsOf(tab(c))) {
      if (!i.render) expect(hasIcon(i.iconName ?? ''), i.id).toBe(true);
    }
  });

  it('Position is a gallery for an inline picture and for a shape, grey without an object', () => {
    const arrange = (c: DocRibbonContext, id: string) =>
      find(layoutTab(c, arrangeGroup(c, 'a', true)), id);
    const shape = withPicture(true, { pictureTools: false, shapeTools: true }).c;
    for (const c of [withPicture(false).c, shape]) {
      const i = arrange(c, 'picture.positionMenu');
      expect(i.enabled).toBe(true);
      expect(i.menuContent).toBeTruthy();
    }
    expect(arrange(context().c, 'picture.positionMenu').enabled).toBe(false);
  });

  it('Align opens without an object, for the grid of the view', () => {
    const none = arrangeGroup(context().c, 'a', true);
    const align = none.items.find((i) => i.id === 'picture.alignMenu')!;
    expect(align.enabled).toBe(true);
    expect(align.menu?.slice(-2).map((m) => m.id)).toEqual(['view.gridlines', 'view.gridSettings']);
  });

  it('Group opens for picked objects or a group, which cannot be turned', () => {
    const find2 = (c: DocRibbonContext, id: string) =>
      arrangeGroup(c, 'a', true).items.find((i) => i.id === id)!;
    const one = withPicture(true, { pictureTools: false, shapeTools: true }).c;
    expect(find2(one, 'arrange.groupMenu').enabled).toBe(false);
    expect(find2({ ...one, canGroup: true }, 'arrange.groupMenu').enabled).toBe(true);
    const group = withPicture(true, { pictureTools: false, groupTools: true }).c;
    expect(find2(group, 'arrange.groupMenu').enabled).toBe(true);
    expect(find2(group, 'picture.rotateMenu').enabled).toBe(false);
  });

  it('Picture Styles and Size have corner buttons', () => {
    const { c, exec } = withPicture(false);
    const corners = tab(c).groups.flatMap((g) => (g.launcher ? [g.launcher] : []));
    expect(corners.map((l) => l.id)).toEqual(['picture.adjust', 'picture.sizeDialog']);
    corners[1]?.onSelect();
    expect(exec).toHaveBeenCalledWith('picture.sizeDialog');
  });
});
