// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { findCell, listCsv, MergeListDialog } from '../src/MergeListDialog';

afterEach(cleanup);

const text = (b: Uint8Array) => new TextDecoder('utf-8', { ignoreBOM: true }).decode(b);

function open(save: (b: Uint8Array, n: string) => Promise<string | null>) {
  const sent: EditCommand[] = [];
  const run = async (cmd: EditCommand) => {
    sent.push(cmd);
    return {} as EditResult;
  };
  const onClose = vi.fn();
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <MergeListDialog merge={null} run={run} save={save} onLoaded={() => {}} onClose={onClose} />
    </I18nextProvider>,
  );
  return { sent, onClose };
}

const cell = (at: string) => document.querySelector<HTMLInputElement>(`[data-cell="${at}"]`)!;

describe('MergeListDialog', () => {
  it('writes a file every reader takes', () => {
    expect(text(listCsv(['A', 'B'], [['x, y', 'say "hi"']]))).toBe(
      '\uFEFFA,B\r\n"x, y","say ""hi"""\r\n',
    );
  });

  it('finds the next cell round the end', () => {
    const rows = [
      ['An', 'Huế'],
      ['Bình', 'An Giang'],
    ];
    expect(findCell(rows, 'an', [0, 0])).toEqual([1, 1]);
    expect(findCell(rows, 'an', [1, 1])).toEqual([0, 0]);
    expect(findCell(rows, 'zz', [0, 0])).toBeNull();
  });

  it('types a list, changes its columns, saves it and uses it', async () => {
    const save = vi.fn(async (_: Uint8Array, _name: string) => 'C:\\lists\\People.csv');
    const { sent, onClose } = open(save);
    fireEvent.change(cell('0-1'), { target: { value: 'An' } });
    fireEvent.click(screen.getByTestId('merge-list-new'));
    expect(document.activeElement).toBe(cell('1-0'));
    // The first column goes, with what is in it.
    fireEvent.click(screen.getByTestId('merge-list-columns'));
    fireEvent.click(screen.getByTestId('merge-columns-remove'));
    fireEvent.change(screen.getByTestId('merge-columns-name'), { target: { value: 'Name' } });
    fireEvent.click(screen.getByTestId('merge-columns-rename'));
    fireEvent.click(screen.getByTestId('merge-columns-ok'));
    expect(cell('0-0').value).toBe('An');
    fireEvent.click(screen.getByTestId('merge-list-ok'));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    const made = sent[0] as Extract<EditCommand, { cmd: 'mergeTable' }>;
    expect(made.name).toBe('People.csv');
    expect(made.fields[0]).toBe('Name');
    // The entry without text is left out.
    expect(made.rows.map((r) => r[0])).toEqual(['An']);
    expect(text(save.mock.calls[0]![0])).toContain('Name,Last Name');
  });

  it('stays open when saving a new list is cancelled', async () => {
    const save = vi.fn(async () => null);
    const { sent, onClose } = open(save);
    fireEvent.change(cell('0-0'), { target: { value: 'Ms' } });
    fireEvent.click(screen.getByTestId('merge-list-ok'));
    await waitFor(() => expect(save).toHaveBeenCalled());
    expect(sent).toEqual([]);
    expect(onClose).not.toHaveBeenCalled();
  });
});
