// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ConvertNotesDialog,
  isReferenceDialog,
  MarkCitationDialog,
  MarkEntryDialog,
} from '../src/ReferenceDialogs';
import { ReferenceTablesDialog, type ReferenceTable } from '../src/ReferenceTableDialogs';
import { figuresInstr, indexInstr, toaInstr } from '../src/referenceFields';

afterEach(cleanup);

const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);

/** A `run` that answers `copy` with `selected` and `crossReferenceTargets` with a bookmark;
 * the other commands are recorded. */
function engine(selected = '') {
  const sent: EditCommand[] = [];
  const run = vi.fn(async (c: EditCommand) => {
    if (c.cmd === 'captionState')
      return { captions: [{ seq: 'Photo', next: 2 }] } as unknown as EditResult;
    if (c.cmd === 'copy') return { clip: { text: selected, html: '', internal: '' } } as EditResult;
    if (c.cmd === 'crossReferenceTargets')
      return {
        targets: [
          { id: 'dieu5', label: 'dieu5', kind: 'bookmark' },
          { id: 'caption:3', label: 'Hình 1', kind: 'caption', seq: 'Hình' },
        ],
      } as EditResult;
    if (c.cmd === 'styleDetails')
      return {
        styleMgr: { spec: { name: c.id, kind: 'paragraph', bold: c.id === 'TableofFigures' } },
      } as unknown as EditResult;
    if (c.cmd === 'styleList')
      return {
        styles: ['Normal', 'caption', 'A, b'].map((name) => ({
          name,
          id: name,
          kind: 'paragraph',
        })),
      } as unknown as EditResult;
    if (c.cmd === 'tocState') return {} as EditResult;
    sent.push(c);
    return {} as EditResult;
  });
  return { run, sent };
}

/** The tabbed dialog on one page. */
const tables = (first: ReferenceTable, run: ReturnType<typeof engine>['run'], more = {}) => (
  <ReferenceTablesDialog first={first} run={run} language="en-US" onClose={() => {}} {...more} />
);

describe('field instructions (ECMA-376 Part 1, §17.16.5)', () => {
  it('table of figures: with or without label, page numbers, links', () => {
    const o = {
      label: 'Hình',
      includeLabel: true,
      pageNumbers: true,
      rightAlign: true,
      hyperlinks: true,
    };
    expect(figuresInstr(o)).toBe('TOC \\h \\z \\c "Hình"');
    expect(figuresInstr({ ...o, includeLabel: false, hyperlinks: false })).toBe('TOC \\a "Hình"');
    expect(figuresInstr({ ...o, pageNumbers: false })).toBe('TOC \\h \\z \\c "Hình" \\n');
    expect(figuresInstr({ ...o, rightAlign: false })).toBe('TOC \\h \\z \\c "Hình" \\p " "');
    // A quote cannot end the argument early.
    expect(figuresInstr({ ...o, label: 'Sơ "đồ"' })).toBe('TOC \\h \\z \\c "Sơ \'đồ\'"');
    // Of a style, of marked entries: no label.
    expect(figuresInstr({ ...o, style: 'Quote', entries: 'F' })).toBe(
      'TOC \\h \\z \\t "Quote,1" \\f F \\c',
    );
  });

  it('index: headings, columns, run-in, tab, language', () => {
    const o = {
      columns: 2,
      runIn: false,
      rightAlign: true,
      headings: true,
      language: 'vi' as const,
    };
    expect(indexInstr(o)).toBe('INDEX \\h "A" \\c "2" \\e "\t" \\z "1066"');
    // Run-in entries share a line: no tab separator.
    expect(indexInstr({ ...o, runIn: true, headings: false, columns: 9, language: 'en' })).toBe(
      'INDEX \\c "4" \\r \\z "1033"',
    );
  });

  it('table of authorities: category, passim, headings', () => {
    const o = { category: 0, passim: true, headings: true, rightAlign: true, keepFormat: true };
    expect(toaInstr(o)).toBe('TOA \\h \\c "0" \\p \\e "\t"');
    expect(
      toaInstr({
        category: 2,
        passim: false,
        headings: false,
        rightAlign: false,
        keepFormat: false,
      }),
    ).toBe('TOA \\c "2" \\f');
  });

  it('knows its dialogs', () => {
    expect(isReferenceDialog('insertIndex')).toBe(true);
    expect(isReferenceDialog('columns')).toBe(false);
    expect(isReferenceDialog(null)).toBe(false);
  });
});

