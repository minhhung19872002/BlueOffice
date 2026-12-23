// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { hasIcon, type RibbonItem, type RibbonTab } from '@blueoffice/ui';
import { describe, expect, it, vi } from 'vitest';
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
    run,
    runFocus: run,
    query: run,
    runCite: run,
    runDesign: run,
    exec,
    onStyleSet: vi.fn(),
    onNoteStep: vi.fn(),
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
      ['Views', 'Immersive', 'Page Movement', 'Show', 'Zoom', 'Window', 'Macros', 'Appearance'],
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
    const html = renderToString(
      <I18nextProvider i18n={i18n}>
        {find(designTab(c), 'design.documentStyleSets').render}
      </I18nextProvider>,
    );
    expect(html.match(/data-document-style-set/g)?.length).toBe(7);
  });
});

describe('Picture Format', () => {
  const panels = { gallery: () => null, crop: () => null };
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
    groups: pictureTabGroups(c, { info, panels, onResize: () => undefined }),
  });
  const withPicture = (picture: object | null) => {
    const r = context();
    Object.assign(r.c.state.edit!.format, { pictureTools: true, picture });
    return r;
  };

  it('has the groups and names of a desktop word processor, all with coloured icons', () => {
    const { c } = withPicture(null);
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

  it('Position is a gallery for an inline picture too', () => {
    const { c } = withPicture(null);
    const i = find(tab(c), 'picture.positionMenu');
    expect(i.enabled).not.toBe(false);
    expect(i.menuContent).toBeTruthy();
    // Without a picture (a shape): the dialog.
    const shape = context().c;
    expect(find(layoutTab(shape, arrangeGroup(shape, 'a', true)), 'picture.position').menu).toBe(
      undefined,
    );
  });
});
