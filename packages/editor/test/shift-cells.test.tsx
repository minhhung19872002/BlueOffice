// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ShiftCellsDialog } from '../src/ShiftCellsDialog';

afterEach(cleanup);

const i18n = createI18n('en-US');
function open(insert: boolean) {
  const run = vi.fn(async () => null);
  const onClose = vi.fn();
  render(
    <I18nextProvider i18n={i18n}>
      <ShiftCellsDialog insert={insert} run={run} onClose={onClose} />
    </I18nextProvider>,
  );
  return { run, onClose };
}

describe('Insert Cells and Delete Cells', () => {
  it('deletes to the left unless told otherwise', () => {
    const { run, onClose } = open(false);
    fireEvent.click(screen.getByTestId('shift-cells-ok'));
    expect(run).toHaveBeenCalledWith({ cmd: 'tableEdit', edit: { kind: 'deleteCell' } });
    expect(onClose).toHaveBeenCalled();
  });

  it('inserts downwards, or a whole row', () => {
    const { run } = open(true);
    fireEvent.click(screen.getByTestId('shift-cells-ok'));
    expect(run).toHaveBeenLastCalledWith({ cmd: 'tableEdit', edit: { kind: 'insertCellDown' } });
    fireEvent.click(screen.getByTestId('shift-cells-row'));
    fireEvent.click(screen.getByTestId('shift-cells-ok'));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'tableEdit',
      edit: { kind: 'insertRow', below: false },
    });
  });
});
