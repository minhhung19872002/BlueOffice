// @vitest-environment happy-dom
import { fireEvent, render, screen } from '@testing-library/react';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { describe, expect, it, vi } from 'vitest';
import { TableMenu } from '../src/TableMenu';

describe('Insert › Table menu', () => {
  it('inserts the size clicked, runs a command and lists the quick tables', () => {
    const insert = vi.fn();
    const quick = vi.fn();
    const close = vi.fn();
    const draw = vi.fn();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <TableMenu
          close={close}
          entries={[{ id: 'table.draw', label: 'Draw Table', icon: null, onSelect: draw }]}
          onInsert={insert}
          onQuick={quick}
        />
      </I18nextProvider>,
    );
    const grid = screen.getByTestId('table-grid');
    expect(grid.querySelectorAll('[data-cell]').length).toBe(80);
    fireEvent.focus(grid.querySelector('[data-cell="5x2"]')!);
    expect(screen.getByTestId('table-grid-title').textContent).toBe('5x2 Table');
    fireEvent.click(grid.querySelector('[data-cell="5x2"]')!);
    expect(insert).toHaveBeenCalledWith(5, 2);
    expect(close).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Draw Table' }));
    expect(draw).toHaveBeenCalled();
    expect(document.querySelector('[data-quick-table]')).toBeNull();
    fireEvent.click(screen.getByTestId('quick-tables'));
    fireEvent.click(document.querySelector('[data-quick-table="calendar"]')!);
    expect(quick).toHaveBeenCalledWith('calendar');
  });
});
