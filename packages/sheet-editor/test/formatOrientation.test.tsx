// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { RangeFormat, SheetCommand, SheetHost } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { FormatCellsDialog } from '../src/formatCells/FormatCellsDialog';
import { SYMBOLS, codeOf, settingsOf } from '../src/formatCells/numberFormats';
import {
  VERTICAL_TEXT,
  degreesToRotation,
  rotationToDegrees,
  shownRotation,
} from '../src/orientation';
import { PLAIN_FORMAT } from './plainFormat';

afterEach(cleanup);

const i18n = createI18n('en-US');

function open(over: Partial<RangeFormat> = {}, rtl = false) {
  const sent: SheetCommand[] = [];
  const host = {
    exec: async (cmd: SheetCommand) => {
      if (cmd.cmd === 'rangeFormat') return { ...PLAIN_FORMAT, ...over };
      if (cmd.cmd === 'mergeCheck') return { loses: true };
      if (cmd.cmd === 'numberSamples')
        return cmd.items.map((x) => ({
          text: `<${x.code}>`,
          color: null,
          valid: x.code !== 'bad',
        }));
      sent.push(cmd);
      return { ok: true };
    },
  } as unknown as SheetHost;
  render(
    <I18nextProvider i18n={i18n}>
      <FormatCellsDialog
        host={host}
        sheet={0}
        ranges={[AT]}
        active={{ row: 0, col: 0 }}
        rtl={rtl}
        onClose={() => {}}
        onDone={() => {}}
        fail={(e) => {
          throw e;
        }}
      />
    </I18nextProvider>,
  );
  return sent;
}
const AT = { r0: 0, c0: 0, r1: 2, c1: 1 };
const input = (id: string) => screen.getByTestId<HTMLInputElement>(`format-cells-${id}`);
const page = async (name: string) => fireEvent.click(await screen.findByRole('tab', { name }));
const ok = () => fireEvent.click(input('ok'));
const format = (patch: object, edges: object[] = []) => ({
  cmd: 'setRangeFormat',
  sheet: 0,
  ranges: [AT],
  patch,
  edges,
});

describe('text orientation mapping (§18.8.1 textRotation)', () => {
  it('a right-to-left sheet stores the mirrored angle', () => {
    for (const [stored, shown] of [
      [0, 0],
      [45, 135],
      [135, 45],
      [110, 20],
      [90, 90],
      [180, 180],
      [VERTICAL_TEXT, VERTICAL_TEXT],
    ] as const) {
      expect(shownRotation(stored, true)).toBe(shown);
      expect(shownRotation(shown, true)).toBe(stored);
      expect(shownRotation(stored, false)).toBe(stored);
    }
  });

  it('maps dialog angles to stored values and back', () => {
    expect(degreesToRotation(45, false)).toBe(45);
    expect(degreesToRotation(90, false)).toBe(90);
    expect(degreesToRotation(-1, false)).toBe(91);
    expect(degreesToRotation(-45, false)).toBe(135);
    expect(degreesToRotation(-90, false)).toBe(180);
    expect(degreesToRotation(-120, false)).toBe(180);
    expect(degreesToRotation(30, true)).toBe(VERTICAL_TEXT);
    expect(rotationToDegrees(135)).toBe(-45);
    expect(rotationToDegrees(180)).toBe(-90);
    expect(rotationToDegrees(60)).toBe(60);
    expect(rotationToDegrees(VERTICAL_TEXT)).toBe(0);
  });
});

