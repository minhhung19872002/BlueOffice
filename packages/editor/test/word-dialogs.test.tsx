// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult, FormatState, TableState } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { fontCommands, FontDialog, fontForm } from '../src/FontDialog';
import { loadPageDefaults, savePageDefaults } from '../src/pageDefaults';
import { PageSetupDialog } from '../src/PageSetupDialog';
import { ParagraphBordersDialog, settingLines } from '../src/ParagraphBordersDialog';
import { ParagraphDialog } from '../src/ParagraphDialog';
import {
  insertTableCommands,
  InsertTableDialog,
  tableCommands,
  TablePropertiesDialog,
} from '../src/TableDialogs';

afterEach(() => {
  cleanup();
  localStorage.clear();
});

const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);
const input = (id: string) => screen.getByTestId<HTMLInputElement>(id);
const type = (id: string, value: string) =>
  fireEvent.change(screen.getByTestId(id), { target: { value } });

function engine(format: Partial<FormatState> = {}, extra: Partial<EditResult> = {}) {
  const sent: EditCommand[] = [];
  const run = vi.fn(async (c: EditCommand) => {
    if (c.cmd === 'state') return { format } as unknown as EditResult;
    if (c.cmd === 'pageLayout' || c.cmd === 'design' || c.cmd === 'revealFormatting')
      return extra as EditResult;
    sent.push(c);
    return {} as EditResult;
  });
  return { run, sent };
}

const TABLE = {
  rows: 2,
  cols: 2,
  row: 0,
  col: 0,
  headerRow: false,
  align: 'Left',
  widthPct: null,
  width: 0,
  wrap: false,
  fixedLayout: false,
  cellHAlign: 'Left',
  rowHeight: 0,
  colWidth: 4680,
  cellMargin: [108, 108],
} as unknown as TableState;

describe('Font dialog', () => {
  it('sends only what changed, as one group', async () => {
    const { run, sent } = engine({ font: 'Arial', sizeHalfPoints: 26, bold: true });
    const steps = vi.fn(async () => {});
    wrap(<FontDialog run={run} steps={steps} fonts={[]} onClose={() => {}} />);
    expect((await screen.findByTestId<HTMLInputElement>('font-name')).value).toBe('Arial');
    expect(input('font-points').value).toBe('13');
    expect(input('font-style').value).toBe('Bold');
    type('font-points', '14');
    fireEvent.click(screen.getByTestId('font-superscript'));
    fireEvent.click(screen.getByTestId('font-small-caps'));
    fireEvent.click(screen.getByTestId('font-effects-tab-advanced'));
    fireEvent.change(screen.getByTestId('fx-spacing-kind'), { target: { value: 'condensed' } });
    type('fx-spacing', '1.5');
    fireEvent.keyDown(screen.getByTestId('fx-spacing'), { key: 'Enter' });
    expect(sent).toEqual([]);
    expect(steps).toHaveBeenCalledWith([
      { cmd: 'formatText', format: { kind: 'size', halfPoints: 28 } },
      { cmd: 'formatText', format: { kind: 'superscript' } },
      { cmd: 'formatText', format: { kind: 'smallCaps' } },
      { cmd: 'formatText', format: { kind: 'advanced', patch: { spacing: -30 } } },
    ]);
  });

  it('takes a raised text back and keeps the effects of Text Effects', async () => {
    const from = fontForm({ superscript: true } as FormatState);
    expect(fontCommands(from, { ...from, superscript: false })).toEqual([
      { cmd: 'formatText', format: { kind: 'superscript' } },
    ]);
    expect(fontCommands(from, from)).toEqual([]);
    const { run, sent } = engine();
    wrap(<FontDialog run={run} fonts={[]} onClose={() => {}} />);
    fireEvent.click(await screen.findByTestId('font-text-effects'));
    fireEvent.click(screen.getByTestId('fx-shadow'));
    fireEvent.click(screen.getByTestId('text-effects-ok'));
    fireEvent.click(screen.getByTestId('font-effects-ok'));
    await waitFor(() =>
      expect(sent).toEqual([
        { cmd: 'formatText', format: { kind: 'advanced', patch: { shadow: true } } },
      ]),
    );
  });
});

