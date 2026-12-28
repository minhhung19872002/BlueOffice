// @vitest-environment happy-dom
/** The buttons of the PivotTable tabs, PivotTable Options and Show Report Filter Pages. */
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { PivotInfo, PivotLabels, SheetHost } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  axisFields,
  canGroupField,
  detailFields,
  pivotPart,
  registerPivotCommands,
} from '../src/pivotCommands';
import { PivotDetailDialog, PivotOptionsDialog, PivotPagesDialog } from '../src/pivotOptions';

afterEach(cleanup);

const option = (over = {}) => ({
  subtotal: true,
  subtotalTop: false,
  blankRow: false,
  repeatLabels: false,
  hidden: [] as number[],
  ...over,
});
const report = (over: Partial<PivotInfo> = {}) =>
  ({
    index: 2,
    name: 'Report1',
    location: { r0: 4, c0: 0, r1: 9, c1: 3 },
    area: { r0: 2, c0: 0, r1: 9, c1: 3 },
    dataArea: { r0: 5, c0: 1, r1: 9, c1: 3 },
    fields: ['Area', 'Kind', 'Qty', 'Year'].map((name) => ({ name, items: [], formula: null })),
    rows: [0, 1],
    cols: [-2],
    values: [{ field: 2, function: 'sum' }],
    filters: [{ field: 3, items: [1] }],
    layout: 'compact',
    rowGrandTotals: true,
    colGrandTotals: false,
    fieldOptions: [option(), option({ hidden: [2] }), option(), option()],
    fieldFilters: [],
    options: {
      showDrill: true,
      showHeaders: false,
      mergeItem: false,
      indent: 1,
      pageWrap: 0,
      pageOverThenDown: false,
      showError: false,
      errorCaption: '',
      showMissing: true,
      missingCaption: '',
      altText: '',
      altTextSummary: '',
    },
    style: null,
    dataOnRows: false,
    ...over,
  }) as unknown as PivotInfo;
const labels = {} as PivotLabels;

function commands(p: PivotInfo) {
  type S = { sheet: number; pivot: number | null };
  const list = new Map<
    string,
    {
      run: (s: S) => Promise<unknown>;
      isEnabled?: (s: S) => boolean;
      isChecked?: (s: S) => boolean;
    }
  >();
  const exec = vi.fn(async () => ({}));
  const select = vi.fn();
  const openPages = vi.fn();
  registerPivotCommands<S>((id, run, extra) => list.set(id, { run, ...extra }), {
    active: p,
    now: async () => p,
    exec: exec as never,
    labels,
    select,
    openPages,
  });
  const s = { sheet: 1, pivot: p.index };
  return {
    exec,
    select,
    openPages,
    run: (id: string) => list.get(id)!.run(s),
    on: (id: string) => list.get(id)!.isEnabled?.(s) ?? true,
    checked: (id: string) => list.get(id)!.isChecked?.(s) ?? false,
  };
}

describe('the commands of a report', () => {
  it('leave the values field and the innermost fields alone', () => {
    expect(axisFields(report())).toEqual([0, 1]);
    expect(axisFields(report(), true)).toEqual([0]);
  });

  it('set the subtotals of the outer fields', async () => {
    const c = commands(report());
    expect(['Hide', 'Bottom', 'Top'].map((x) => c.checked(`pivot.subtotals${x}`))).toEqual([
      false,
      true,
      false,
    ]);
    await c.run('pivot.subtotalsTop');
    expect(c.exec).toHaveBeenCalledWith(
      expect.objectContaining({
        cmd: 'pivotUpdate',
        sheet: 1,
        index: 2,
        rows: [0, 1],
        fieldOptions: [{ field: 0, subtotal: true, subtotalTop: true }],
      }),
    );
    expect(commands(report({ rows: [0] })).on('pivot.subtotalsTop')).toBe(true);
  });

  it('switch the grand totals of rows and columns', async () => {
    const c = commands(report());
    expect(c.checked('pivot.grandRows')).toBe(true);
    expect(c.checked('pivot.grandOn')).toBe(false);
    await c.run('pivot.grandColumns');
    expect(c.exec).toHaveBeenCalledWith(
      expect.objectContaining({ rowGrandTotals: false, colGrandTotals: true }),
    );
  });

  it('show and hide the buttons and the headers', async () => {
    const c = commands(report());
    expect([c.checked('pivot.drillButtons'), c.checked('pivot.fieldHeaders')]).toEqual([
      true,
      false,
    ]);
    await c.run('pivot.fieldHeaders');
    expect(c.exec).toHaveBeenCalledWith(
      expect.objectContaining({
        options: expect.objectContaining({ showHeaders: true, indent: 1 }),
      }),
    );
  });

  it('clear the filters or the whole report', async () => {
    const c = commands(report());
    await c.run('pivot.clearFilters');
    expect(c.exec).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filters: [{ field: 3 }],
        fieldOptions: [{ field: 1, hidden: [] }],
      }),
    );
    await c.run('pivot.clearAll');
    expect(c.exec).toHaveBeenLastCalledWith(
      expect.objectContaining({ rows: [], cols: [], values: [], filters: [] }),
    );
    const bare = report({ filters: [], fieldOptions: [] });
    expect(commands(bare).on('pivot.clearFilters')).toBe(false);
    expect(commands(bare).on('pivot.showPages')).toBe(false);
  });

  it('select parts of the report', async () => {
    expect(pivotPart(report(), 'labels')).toEqual({ r0: 5, c0: 0, r1: 9, c1: 0 });
    expect(pivotPart(report(), 'labelsValues')).toEqual({ r0: 5, c0: 0, r1: 9, c1: 3 });
    expect(pivotPart(report({ dataArea: null } as never), 'values')).toBeNull();
    const c = commands(report());
    await c.run('pivot.selectAll');
    expect(c.select).toHaveBeenCalledWith({ r0: 2, c0: 0, r1: 9, c1: 3 });
  });
});

