// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, ValidationRules } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { boxNames, DataValidationDialog, EMPTY_RULE } from '../src/DataValidationDialog';
import { EntryQuestion } from '../src/entryQuestion';
import { pickedRef, type PickRange } from '../src/rangePick';

afterEach(cleanup);

const i18n = createI18n('en-US');
const WHOLE = { ...EMPTY_RULE, kind: 'whole', formula1: '1', formula2: '9', prompt: 'One to nine' };

function open(found: ValidationRules, answers: object[] = [{ ok: true }], pick?: PickRange) {
  const sent: SheetCommand[] = [];
  const onClose = vi.fn();
  const host = {
    exec: async (cmd: SheetCommand) => {
      if (cmd.cmd === 'validationRules') return found;
      sent.push(cmd);
      return answers.shift() ?? { ok: true };
    },
  } as unknown as SheetHost;
  render(
    <I18nextProvider i18n={i18n}>
      <DataValidationDialog
        host={host}
        sheet={0}
        ranges={[{ r0: 0, c0: 0, r1: 4, c1: 0 }]}
        active={{ row: 0, col: 0 }}
        onClose={onClose}
        onDone={() => {}}
        fail={(e) => {
          throw e;
        }}
        {...(pick ? { pick } : {})}
      />
    </I18nextProvider>,
  );
  return { sent, onClose };
}
const input = (id: string) => screen.getByTestId<HTMLInputElement>(id);

describe('Data Validation', () => {
  it('opens on the rule of the selection and sends back what was not touched', async () => {
    const { sent, onClose } = open({ coverage: 'all', rule: WHOLE });
    expect((await screen.findByTestId<HTMLSelectElement>('dv-kind')).value).toBe('whole');
    expect(input('dv-source2').value).toBe('9');
    fireEvent.change(input('dv-source2'), { target: { value: '12' } });
    fireEvent.click(input('dv-same'));
    fireEvent.click(screen.getByTestId('dv-ok'));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent).toEqual([
      {
        cmd: 'setValidationRule',
        sheet: 0,
        ranges: [{ r0: 0, c0: 0, r1: 4, c1: 0 }],
        row: 0,
        col: 0,
        spec: { ...WHOLE, formula2: '12' },
        same: true,
        confirmed: false,
      },
    ]);
  });

  it('asks before a rule of some cells goes to all', async () => {
    open({ coverage: 'part', rule: WHOLE });
    fireEvent.click(await screen.findByTestId('dv-ask-yes'));
    expect(input('dv-kind').value).toBe('whole');
    expect(input('dv-same').disabled).toBe(false);
    cleanup();
    open({ coverage: 'part', rule: WHOLE });
    fireEvent.click(await screen.findByTestId('dv-ask-no'));
    expect(input('dv-kind').value).toBe('none');
    expect(input('dv-same').disabled).toBe(true);
    cleanup();
    const { onClose } = open({ coverage: 'mixed', rule: WHOLE });
    fireEvent.click(await screen.findByTestId('dv-ask-cancel'));
    expect(onClose).toHaveBeenCalled();
  });

  it('shows every page and clears them together', async () => {
    const { sent } = open({
      coverage: 'all',
      rule: { ...WHOLE, promptTitle: 'P', errorTitle: 'E', error: 'No', errorStyle: 'warning' },
    });
    await screen.findByTestId('dv-kind');
    fireEvent.click(screen.getByTestId('dv-tab-input'));
    expect(input('dv-promptTitle').value).toBe('P');
    expect(input('dv-prompt').value).toBe('One to nine');
    fireEvent.click(input('dv-show-input'));
    expect(input('dv-prompt').disabled).toBe(true);
    fireEvent.click(screen.getByTestId('dv-tab-error'));
    expect(input('dv-style').value).toBe('warning');
    expect(input('dv-errorTitle').value).toBe('E');
    fireEvent.click(screen.getByTestId('dv-clear'));
    expect(input('dv-error').value).toBe('');
    fireEvent.click(screen.getByTestId('dv-ok'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ spec: EMPTY_RULE });
  });

  it('stays open on a wrong value and goes back to its box', async () => {
    const { sent, onClose } = open({ coverage: 'all', rule: WHOLE }, [
      { ok: false, problem: 'order', field: 'formula2' },
      { ok: false, problem: 'error', field: 'formula1' },
      { ok: true },
    ]);
    fireEvent.click(await screen.findByTestId('dv-ok'));
    fireEvent.click(await screen.findByTestId('dv-problem-ok'));
    await waitFor(() => expect(document.activeElement).toBe(input('dv-source2')));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('dv-ok'));
    fireEvent.click(await screen.findByTestId('dv-problem-yes'));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent.at(-1)).toMatchObject({ confirmed: true });
  });

  it('takes a list source from the sheet', async () => {
    const pick = vi.fn(async () => '=$C$1:$C$3');
    open({ coverage: 'none', rule: null }, [], pick);
    fireEvent.change(await screen.findByTestId('dv-kind'), { target: { value: 'list' } });
    fireEvent.click(screen.getByRole('button', { name: /Select a range on the sheet/ }));
    await waitFor(() => expect(input('dv-source').value).toBe('=$C$1:$C$3'));
    expect(pick).toHaveBeenCalledWith('Source', '', false);
    const at = { r0: 0, c0: 2, r1: 2, c1: 2 };
    expect(pickedRef(at, 'Data', 'Data')).toBe('=$C$1:$C$3');
    expect(pickedRef(at, 'My data', 'Data')).toBe("='My data'!$C$1:$C$3");
  });

  it('names the boxes after the kind and comparison', () => {
    expect(boxNames('date', 'between')).toEqual(['startDate', 'endDate']);
    expect(boxNames('time', 'equal')).toEqual(['time', null]);
    expect(boxNames('textLength', 'lessThan')).toEqual(['max', null]);
    expect(boxNames('list', 'between')).toEqual(['source', null]);
    expect(boxNames('none', 'between')).toEqual([null, null]);
  });

  it('asks what to do with an entry that breaks the rule', () => {
    const answer = vi.fn();
    for (const [style, buttons] of [
      ['stop', ['edit', 'drop']],
      ['warning', ['keep', 'edit', 'drop']],
      ['information', ['keep', 'drop']],
    ] as const) {
      render(
        <I18nextProvider i18n={i18n}>
          <EntryQuestion asked={{ refused: { title: 'T', message: 'M', style }, answer }} />
        </I18nextProvider>,
      );
      for (const b of buttons) fireEvent.click(screen.getByTestId(`dv-entry-${b}`));
      expect(answer.mock.calls.splice(0).map((c) => c[0])).toEqual(buttons);
      cleanup();
    }
  });
});