describe('Format Cells', () => {
  it('stores a clockwise angle as textRotation 91–180, mirrored right to left', async () => {
    const sent = open();
    await page('Alignment');
    fireEvent.change(input('rotation'), { target: { value: '-45' } });
    ok();
    await waitFor(() => expect(sent).toEqual([format({ rotation: 135 })]));
    cleanup();
    const mirrored = open({ rotation: 45 }, true);
    await page('Alignment');
    expect(input('rotation').value).toBe('-45');
    fireEvent.keyDown(input('dial'), { key: 'PageUp' });
    ok();
    await waitFor(() => expect(mirrored).toEqual([format({ rotation: 30 })]));
  });

  it('stacks letters, shrinks, and does not shrink wrapped text', async () => {
    const sent = open({ rotation: 30 });
    await page('Alignment');
    fireEvent.click(input('vertical'));
    fireEvent.click(input('shrink'));
    ok();
    await waitFor(() => expect(sent).toEqual([format({ rotation: 255, shrink: true })]));
    fireEvent.click(input('wrap'));
    expect(input('shrink').disabled).toBe(true);
  });

  it('shows what differs empty and leaves it alone', async () => {
    const sent = open({ fontName: null, fontSize: null, bold: null, strike: null, fill: null });
    await page('Font');
    expect(input('font').value).toBe('');
    expect(input('style').value).toBe('');
    expect(input('strike').indeterminate).toBe(true);
    fireEvent.click(input('superscript'));
    ok();
    await waitFor(() => expect(sent).toEqual([format({ vertAlign: 'superscript' })]));
  });

  it('sets single sides, takes them away, and closes without a change', async () => {
    const sent = open();
    await page('Border');
    fireEvent.click(input('line-double'));
    fireEvent.click(input('edge-top'));
    fireEvent.click(input('edge-diagonalUp'));
    fireEvent.click(input('edge-diagonalUp'));
    ok();
    await waitFor(() =>
      expect(sent).toEqual([
        format({}, [
          { edge: 'top', style: 'double', color: '' },
          { edge: 'diagonalUp', style: '', color: '' },
        ]),
      ]),
    );
    cleanup();
    const none = open({ hasRows: false, hasCols: false });
    await page('Border');
    expect(input('preset-inside').disabled).toBe(true);
    ok();
    await new Promise((r) => setTimeout(r, 0));
    expect(none).toEqual([]);
  });

  it('fills with a pattern and a gradient', async () => {
    const sent = open();
    await page('Fill');
    fireEvent.click(input('pattern-lightUp'));
    ok();
    await waitFor(() => expect(sent).toEqual([format({ fillPattern: 'lightUp' })]));
    fireEvent.click(input('effects'));
    fireEvent.click(await screen.findByTestId('fill-effects-corner'));
    fireEvent.click(screen.getByTestId('fill-effects-variant-3'));
    fireEvent.click(screen.getByTestId('fill-effects-ok'));
    ok();
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toMatchObject({
      patch: { gradient: { path: true, inner: [1, 0, 1, 0] } },
    });
  });

  it('asks before values are lost in a merge', async () => {
    const sent = open();
    await page('Alignment');
    fireEvent.click(input('merge'));
    ok();
    fireEvent.click(await screen.findByTestId('format-cells-merge-warning-ok'));
    await waitFor(() =>
      expect(sent).toEqual([{ cmd: 'merge', sheet: 0, range: AT, center: false }]),
    );
  });

  it('builds number formats and refuses a code that cannot be read', async () => {
    const sent = open();
    fireEvent.change(await screen.findByTestId('format-cells-category'), {
      target: { value: 'number' },
    });
    fireEvent.click(input('separator'));
    fireEvent.change(input('negative'), { target: { value: '3' } });
    await waitFor(() => expect(input('sample').textContent).toBe('<#,##0.00_);[Red](#,##0.00)>'));
    ok();
    await waitFor(() => expect(sent).toEqual([format({ numFmt: '#,##0.00_);[Red](#,##0.00)' })]));
    fireEvent.change(input('category'), { target: { value: 'custom' } });
    fireEvent.change(screen.getByTestId('numfmt-code'), { target: { value: 'bad' } });
    ok();
    expect(await screen.findByTestId('format-cells-problem')).toBeTruthy();
    expect(sent).toHaveLength(1);
  });

  it('reads back every code it builds', () => {
    for (const category of ['number', 'currency', 'accounting', 'percentage'] as const) {
      for (const negative of category === 'number' || category === 'currency'
        ? [0, 1, 2, 3]
        : [0]) {
        for (const symbol of category === 'currency' || category === 'accounting'
          ? // Without a symbol a currency code is one of the number category.
            SYMBOLS.filter((x) => x !== '' || category === 'accounting')
          : ['']) {
          const s = { category, decimals: 3, separator: true, negative, symbol, type: '' };
          expect(settingsOf(codeOf(s), 'vi-VN')).toEqual(s);
        }
      }
    }
    expect(settingsOf('0.0" kg"', 'en-US')).toMatchObject({ category: 'custom', type: '0.0" kg"' });
    expect(settingsOf('dd/mm/yyyy', 'en-US').category).toBe('date');
  });
});
