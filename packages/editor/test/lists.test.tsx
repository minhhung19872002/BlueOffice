// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult, ListLevelSpec } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  defaultLevels,
  DefineListDialog,
  formatNumber,
  levelLabel,
  MultilevelMenu,
  SetNumberingDialog,
} from '../src/ListDialogs';
import { ListFromCaret } from '../src/ListFromCaret';

afterEach(cleanup);

const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);

describe('list labels', () => {
  it('formats numbers like the engine (§17.18.59)', () => {
    expect(formatNumber(4, 'lowerRoman')).toBe('iv');
    expect(formatNumber(28, 'upperLetter')).toBe('BB');
    expect(formatNumber(3, 'decimalZero')).toBe('03');
    expect(formatNumber(3, 'bullet')).toBe('');
  });

  it('replaces %1…%9 with the levels’ numbers', () => {
    const levels = defaultLevels();
    expect(levelLabel(levels, 0)).toBe('1.');
    expect(levelLabel(levels, 2, [2, 3, 1])).toBe('2.3.1.');
    levels[1] = { ...levels[1]!, format: 'lowerLetter', text: '%2)' };
    expect(levelLabel(levels, 1, [1, 2])).toBe('b)');
  });
});

describe('define new multilevel list dialog', () => {
  it('edits a level, links headings and previews the labels', () => {
    let sent: { levels: ListLevelSpec[]; apply: boolean } | null = null;
    wrap(
      <DefineListDialog
        onClose={() => {}}
        onApply={(levels, apply) => {
          sent = { levels, apply };
        }}
      />,
    );
    const preview = screen.getByTestId('list-preview');
    expect(preview.querySelector('[data-level="2"]')?.textContent).toContain('1.1.');
    // Level 3: lower-case letters "a)".
    fireEvent.click(screen.getByTestId('list-level-3'));
    fireEvent.change(screen.getByTestId('list-format'), { target: { value: 'lowerLetter' } });
    fireEvent.change(screen.getByTestId('list-text'), { target: { value: '%3)' } });
    fireEvent.change(screen.getByTestId('list-start'), { target: { value: '2' } });
    expect(preview.querySelector('[data-level="3"]')?.textContent).toContain('b)');
    fireEvent.click(screen.getByTestId('list-link-headings'));
    expect(preview.querySelector('[data-level="1"]')?.textContent).toContain('Heading 1');
    fireEvent.click(screen.getByTestId('list-apply'));
    fireEvent.click(screen.getByTestId('define-list-ok'));
    expect(sent).not.toBeNull();
    const s = sent as unknown as { levels: ListLevelSpec[]; apply: boolean };
    expect(s.apply).toBe(false);
    expect(s.levels).toHaveLength(9);
    expect(s.levels[2]).toMatchObject({
      format: 'lowerLetter',
      text: '%3)',
      start: 2,
      style: 'Heading3',
    });
    expect(s.levels[8]?.style).toBe('Heading9');
  });

  it('restart after a level and legal-style numbering (§17.9.10, §17.9.4)', () => {
    let levels: ListLevelSpec[] = [];
    wrap(<DefineListDialog onClose={() => {}} onApply={(l) => (levels = l)} />);
    // Level 1 has no "restart after" choice.
    expect(screen.queryByTestId('list-restart')).toBeNull();
    fireEvent.change(screen.getByTestId('list-format'), { target: { value: 'upperRoman' } });
    fireEvent.click(screen.getByTestId('list-level-3'));
    const restart = screen.getByTestId('list-restart') as HTMLSelectElement;
    // The level above (default), levels 1–2, never.
    expect(restart.options).toHaveLength(4);
    fireEvent.change(restart, { target: { value: '1' } });
    fireEvent.click(screen.getByTestId('list-legal'));
    const preview = screen.getByTestId('list-preview');
    expect(preview.querySelector('[data-level="2"]')?.textContent).toContain('I.1.');
    expect(preview.querySelector('[data-level="3"]')?.textContent).toContain('1.1.1.');
    fireEvent.click(screen.getByTestId('define-list-ok'));
    expect(levels[2]).toMatchObject({ restart: 1, legal: true });
    expect(levels[1]?.restart ?? null).toBeNull();
    expect(levels[1]?.legal ?? false).toBe(false);
  });

  it('switching to a bullet sets the bullet character', () => {
    let levels: ListLevelSpec[] = [];
    wrap(<DefineListDialog onClose={() => {}} onApply={(l) => (levels = l)} />);
    fireEvent.change(screen.getByTestId('list-format'), { target: { value: 'bullet' } });
    fireEvent.click(screen.getByTestId('define-list-ok'));
    expect(levels[0]).toMatchObject({ format: 'bullet', text: '•', style: null });
  });
});

