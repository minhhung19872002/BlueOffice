// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import {
  DEFAULT_LOOK_OPTIONS,
  TableStyleOptions,
  useTableLook,
  type LookOptions,
} from '../src/TableStyles';

afterEach(cleanup);

const i18n = createI18n('en-US');

describe('table style options', () => {
  it('follow the press while the document still answers, and count from it', async () => {
    const sent: LookOptions[] = [];
    const answers: (() => void)[] = [];
    // The table of the document: it keeps its look in this test.
    const table = { preset: 'grid', options: DEFAULT_LOOK_OPTIONS };
    function Options() {
      const look = useTableLook();
      return (
        <TableStyleOptions
          options={(look.ahead ?? table).options}
          disabled={false}
          onChange={(options) => {
            sent.push(options);
            look.onLook({ preset: 'grid', options }, new Promise<void>((r) => answers.push(r)));
          }}
        />
      );
    }
    render(
      <I18nextProvider i18n={i18n}>
        <Options />
      </I18nextProvider>,
    );
    const box = (name: string) => screen.getByLabelText(name) as HTMLInputElement;
    fireEvent.click(box('Banded Rows'));
    expect(box('Banded Rows').checked).toBe(false);
    fireEvent.click(box('Header Row'));
    expect(sent[1]).toEqual({ ...DEFAULT_LOOK_OPTIONS, bandedRows: false, headerRow: false });
    await act(async () => answers[0]?.());
    expect(box('Header Row').checked).toBe(false);
    // All answered: the boxes show the table again.
    await act(async () => answers[1]?.());
    expect(box('Header Row').checked).toBe(true);
    expect(box('Banded Rows').checked).toBe(true);
  });
});