describe('dialogs', () => {
  it('inserts a table of figures without labels and with dashes', async () => {
    const { run, sent } = engine();
    const onClose = vi.fn();
    wrap(tables('figures', run, { onClose }));
    fireEvent.change(screen.getByTestId('figures-label'), { target: { value: 'Table' } });
    fireEvent.click(screen.getByTestId('figures-include-label'));
    fireEvent.change(screen.getByTestId('figures-leader'), { target: { value: 'hyphen' } });
    fireEvent.click(screen.getByTestId('figures-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'insertReferenceTable',
      instr: 'TOC \\h \\z \\a "Table"',
      leader: 'hyphen',
    });
    expect(onClose).toHaveBeenCalled();
  });

  it('marks the selected text as a sub-entry with a bold page number, everywhere', async () => {
    const { run, sent } = engine('Hợp đồng');
    wrap(<MarkEntryDialog run={run} onClose={() => {}} />);
    await waitFor(() =>
      expect((screen.getByTestId('entry-main') as HTMLInputElement).value).toBe('Hợp đồng'),
    );
    fireEvent.change(screen.getByTestId('entry-sub'), { target: { value: 'mua bán' } });
    fireEvent.click(screen.getByTestId('entry-bold'));
    fireEvent.click(screen.getByTestId('mark-entry-all'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'markIndexEntry',
      mark: {
        main: 'Hợp đồng',
        sub: 'mua bán',
        crossRef: '',
        bookmark: '',
        bold: true,
        italic: false,
      },
      all: true,
    });
  });

  it('marks a cross-reference or a bookmarked page range', async () => {
    const { run, sent } = engine('Giao kết');
    wrap(<MarkEntryDialog run={run} onClose={() => {}} />);
    await waitFor(() =>
      expect((screen.getByTestId('entry-main') as HTMLInputElement).value).toBe('Giao kết'),
    );
    fireEvent.click(screen.getByTestId('entry-kind-crossRef'));
    fireEvent.change(screen.getByTestId('entry-see'), { target: { value: 'See Contract' } });
    fireEvent.click(screen.getByTestId('mark-entry-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ mark: { crossRef: 'See Contract', bookmark: '' }, all: false });
    cleanup();

    wrap(<MarkEntryDialog run={run} onClose={() => {}} />);
    // Captions are not bookmarks: only `dieu5` is offered.
    await waitFor(() =>
      expect(screen.getByTestId('entry-bookmark').querySelectorAll('option')).toHaveLength(1),
    );
    fireEvent.click(screen.getByTestId('entry-kind-range'));
    fireEvent.click(screen.getByTestId('mark-entry-ok'));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toMatchObject({ mark: { main: 'Giao kết', bookmark: 'dieu5', crossRef: '' } });
  });

  it('does not mark an empty entry', async () => {
    const { run, sent } = engine('');
    wrap(<MarkEntryDialog run={run} onClose={() => {}} />);
    fireEvent.click(screen.getByTestId('mark-entry-ok'));
    await new Promise((r) => setTimeout(r, 10));
    expect(sent).toHaveLength(0);
  });

  it('inserts a run-in index in two columns sorted in English', async () => {
    const { run, sent } = engine();
    wrap(tables('index', run, { language: 'vi-VN' }));
    expect((screen.getByTestId('index-language') as HTMLSelectElement).value).toBe('vi');
    fireEvent.click(screen.getByTestId('index-run-in'));
    fireEvent.change(screen.getByTestId('index-language'), { target: { value: 'en' } });
    fireEvent.click(screen.getByTestId('index-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'insertReferenceTable',
      instr: 'INDEX \\c "2" \\r \\z "1033"',
      leader: undefined,
      columns: 2,
    });
  });

  it('marks a citation in a category', async () => {
    const { run, sent } = engine('Bộ luật Dân sự 2015');
    wrap(<MarkCitationDialog run={run} onClose={() => {}} />);
    await waitFor(() =>
      expect((screen.getByTestId('citation-long') as HTMLInputElement).value).toBe(
        'Bộ luật Dân sự 2015',
      ),
    );
    const cat = screen.getByTestId('citation-category') as HTMLSelectElement;
    // 16 categories, the first seven named.
    expect(cat.querySelectorAll('option')).toHaveLength(16);
    expect(cat.querySelectorAll('option')[1]!.textContent).toBe('Statutes and codes');
    expect(cat.querySelectorAll('option')[8]!.textContent).toBe('Category 9');
    fireEvent.change(screen.getByTestId('citation-short'), { target: { value: 'BLDS' } });
    fireEvent.change(cat, { target: { value: '2' } });
    fireEvent.click(screen.getByTestId('mark-citation-all'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'markCitation',
      mark: { long: 'Bộ luật Dân sự 2015', short: 'BLDS', category: 2 },
      all: true,
    });
  });

  it('inserts a table of authorities for one category without passim', async () => {
    const { run, sent } = engine();
    wrap(tables('toa', run));
    fireEvent.change(screen.getByTestId('toa-category'), { target: { value: '1' } });
    fireEvent.click(screen.getByTestId('toa-passim'));
    fireEvent.change(screen.getByTestId('toa-leader'), { target: { value: 'none' } });
    fireEvent.click(screen.getByTestId('toa-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'insertReferenceTable',
      instr: 'TOA \\h \\c "1" \\e "\t"',
      leader: 'none',
    });
  });

  it('shows the table in its look and lists the labels of the document', async () => {
    const { run, sent } = engine();
    const { container } = wrap(tables('figures', run));
    await waitFor(() => expect(screen.getByTestId('figures-label').textContent).toContain('Photo'));
    fireEvent.change(screen.getByTestId('figures-label'), { target: { value: 'Photo' } });
    fireEvent.change(screen.getByTestId('figures-format'), { target: { value: 'ruled' } });
    const pictures = container.ownerDocument.querySelectorAll('[data-look="ruled"]');
    expect(pictures).toHaveLength(2);
    expect(pictures[0]!.textContent).toContain('Photo 1');
    fireEvent.click(screen.getByTestId('figures-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ format: 'ruled', instr: 'TOC \\h \\z \\c "Photo"' });
  });

  it('has a page for each table, which keeps its choices', async () => {
    const { run, sent } = engine();
    wrap(tables('index', run));
    const tab = (id: string) => screen.getByTestId(`tables-tab-${id}`);
    expect(['index', 'toc', 'figures', 'toa'].map((id) => tab(id).textContent)).toEqual([
      'Index',
      'Table of Contents',
      'Table of Figures',
      'Table of Authorities',
    ]);
    // The page numbers of an index stand at the right edge from the start.
    expect((screen.getByTestId('index-right') as HTMLInputElement).checked).toBe(true);
    fireEvent.change(screen.getByTestId('index-leader'), { target: { value: 'underscore' } });
    fireEvent.click(tab('toa'));
    expect(screen.getByRole('dialog').querySelector('h2')!.textContent).toBe(
      'Table of Authorities',
    );
    const category = screen.getByTestId('toa-category') as HTMLSelectElement;
    expect(category.selectedOptions[0]!.textContent).toBe('All');
    expect((screen.getByTestId('toa-keep') as HTMLInputElement).checked).toBe(true);
    fireEvent.click(tab('index'));
    fireEvent.click(screen.getByTestId('index-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'insertReferenceTable',
      instr: 'INDEX \\c "2" \\e "\t" \\z "1033"',
      leader: 'underscore',
      columns: 2,
    });
  });

  it('shows the styles of the document and builds from a style or marked entries', async () => {
    const { run, sent } = engine();
    const { container } = wrap(tables('figures', run));
    const pictures = () => container.ownerDocument.querySelectorAll<HTMLElement>('[data-look]');
    await waitFor(() =>
      expect((pictures()[0]!.firstElementChild as HTMLElement).style.fontWeight).toMatch(
        /^(bold|700)$/,
      ),
    );
    // The web preview has links in the place of page numbers.
    expect(pictures()[0]!.firstElementChild!.textContent).toBe('Figure 1: Text1');
    expect(pictures()[1]!.firstElementChild!.textContent).toBe('Figure 1: Text');
    expect(pictures()[1]!.querySelector('[data-link]')).not.toBeNull();
    fireEvent.click(screen.getByTestId('figures-options-open'));
    fireEvent.click(await screen.findByTestId('figures-from-style'));
    const style = screen.getByTestId('figures-style') as HTMLSelectElement;
    await waitFor(() => expect(style.value).toBe('caption'));
    expect(style.options).toHaveLength(2);
    fireEvent.click(screen.getByTestId('figures-from-entries'));
    fireEvent.click(screen.getByTestId('figures-options-ok'));
    expect((screen.getByTestId('figures-label') as HTMLSelectElement).disabled).toBe(true);
    fireEvent.click(screen.getByTestId('figures-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ instr: 'TOC \\h \\z \\t "caption,1" \\f F \\c' });
  });

  it('marks index entries by a list and offers the styles of the index', async () => {
    const { run, sent } = engine();
    const onMark = vi.fn();
    const file = { name: 'list.docx', base64: 'AAAA' };
    wrap(tables('index', run, { onMarkEntry: onMark, pickFile: async () => file }));
    fireEvent.click(screen.getByTestId('index-mark'));
    expect(onMark).toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('index-modify'));
    const list = screen.getByTestId('toc-styles-list') as HTMLSelectElement;
    expect([...list.options].map((o) => o.value)).toEqual([
      ...Array.from({ length: 9 }, (_, i) => `Index${i + 1}`),
      'IndexHeading',
    ]);
    fireEvent.click(screen.getByTestId('toc-styles-ok'));
    fireEvent.click(screen.getByTestId('index-automark'));
    await waitFor(() => expect(sent).toEqual([{ cmd: 'autoMarkIndex', ...file }]));
  });

  it('converts the endnotes of the selection to footnotes', async () => {
    const { run, sent } = engine();
    wrap(<ConvertNotesDialog run={run} onClose={() => {}} />);
    fireEvent.click(screen.getByTestId('convert-toFootnotes'));
    fireEvent.change(screen.getByTestId('convert-scope'), { target: { value: 'selection' } });
    fireEvent.click(screen.getByTestId('convert-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({ cmd: 'convertNotes', mode: 'toFootnotes', selection: true });
  });
});
