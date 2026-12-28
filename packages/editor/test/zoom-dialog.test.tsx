// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { ZoomDialog } from '../src/ZoomDialog';

afterEach(cleanup);

it('zooms to a percentage, the text, or several whole pages', () => {
  const onApply = vi.fn();
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <ZoomDialog zoom={1.3} onApply={onApply} onClose={() => {}} />
    </I18nextProvider>,
  );
  const ok = () => fireEvent.click(screen.getByTestId('zoom-ok'));
  ok();
  expect(onApply).toHaveBeenLastCalledWith({ kind: 'percent', zoom: 1.3 });
  fireEvent.click(screen.getByTestId('zoom-75'));
  expect((screen.getByTestId('zoom-percent') as HTMLInputElement).value).toBe('75%');
  ok();
  expect(onApply).toHaveBeenLastCalledWith({ kind: 'percent', zoom: 0.75 });
  fireEvent.click(screen.getByTestId('zoom-textWidth'));
  ok();
  expect(onApply).toHaveBeenLastCalledWith({ kind: 'textWidth' });
  fireEvent.click(document.querySelector('[data-pages="3x2"]')!);
  expect((screen.getByTestId('zoom-manyPages') as HTMLInputElement).checked).toBe(true);
  expect(document.querySelectorAll('[data-on]')).toHaveLength(6);
  ok();
  expect(onApply).toHaveBeenLastCalledWith({ kind: 'pages', across: 3, down: 2 });
});
