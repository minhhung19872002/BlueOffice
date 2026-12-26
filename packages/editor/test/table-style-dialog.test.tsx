// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult, TablePartName, TablePartSpec } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { OtherStyles } from '../src/OtherStyles';
import { previewParts } from '../src/TableStyleDialog';

afterEach(cleanup);

const part = (name: TablePartName): TablePartSpec => ({
  part: name,
  font: null,
  size: null,
  bold: null,
  italic: null,
  color: null,
  fill: null,
  lines: null,
  border: null,
  vAlign: null,
});

describe('table and list styles in the Styles pane', () => {
  it('modifies one part of a table style and applies a list style', async () => {
    const sent: EditCommand[] = [];
    const query = async (c: EditCommand) =>
      ({
        styleMgr:
          c.cmd === 'tableStyleParts'
            ? { tableParts: [part('wholeTable'), part('firstRow')] }
            : {
                others: [
                  { id: 'Blue', name: 'Blue', type: 'table', isDefault: false },
                  { id: 'Mine', name: 'My list', type: 'numbering', isDefault: false },
                ],
              },
      }) as unknown as EditResult;
    const run = async (c: EditCommand) => {
      sent.push(c);
      return {} as EditResult;
    };
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <OtherStyles run={run} query={query} refreshKey="" />
      </I18nextProvider>,
    );
    await waitFor(() => expect(screen.getAllByTestId('other-style')).toHaveLength(2));
    fireEvent.click(screen.getByText('My list'));
    expect(sent[0]).toEqual({ cmd: 'applyListStyle', id: 'Mine' });
    fireEvent.click(screen.getByLabelText('Modify Blue'));
    fireEvent.change(await screen.findByTestId('table-part'), { target: { value: 'firstRow' } });
    fireEvent.change(screen.getByTestId('table-part-bold'), { target: { value: 'true' } });
    fireEvent.change(screen.getByTestId('table-part-lines'), { target: { value: 'all' } });
    fireEvent.change(screen.getByTestId('table-part-line-width'), { target: { value: '1.5' } });
    const first = screen.getByTestId('table-style-preview').querySelector('td') as HTMLElement;
    expect(first.style.fontWeight).toBe('700');
    fireEvent.click(screen.getByTestId('table-style-ok'));
    expect(sent[1]).toEqual({
      cmd: 'tableStyleModify',
      id: 'Blue',
      parts: [
        {
          ...part('firstRow'),
          bold: true,
          lines: 'all',
          border: { style: 'single', size: 12, color: null },
        },
      ],
    });
    await waitFor(() => expect(screen.queryByTestId('table-style-dialog')).toBeNull());
  });

  it('header and total rows win over columns, corners over both', () => {
    expect(previewParts(0, 0).slice(-2)).toEqual(['firstRow', 'nwCell']);
    expect(previewParts(1, 1)).toEqual(['wholeTable', 'band1Horz', 'band1Vert']);
  });
});
