// @vitest-environment happy-dom
import { createI18n } from '@blueoffice/i18n';
import { LeaveGuard } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { useLeave } from '../src/useLeave';

afterEach(cleanup);
const i18n = createI18n('en-US');
const t = i18n.t.bind(i18n) as (key: string, o?: Record<string, unknown>) => string;

function setup() {
  const leave = new LeaveGuard();
  const save = vi.fn(async () => {});
  const Editor = () =>
    useLeave({ window: { setTitle: () => {}, openNew: async () => {}, leave } }, t, {
      name: 'Budget.xlsx',
      changed: () => true,
      save,
    }).dialog as JSX.Element | null;
  const view = render(<Editor />);
  return { leave, save, view };
}

it('asks with the name of the file; Enter saves, Esc is Cancel', async () => {
  const { leave, save } = setup();
  let answer: Promise<boolean>;
  await act(async () => {
    answer = leave.mayLeave();
  });
  const dialog = screen.getByRole('dialog', { name: 'Unsaved Changes' });
  expect(dialog.textContent).toContain('“Budget.xlsx”');
  expect(
    ['save', 'discard', 'cancel'].map((k) => screen.getByTestId(`unsaved-${k}`).textContent),
  ).toEqual(['Save', 'Don’t Save', 'Cancel']);
  expect(document.activeElement).toBe(screen.getByTestId('unsaved-save'));
  fireEvent.keyDown(dialog, { key: 'Escape' });
  await act(async () => expect(await answer).toBe(false));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(save).not.toHaveBeenCalled();

  await act(async () => {
    answer = leave.mayLeave();
  });
  await act(async () => fireEvent.click(screen.getByTestId('unsaved-discard')));
  expect(await answer!).toBe(true);
});

it('an editor that goes away answers an open question with Cancel', async () => {
  const { leave, view } = setup();
  let answer: Promise<boolean>;
  await act(async () => {
    answer = leave.mayLeave();
  });
  view.unmount();
  expect(await answer!).toBe(false);
  expect(leave.atRisk).toBe(false);
});
