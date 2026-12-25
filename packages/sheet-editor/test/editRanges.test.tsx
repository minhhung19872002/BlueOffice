// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { ProtectedRangeInfo, SecurityCommand } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EditRangesDialog } from '../src/editRanges';

afterEach(cleanup);

describe('Allow Edit Ranges', () => {
  it('adds, refuses and deletes ranges through the engine', async () => {
    let ranges: ProtectedRangeInfo[] = [];
    const run = vi.fn((cmd: SecurityCommand) => {
      if (cmd.cmd === 'addProtectedRange') {
        if (cmd.sqref === 'nope') return Promise.resolve({ error: 'bad' });
        ranges = [
          ...ranges,
          {
            name: cmd.name,
            sqref: cmd.sqref,
            hasPassword: !!cmd.password,
            hasSecurityDescriptor: false,
            unlocked: !cmd.password,
          },
        ];
      }
      if (cmd.cmd === 'removeProtectedRange') ranges = ranges.filter((r) => r.name !== cmd.name);
      return Promise.resolve({ ranges });
    });
    const onProtect = vi.fn();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <EditRangesDialog
          sheet={2}
          selectionRef="B2:C3"
          run={run}
          message={(e) => `refused: ${e}`}
          onProtect={onProtect}
          onClose={() => undefined}
        />
      </I18nextProvider>,
    );
    fireEvent.click(screen.getByTestId('edit-ranges-new'));
    expect((screen.getByTestId('edit-range-name') as HTMLInputElement).value).toBe('Range1');
    const ref = screen.getByTestId('edit-range-ref') as HTMLInputElement;
    expect(ref.value).toBe('B2:C3');
    fireEvent.change(ref, { target: { value: 'nope' } });
    fireEvent.click(screen.getByTestId('edit-range-add'));
    expect((await screen.findByRole('alert')).textContent).toBe('refused: bad');
    fireEvent.change(ref, { target: { value: '=$B$2:$C$3' } });
    fireEvent.click(screen.getByTestId('edit-range-add'));
    await screen.findByText('Range1: B2:C3');
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'addProtectedRange',
      sheet: 2,
      name: 'Range1',
      sqref: 'B2:C3',
      password: '',
    });
    fireEvent.click(screen.getByTestId('edit-ranges-delete'));
    await waitFor(() => expect(screen.queryByText('Range1: B2:C3')).toBeNull());
    fireEvent.click(screen.getByTestId('edit-ranges-protect'));
    expect(onProtect).toHaveBeenCalled();
  });
});