describe('previews', () => {
  const at = (o: number) => ({ p: 3, o });
  const run = vi.fn(async (c: EditCommand) => {
    if (c.cmd === 'state')
      return {
        format: { font: 'Lora', themeFont: '+Body' },
        selection: { anchor: at(9), focus: at(4) },
      } as unknown as EditResult;
    if (c.cmd === 'speechText')
      return { speech: { paras: [{ p: 3, text: 'One words here' }] } } as unknown as EditResult;
    if (c.cmd === 'design')
      return { design: { bodyFont: 'Lora', headingFont: 'Inter' } } as unknown as EditResult;
    return {} as EditResult;
  });

  it('the Font dialog shows the selected text in the theme font and says so', async () => {
    wrap(<FontDialog run={run} fonts={[]} onClose={() => {}} />);
    expect((await screen.findByTestId<HTMLInputElement>('font-name')).value).toBe('+Body');
    await waitFor(() => expect(screen.getByTestId('font-preview').textContent).toBe('words'));
    expect(screen.getByTestId('font-note').textContent).toMatch(/^Body font of the theme/);
    type('font-name', '+Headings');
    const text = screen.getByTestId('font-preview').firstElementChild as HTMLElement;
    await waitFor(() => expect(text.style.fontFamily).toContain('Inter'));
    fireEvent.click(screen.getByTestId('font-effects-ok'));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'formatText',
      format: { kind: 'font', name: '+Headings' },
    });
  });

  it('the Paragraph dialog shows the paragraph between its neighbours', async () => {
    wrap(
      <ParagraphDialog format={null} language="en-US" run={run} query={run} onClose={() => {}} />,
    );
    await waitFor(() =>
      expect(screen.getByTestId('para-preview').textContent).toContain('One words here'),
    );
    expect(screen.getByTestId('para-preview').textContent).toContain('Paragraph Before');
  });
});

describe('Paragraph dialog', () => {
  const open = (language = 'en-US') => {
    const e = engine();
    wrap(<ParagraphDialog format={null} language={language} run={e.run} onClose={() => {}} />);
    return e;
  };

  it('reads units, steps like the reference and sends the changed values', async () => {
    const { sent } = open();
    type('para-left', '1.27 cm');
    fireEvent.blur(screen.getByTestId('para-left'));
    expect(input('para-left').value).toBe('0.5"');
    fireEvent.keyDown(screen.getByTestId('para-after'), { key: 'ArrowUp' });
    expect(input('para-after').value).toBe('6 pt');
    fireEvent.change(screen.getByTestId('para-special'), { target: { value: 'hanging' } });
    expect(input('para-by').value).toBe('0.5"');
    type('para-at', '1.2');
    expect(screen.getByTestId<HTMLSelectElement>('para-spacing').value).toBe('multiple');
    fireEvent.click(screen.getByTestId('paragraph-ok'));
    await waitFor(() =>
      expect(sent).toEqual([
        {
          cmd: 'formatParagraph',
          format: {
            kind: 'props',
            format: {
              indentLeft: 720,
              firstLine: -720,
              spaceAfter: 120,
              lineSpacing: 'multiple:288',
            },
          },
        },
      ]),
    );
  });

  it('access keys and Ctrl+Tab move in the dialog', () => {
    open();
    const dialog = screen.getByTestId('paragraph-dialog');
    fireEvent.keyDown(dialog, { key: 'g', code: 'KeyG', altKey: true });
    expect(document.activeElement).toBe(screen.getByTestId('para-align'));
    fireEvent.keyDown(dialog, { key: 'p', code: 'KeyP', altKey: true });
    expect(screen.getByTestId('para-keepNext')).toBeTruthy();
    fireEvent.keyDown(dialog, { key: 'x', code: 'KeyX', altKey: true });
    expect(input('para-keepNext').checked).toBe(true);
    fireEvent.keyDown(dialog, { key: 'Tab', ctrlKey: true });
    expect(screen.getByTestId('para-align')).toBeTruthy();
  });

  it('nothing changed: nothing is sent', () => {
    const { sent } = open('vi-VN');
    expect(input('para-left').value).toBe('0 cm');
    fireEvent.click(screen.getByTestId('paragraph-ok'));
    expect(sent).toEqual([]);
  });
});