describe('the dialogs of a report', () => {
  const show = (Dialog: typeof PivotOptionsDialog, exec = vi.fn(async () => ({}))) => {
    const close = vi.fn();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <Dialog
          host={{ exec } as unknown as SheetHost}
          sheet={1}
          pivot={report()}
          labels={labels}
          onClose={close}
          onDone={async () => undefined}
        />
      </I18nextProvider>,
    );
    return { exec, close };
  };

  it('send the options of every page and the new name', async () => {
    const { exec, close } = show(PivotOptionsDialog);
    fireEvent.change(screen.getByTestId('pivot-opt-name'), { target: { value: 'Areas' } });
    fireEvent.change(screen.getByTestId('pivot-opt-indent'), { target: { value: '500' } });
    fireEvent.click(screen.getByTestId('pivot-opt-showError'));
    fireEvent.change(screen.getByTestId('pivot-opt-errorCaption'), { target: { value: '?' } });
    fireEvent.click(screen.getByTestId('pivot-options-tab-display'));
    fireEvent.click(screen.getByTestId('pivot-opt-showDrill'));
    fireEvent.click(screen.getByTestId('pivot-options-tab-alt'));
    fireEvent.change(screen.getByTestId('pivot-opt-altText'), { target: { value: 'Sales' } });
    fireEvent.click(screen.getByTestId('pivot-options-ok'));
    await waitFor(() => expect(close).toHaveBeenCalled());
    expect(exec).toHaveBeenCalledWith(
      expect.objectContaining({
        cmd: 'pivotUpdate',
        name: 'Areas',
        options: expect.objectContaining({
          indent: 127,
          showError: true,
          errorCaption: '?',
          showDrill: false,
          altText: 'Sales',
        }),
      }),
    );
  });

  it('say that a name is taken', async () => {
    const { close } = show(
      PivotOptionsDialog,
      vi.fn(async () => Promise.reject(new Error('a pivot table with this name already exists'))),
    );
    fireEvent.change(screen.getByTestId('pivot-opt-name'), { target: { value: 'Other' } });
    fireEvent.click(screen.getByTestId('pivot-options-ok'));
    expect((await screen.findByRole('alert')).textContent).toContain('has this name');
    expect(close).not.toHaveBeenCalled();
  });

  it('make a sheet for every item of the filter picked', async () => {
    const { exec, close } = show(PivotPagesDialog);
    fireEvent.click(screen.getByTestId('pivot-pages-ok'));
    await waitFor(() => expect(close).toHaveBeenCalled());
    expect(exec).toHaveBeenCalledWith(
      expect.objectContaining({ cmd: 'pivotShowPages', sheet: 1, index: 2, field: 3 }),
    );
  });

  it('add a field below the innermost one; a report filter moves there', async () => {
    expect(detailFields(report())).toEqual([2, 3]);
    const { exec, close } = show((p) => <PivotDetailDialog {...p} axis="rows" />);
    fireEvent.change(screen.getByTestId('pivot-detail-field'), { target: { value: '3' } });
    fireEvent.click(screen.getByTestId('pivot-detail-ok'));
    await waitFor(() => expect(close).toHaveBeenCalled());
    expect(exec).toHaveBeenCalledWith(
      expect.objectContaining({ cmd: 'pivotUpdate', rows: [0, 1, 3], cols: [-2], filters: [] }),
    );
  });
});

describe('Group Field', () => {
  const p = (field: object) =>
    report({
      fields: [{ name: 'a', formula: null, derived: false, group: null, ...field }] as never,
    });
  it('takes dates and numbers, not texts or calculated fields', () => {
    expect(canGroupField(p({ date: true }), 0)).toBe(true);
    expect(canGroupField(p({ numbers: true }), 0)).toBe(true);
    expect(canGroupField(p({ numbers: false }), 0)).toBe(false);
    expect(canGroupField(p({ numbers: true, formula: 'a+1' }), 0)).toBe(false);
    expect(canGroupField(p({ group: { by: 'discrete' } }), 0)).toBe(false);
  });
});
