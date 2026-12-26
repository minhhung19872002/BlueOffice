// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CaptionDialog } from '../src/CaptionDialog';
import { paperOf, PAPER } from '../src/DocDialogs';
import { FIND_SPECIALS } from '../src/FindReplaceDialog';
import { FootnoteDialog } from '../src/FootnoteDialog';
import { goToTarget } from '../src/goTo';
import { noteNumber } from '../src/noteFormats';
import { SortTextDialog } from '../src/SortTextDialog';

afterEach(() => {
  cleanup();
  localStorage.clear();
});
const i18n = createI18n('en-US');
const show = (node: ReactNode) => render(<I18nextProvider i18n={i18n}>{node}</I18nextProvider>);
const pick = (id: string, value: string) =>
  fireEvent.change(screen.getByTestId(id), { target: { value } });
const press = (id: string) => fireEvent.click(screen.getByTestId(id));

/** A host that answers the queries and notes the other commands. */
function host(answers: Partial<EditResult>) {
  const sent: EditCommand[] = [];
  const run = (cmd: EditCommand) => {
    if (cmd.cmd === 'noteSetup' || cmd.cmd === 'captionState')
      return Promise.resolve(answers as EditResult);
    sent.push(cmd);
    return Promise.resolve({} as EditResult);
  };
  return { run, sent };
}

describe('numbers', () => {
  it('letters and signs repeat after the last one', () => {
    expect([1, 26, 27].map((n) => noteNumber(n, 'lowerLetter'))).toEqual(['a', 'z', 'aa']);
    expect([4, 9, 14].map((n) => noteNumber(n, 'upperRoman'))).toEqual(['IV', 'IX', 'XIV']);
    expect([1, 4, 5].map((n) => noteNumber(n, 'chicago'))).toEqual(['*', '§', '**']);
  });
});

describe('Footnote and Endnote', () => {
  const setup = {
    noteSetup: { footnotes: { fmt: 'upperLetter', start: 3 }, endnotes: {} },
  } as Partial<EditResult>;

  it('shows what the section has and applies the changes', async () => {
    const { run, sent } = host(setup);
    show(<FootnoteDialog run={run} sections={2} canInsert onClose={vi.fn()} />);
    await waitFor(() => expect(screen.getByTestId('note-start-shown').textContent).toBe('C'));
    pick('note-numbering', 'eachPage');
    press('footnote-apply');
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'setNoteOptions',
      endnote: false,
      options: { pos: 'pageBottom', fmt: 'upperLetter', start: 3, restart: 'eachPage' },
      scope: 'section',
    });
  });

  it('inserts an endnote without touching options left as they were', async () => {
    const { run, sent } = host(setup);
    show(<FootnoteDialog run={run} sections={1} canInsert onClose={vi.fn()} />);
    press('note-kind-endnote');
    press('footnote-insert');
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({ cmd: 'insertNote', endnote: true, text: '' });
  });
});

describe('Caption', () => {
  it('numbers after the captions there are, with a label of its own', async () => {
    const { run, sent } = host({ captions: [{ seq: 'Figure', next: 4, format: 'roman' }] });
    show(<CaptionDialog run={run} onTable={false} onClose={vi.fn()} />);
    await waitFor(() => expect(screen.getByTestId('caption-lead').textContent).toBe('Figure iv'));
    press('caption-new-label');
    fireEvent.change(await screen.findByTestId('caption-label-name'), {
      target: { value: ' Phụ "lục" ' },
    });
    press('caption-label-ok');
    expect(screen.getByTestId('caption-lead').textContent).toBe('Phụ lục 1');
    pick('caption-position', 'above');
    fireEvent.change(screen.getByTestId('caption-text'), { target: { value: '. Giá' } });
    press('caption-insert');
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      cmd: 'insertCaptionWith',
      label: 'Phụ lục',
      text: '. Giá',
      above: true,
      excludeLabel: false,
    });
    // The label is there next time.
    cleanup();
    show(<CaptionDialog run={run} onTable onClose={vi.fn()} />);
    expect(screen.getByRole('option', { name: 'Phụ lục' })).toBeTruthy();
    expect(screen.getByTestId('caption-lead').textContent).toBe('Table 1');
  });
});

describe('Sort Text', () => {
  it('sends the used keys, the separator and the choices', () => {
    const onSort = vi.fn();
    show(<SortTextDialog onSort={onSort} onClose={vi.fn()} />);
    pick('sort-text-by', '2');
    pick('sort-text-type', 'number');
    press('sort-text-descending');
    pick('sort-text-by-2', 'all');
    press('sort-text-header');
    press('sort-text-options');
    press('sort-separator-comma');
    press('sort-case');
    press('sort-options-ok');
    press('sort-text-ok');
    expect(onSort).toHaveBeenCalledWith({
      cmd: 'sortText',
      keys: [
        { field: 1, by: 'number', descending: true },
        { by: 'text', descending: false },
      ],
      separator: ',',
      header: true,
      caseSensitive: true,
      dayFirst: true,
      plainLetters: true,
    });
  });
});

describe('Go To, Special and papers', () => {
  it('goes to lines and fields by number and by step within a paragraph', () => {
    const places = [
      { p: 0, o: 0 },
      { p: 0, o: 40 },
      { p: 2, o: 5 },
    ];
    const src = { outline: [], comments: [], places, para: 0, offset: 50 };
    expect(goToTarget('line', '3', 0, src)).toEqual({ p: 2, o: 5 });
    expect(goToTarget('field', '', 1, src)).toEqual({ p: 2, o: 5 });
    // Back to the start of the line, then to the line before.
    expect(goToTarget('line', '', -1, src)).toEqual({ p: 0, o: 40 });
    expect(goToTarget('line', '', -1, { ...src, offset: 40 })).toEqual({ p: 0, o: 0 });
    expect(goToTarget('table', '', 1, { ...src, places: [] })).toBeNull();
  });

  it('every entry of the lists has a name', () => {
    const t = i18n.getFixedT('en-US');
    for (const s of FIND_SPECIALS) expect(t(`find.sp.${s.key}`)).toContain(s.code);
    for (const k of Object.keys(PAPER)) expect(t(`pageSetup.papers.${k}`)).not.toContain('papers.');
    expect(paperOf(23811, 16838)).toBe('a3');
    expect(new Set(Object.values(PAPER).map(([w, h]) => paperOf(w, h))).size).toBe(
      Object.keys(PAPER).length,
    );
  });
});