describe('Page Setup dialog', () => {
  it('shows and sends the layout of the section', async () => {
    const section = {
      index: 0,
      count: 1,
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
    };
    const setup = {
      gutter: 360,
      vAlign: 'center',
      start: 'continuous',
      titlePage: false,
      evenAndOdd: false,
      mirrorMargins: false,
      gutterTop: false,
      twoOnOne: false,
      bookFold: false,
    };
    const { run, sent } = engine({}, { pageLayout: { setup } } as unknown as EditResult);
    wrap(
      <PageSetupDialog
        format={{ section } as unknown as FormatState}
        run={run}
        query={run}
        language="en-US"
        onClose={() => {}}
      />,
    );
    await waitFor(() => expect(input('page-gutter').value).toBe('0.25"'));
    fireEvent.change(screen.getByTestId('page-multiple'), { target: { value: 'mirror' } });
    fireEvent.click(screen.getByTestId('page-landscape'));
    fireEvent.click(screen.getByTestId('page-tab-layout'));
    expect(screen.getByTestId<HTMLSelectElement>('page-v-align').value).toBe('center');
    fireEvent.click(screen.getByTestId('page-first'));
    fireEvent.click(screen.getByTestId('page-setup-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({
      cmd: 'setPageSetup',
      scope: 'document',
      setup: { width: 16838, height: 11906, mirrorMargins: true, titlePage: true },
    });
    // What was not changed is not sent.
    expect((sent[0] as { setup: object }).setup).not.toHaveProperty('vAlign');
  });
});

describe('Page Setup defaults', () => {
  it('are kept for new documents, broken ones ignored', () => {
    const setup = {
      width: 11906,
      height: 16838,
      marginTop: 1134,
      marginBottom: 1134,
      marginLeft: 1701,
      marginRight: 851,
      header: 720,
      footer: 720,
      columns: 1,
      columnSpace: 720,
      gutter: 360,
    };
    expect(loadPageDefaults()).toBeNull();
    savePageDefaults(setup);
    expect(loadPageDefaults()).toEqual(setup);
    localStorage.setItem('bluedoc.pageSetup.default', '{"width":1}');
    expect(loadPageDefaults()).toBeNull();
  });
});

