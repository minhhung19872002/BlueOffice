// @vitest-environment happy-dom
import enUS from '../../i18n/src/locales/en-US.json';
import type { EditCommand, EditResult, MathSection } from '@blueoffice/platform';
import { hasIcon } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DocRibbonContext } from '../src/docRibbonTabs';
import { EquationSymbols, equationTab, StructurePanel } from '../src/EquationTab';
import { SYMBOL_SETS } from '../src/equationSymbols';

// CORE-MATH-011: the groups of the Equation tab, its structure menus and symbols.

afterEach(cleanup);

const item = (id: string, labelKey: string) => ({ id, label: labelKey, onSelect: () => {} });
const context = (edit: Partial<EditResult>) =>
  ({
    t: (k: string) => k,
    item,
    state: { doc: {}, edit },
    exec: () => {},
    query: async () => null,
    runFocus: async () => null,
  }) as unknown as DocRibbonContext;

describe('equationTab', () => {
  it('has the groups of the word processor, every button with an icon', () => {
    const tab = equationTab(context({}));
    expect(tab.groups.map((g) => g.id)).toEqual([
      'equationEdit',
      'equationConvert',
      'equationSymbols',
      'equationStructures',
    ]);
    const items = tab.groups.flatMap((g) => g.items);
    for (const i of items) if (!i.render) expect(hasIcon(i.iconName ?? ''), i.id).toBe(true);
    expect(tab.groups[3]?.items.filter((i) => i.size === 'large').map((i) => i.id)).toEqual([
      'equation.fraction',
      'equation.script',
      'equation.radical',
      'equation.integral',
      'equation.largeOperator',
    ]);
  });

  it('shows the linear form in use and ordinary text', () => {
    const checked = (edit: object) =>
      equationTab(context(edit as EditResult))
        .groups.flatMap((g) => g.items)
        .filter((i) => i.checked)
        .map((i) => i.id);
    expect(checked({ equation: { latex: false } })).toEqual(['equation.unicode']);
    expect(checked({ equation: { latex: true }, math: { text: true } })).toEqual([
      'equation.latex',
      'equation.text',
    ]);
  });
});

describe('structures', () => {
  it('lists the sections of the engine and inserts the one picked', async () => {
    const structures: MathSection[] = [
      {
        id: 'fractions',
        items: [
          { id: 'fraction/fractions/0', name: 'stacked', what: '' },
          { id: 'fraction/fractions/1', name: 'formula', what: 'dy/dx' },
        ],
      },
    ];
    const run = vi.fn(async (_: EditCommand) => null);
    const close = vi.fn();
    render(
      <StructurePanel
        gallery="fraction"
        columns={4}
        query={async () => ({ structures }) as EditResult}
        run={run}
        close={close}
      />,
    );
    const buttons = await screen.findAllByRole('menuitem');
    expect(buttons.map((b) => b.dataset.structure)).toEqual([
      'fraction/fractions/0',
      'fraction/fractions/1',
    ]);
    fireEvent.click(buttons[1]!);
    expect(close).toHaveBeenCalled();
    expect(run).toHaveBeenCalledWith({ cmd: 'mathStructure', id: 'fraction/fractions/1' });
  });
});

describe('symbols', () => {
  it('has a title for every set and no symbol twice', () => {
    expect(Object.keys(SYMBOL_SETS)).toEqual(Object.keys(enUS.equation.symbolSets));
    for (const [id, symbols] of Object.entries(SYMBOL_SETS)) {
      expect(new Set(symbols).size, id).toBe(symbols.length);
      expect(symbols.length, id).toBeGreaterThan(10);
    }
  });

  it('inserts from the strip', () => {
    const insert = vi.fn();
    render(<EquationSymbols onInsert={insert} disabled={false} />);
    const strip = screen.getByTestId('equation-strip');
    expect(strip.querySelectorAll('[data-symbol]')).toHaveLength(20);
    fireEvent.click(strip.querySelector('[data-symbol="∞"]')!);
    expect(insert).toHaveBeenCalledWith('∞');
  });
});