describe('the list dialog filled from the document', () => {
  const caretList = () => {
    const levels = defaultLevels();
    levels[1] = {
      ...levels[1]!,
      text: '(%2)',
      align: 'right',
      suffix: 'space',
      font: 'Arial',
      style: 'Clause',
    };
    return { level: 1, levels, styles: [{ id: 'Mine', name: 'My list' }] };
  };
  const setup = (props: { style?: string; newStyle?: boolean }, error?: string) => {
    const sent: EditCommand[] = [];
    const query = vi.fn(async () => ({ listDef: caretList() }) as unknown as EditResult);
    const run = vi.fn(async (c: EditCommand) => {
      sent.push(c);
      return { error } as unknown as EditResult;
    });
    const onClose = vi.fn();
    wrap(<ListFromCaret query={query} run={run} onClose={onClose} {...props} />);
    return { sent, query, onClose };
  };

  it('opens on the caret’s level and changes that list', async () => {
    const { sent, onClose } = setup({});
    await screen.findByTestId('define-list-dialog');
    const v = (id: string) => (screen.getByTestId(id) as HTMLInputElement).value;
    expect(v('list-text')).toBe('(%2)');
    expect([v('list-align'), v('list-suffix'), v('list-font')]).toEqual([
      'right',
      'space',
      'Arial',
    ]);
    expect(v('list-style')).toBe('Clause');
    fireEvent.change(screen.getByTestId('list-align'), { target: { value: 'left' } });
    fireEvent.change(screen.getByTestId('list-suffix'), { target: { value: 'nothing' } });
    fireEvent.click(screen.getByTestId('define-list-ok'));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    const c = sent[0] as { cmd: string; levels: ListLevelSpec[] };
    expect(c.cmd).toBe('changeList');
    expect(c.levels[1]).toMatchObject({ suffix: 'nothing', font: 'Arial', style: 'Clause' });
    expect(c.levels[1]).not.toHaveProperty('align');
  });

  it('makes a new list instead when asked', async () => {
    const { sent } = setup({});
    fireEvent.click(await screen.findByTestId('list-target-new'));
    fireEvent.click(screen.getByTestId('define-list-ok'));
    await waitFor(() => expect(sent[0]).toMatchObject({ cmd: 'defineList', apply: true }));
  });

  it('modifies a list style, and names a new one', async () => {
    const a = setup({ style: 'Mine' });
    await screen.findByText('Modify list style: My list');
    expect(a.query).toHaveBeenCalledWith({ cmd: 'listDefinition', style: 'Mine' });
    fireEvent.click(screen.getByTestId('define-list-ok'));
    await waitFor(() => expect(a.sent[0]).toMatchObject({ cmd: 'changeList', style: 'Mine' }));
    cleanup();
    const b = setup({ newStyle: true }, 'nameTaken');
    const ok = (await screen.findByTestId('define-list-ok')) as HTMLButtonElement;
    expect(ok.disabled).toBe(true);
    fireEvent.change(screen.getByTestId('list-style-name'), { target: { value: 'My list' } });
    fireEvent.click(ok);
    await screen.findByTestId('define-list-error');
    expect(b.sent[0]).toMatchObject({ cmd: 'defineListStyle', name: 'My list' });
    expect(b.onClose).not.toHaveBeenCalled();
  });
});

describe('set numbering value dialog', () => {
  it('restarts at a value', async () => {
    const commands: EditCommand[] = [];
    const run = vi.fn(async (c: EditCommand) => {
      commands.push(c);
      return {} as EditResult;
    });
    const onClose = vi.fn();
    wrap(<SetNumberingDialog run={run} onClose={onClose} />);
    fireEvent.change(screen.getByTestId('numbering-value'), { target: { value: '5' } });
    fireEvent.click(screen.getByTestId('set-numbering-ok'));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(commands[0]).toEqual({
      cmd: 'setListNumbering',
      numbering: { kind: 'restart', value: 5 },
    });
  });

  it('continues the previous list and reports when not in a list', async () => {
    const run = vi.fn(async () => ({ error: 'unsupported: not in a list' }) as EditResult);
    const onClose = vi.fn();
    wrap(<SetNumberingDialog run={run} onClose={onClose} />);
    fireEvent.click(screen.getByTestId('numbering-continue'));
    expect((screen.getByTestId('numbering-value') as HTMLInputElement).disabled).toBe(true);
    fireEvent.click(screen.getByTestId('set-numbering-ok'));
    await screen.findByTestId('numbering-error');
    expect(run).toHaveBeenCalledWith({ cmd: 'setListNumbering', numbering: { kind: 'continue' } });
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe('multilevel list menu', () => {
  it('runs the picked command', () => {
    const define = vi.fn();
    wrap(
      <MultilevelMenu
        disabled={false}
        entries={[
          { id: 'format.defineList', label: 'Define', enabled: true, onSelect: define },
          { id: 'format.continueNumbering', label: 'Continue', enabled: false, onSelect: vi.fn() },
        ]}
      />,
    );
    fireEvent.click(screen.getByTestId('multilevel-list'));
    const item = document.querySelector('[data-command="format.defineList"]') as HTMLButtonElement;
    fireEvent.click(item);
    expect(define).toHaveBeenCalled();
  });

  it('offers the library, None and the nine levels', () => {
    const onPick = vi.fn();
    const onLevel = vi.fn();
    wrap(
      <MultilevelMenu disabled={false} entries={[]} level={1} onPick={onPick} onLevel={onLevel} />,
    );
    const open = () => fireEvent.click(screen.getByTestId('multilevel-list'));
    const choose = (selector: string) =>
      fireEvent.click(document.querySelector(selector) as HTMLButtonElement);
    open();
    choose('[data-list-choice="legal"]');
    expect(onPick.mock.calls[0]?.[0]).toHaveLength(9);
    expect(onPick.mock.calls[0]?.[0][2].text).toBe('%1.%2.%3.');
    open();
    choose('[data-list-choice="none"]');
    expect(onLevel).toHaveBeenLastCalledWith(null);
    open();
    choose('[data-command="format.listLevel"]');
    const second = document.querySelector('[data-command="format.listLevel.2"]');
    expect(second?.getAttribute('aria-checked')).toBe('true');
    choose('[data-command="format.listLevel.4"]');
    expect(onLevel).toHaveBeenLastCalledWith(3);
  });
});