describe('Borders and Shading', () => {
  it('sides pressed one by one take the pen of the moment', async () => {
    const { run, sent } = engine();
    wrap(<ParagraphBordersDialog run={run} query={run} onClose={() => {}} />);
    expect(input('pb-setting-none').checked).toBe(true);
    fireEvent.click(screen.getByTestId('pb-edge-top'));
    expect(input('pb-setting-custom').checked).toBe(true);
    fireEvent.click(screen.getByTestId('pb-style-double'));
    fireEvent.click(screen.getByTestId('pb-edge-bottom'));
    fireEvent.click(screen.getByTestId('pb-tab-shading'));
    fireEvent.change(screen.getByTestId('pb-pattern'), { target: { value: 'pct20' } });
    fireEvent.click(screen.getByTestId('paragraph-borders-ok'));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent).toMatchObject([
      {
        cmd: 'formatParagraph',
        format: {
          kind: 'setBorders',
          top: { style: 'single' },
          bottom: { style: 'double' },
          left: null,
          right: null,
        },
      },
      { format: { kind: 'shading', hex: null, pattern: { val: 'pct20', color: null } } },
    ]);
  });

  it('a press on a side of the picture works like its button', async () => {
    const { run, sent } = engine();
    wrap(<ParagraphBordersDialog run={run} onClose={() => {}} />);
    const picture = screen.getByTestId('edge-picture');
    picture.getBoundingClientRect = () => new DOMRect(0, 0, 160, 120);
    expect(screen.getByTestId('pb-edge-left').getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(picture, { clientX: 12, clientY: 40 });
    expect(screen.getByTestId('pb-edge-left').getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(screen.getByTestId('paragraph-borders-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ format: { kind: 'setBorders', left: null } });
  });

  it('a page border keeps a distance for each side', async () => {
    const { run, sent } = engine();
    wrap(<ParagraphBordersDialog run={run} initialTab="page" onClose={() => {}} />);
    fireEvent.click(screen.getByTestId('borders-options'));
    type('borders-space-bottom', '10');
    fireEvent.click(screen.getByTestId('page-borders-options-ok'));
    fireEvent.click(screen.getByTestId('page-borders-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({
      cmd: 'setPageBorders',
      borders: { space: 24, spaces: [24, 24, 10, 24] },
    });
  });

  it('settings of a table', () => {
    const pen = { style: 'double', size: 12, color: 'FF0000' };
    expect(settingLines('all', pen).insideV).toEqual(pen);
    expect(settingLines('grid', pen).between).toEqual({ style: 'single', size: 4, color: null });
    expect(settingLines('box', pen).between).toBeNull();
    expect(settingLines('threeD', pen).top).toMatchObject({ frame: true });
  });
});

describe('table dialogs', () => {
  it('Insert Table: 5 × 2, remembered when asked', async () => {
    const { run, sent } = engine();
    wrap(<InsertTableDialog run={run} language="en-US" onClose={() => {}} />);
    expect(input('insert-table-cols').value).toBe('5');
    expect(input('insert-table-rows').value).toBe('2');
    expect(document.activeElement).toBe(input('insert-table-cols'));
    type('insert-table-cols', '3');
    fireEvent.click(screen.getByTestId('insert-table-remember'));
    fireEvent.keyDown(input('insert-table-cols'), { key: 'Enter' });
    await waitFor(() => expect(sent).toEqual([{ cmd: 'insertTable', rows: 2, cols: 3 }]));
    cleanup();
    wrap(<InsertTableDialog run={run} language="en-US" onClose={() => {}} />);
    expect(input('insert-table-cols').value).toBe('3');
  });

  it('AutoFit and a fixed width follow the table', () => {
    const size = { rows: 2, cols: 2 };
    expect(insertTableCommands({ ...size, fit: 'contents' }, null)[1]).toEqual({
      cmd: 'tableEdit',
      edit: { kind: 'autoFit', mode: 'contents' },
    });
    expect(insertTableCommands({ ...size, fit: 'fixed' }, 1440)[2]).toEqual({
      cmd: 'tableEdit',
      edit: { kind: 'columnWidth', twips: 1440 },
    });
  });

  it('Table Properties sends the edits of the changed fields', () => {
    expect(tableCommands(TABLE, { align: 'Left', rowHeight: null })).toEqual([]);
    expect(
      tableCommands(TABLE, {
        width: { pct: true, value: 50 },
        rowHeight: 400,
        rowExact: true,
        vAlign: 'Bottom',
        caption: 'Prices',
      }),
    ).toEqual([
      { kind: 'properties', widthPct: 50, width: null, align: 'Left' },
      { kind: 'rowHeight', twips: 400 },
      { kind: 'rowHeightRule', exact: true },
      { kind: 'cellAlign', vertical: 'Bottom', horizontal: 'Left' },
      { kind: 'altText', title: 'Prices', description: '' },
    ]);
  });

  it('Next Row applies the row and goes on', async () => {
    const { run, sent } = engine();
    wrap(
      <TablePropertiesDialog
        format={{ table: TABLE } as unknown as FormatState}
        run={run}
        language="en-US"
        onClose={() => {}}
      />,
    );
    fireEvent.click(screen.getByTestId('tp-tab-row'));
    fireEvent.click(screen.getByTestId('tp-height-on'));
    fireEvent.click(screen.getByTestId('tp-nextRow'));
    await waitFor(() =>
      expect(sent).toEqual([
        { cmd: 'tableEdit', edit: { kind: 'rowHeight', twips: 288 } },
        { cmd: 'tableEdit', edit: { kind: 'select', part: 'nextRow' } },
      ]),
    );
  });
});
