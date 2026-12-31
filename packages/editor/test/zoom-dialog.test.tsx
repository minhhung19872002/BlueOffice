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
  // The sheets drop from a picture; Esc closes only them.
  expect(document.querySelector('[data-pages]')).toBeNull();
  fireEvent.click(screen.getByTestId('zoom-many'));
  fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
  expect(document.querySelector('[data-pages]')).toBeNull();
  expect(screen.getByTestId('zoom-dialog')).not.toBeNull();
  fireEvent.click(screen.getByTestId('zoom-many'));
  const sheet = document.querySelector('[data-pages="3x2"]')!;
  fireEvent.mouseEnter(sheet);
  expect(document.querySelectorAll('[data-on]')).toHaveLength(6);
  fireEvent.click(sheet);
  expect((screen.getByTestId('zoom-manyPages') as HTMLInputElement).checked).toBe(true);
  ok();
  expect(onApply).toHaveBeenLastCalledWith({ kind: 'pages', across: 3, down: 2 });
});
