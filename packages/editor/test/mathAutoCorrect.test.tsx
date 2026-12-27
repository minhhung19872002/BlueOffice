// @vitest-environment happy-dom
import type { AutoCorrectOptions, EditCommand, EditResult } from '@blueoffice/platform';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { MathAutoCorrectDialog } from '../src/MathAutoCorrectDialog';

const i18n = createI18n('en-US');

const options = {
  entries: [],
  exceptions: [],
  capsExceptions: [],
  mathReplace: true,
  mathOutside: false,
  mathEntries: [{ from: '\\alpha', to: 'α' }],
  mathFunctions: ['cos', 'sin'],
} as unknown as AutoCorrectOptions;

it('keeps entries and function names the user adds and removes', async () => {
  const run = vi.fn(async (_: EditCommand) => ({ autocorrect: options }) as unknown as EditResult);
  const close = vi.fn();
  render(
    <I18nextProvider i18n={i18n}>
      <MathAutoCorrectDialog run={run} onClose={close} />
    </I18nextProvider>,
  );
  const from = await screen.findByTestId('math-autocorrect-from');
  fireEvent.change(from, { target: { value: '\\ohm' } });
  fireEvent.change(screen.getByTestId('math-autocorrect-to'), { target: { value: 'Ω' } });
  fireEvent.click(screen.getByTestId('math-autocorrect-add'));
  fireEvent.click(screen.getByRole('button', { name: 'Remove \\alpha' }));
  fireEvent.change(screen.getByTestId('math-function-name'), { target: { value: 'erf' } });
  fireEvent.click(screen.getByTestId('math-function-add'));
  fireEvent.click(screen.getByTestId('math-autocorrect-outside'));
  fireEvent.click(screen.getByTestId('math-autocorrect-ok'));
  await waitFor(() => expect(close).toHaveBeenCalled());
  expect(run.mock.lastCall?.[0]).toMatchObject({
    cmd: 'autoCorrect',
    options: {
      mathOutside: true,
      mathEntries: [{ from: '\\ohm', to: 'Ω' }],
      mathFunctions: ['cos', 'erf', 'sin'],
    },
  });
});
