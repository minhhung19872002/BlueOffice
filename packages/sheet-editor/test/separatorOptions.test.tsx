// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { getSeparatorsPref, setSeparatorsPref } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';
import { SeparatorOptions } from '../src/separatorOptions';

afterEach(() => {
  cleanup();
  setSeparatorsPref(null);
});

const show = () =>
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <SeparatorOptions system={{ decimal: '.', thousands: ',' }} />
    </I18nextProvider>,
  );
const field = (part: string) => screen.getByTestId<HTMLInputElement>(`separator-${part}`);
const type = (part: string, value: string) => fireEvent.change(field(part), { target: { value } });

it('shows the separators of the system until it is told otherwise', () => {
  show();
  expect(field('decimal').value).toBe('.');
  expect(field('thousands').value).toBe(',');
  expect(field('decimal').disabled).toBe(true);
});

it('takes own separators once both are usable, and remembers them', () => {
  show();
  fireEvent.click(screen.getByTestId('separators-system'));
  expect(getSeparatorsPref()).toEqual({ decimal: '.', thousands: ',' });
  // The same sign twice: nothing changes until the second field is another one.
  type('decimal', ',');
  expect(screen.getByRole('alert').textContent).not.toBe('');
  expect(getSeparatorsPref()?.decimal).toBe('.');
  type('thousands', '.');
  expect(screen.queryByRole('alert')).toBeNull();
  expect(getSeparatorsPref()).toEqual({ decimal: ',', thousands: '.' });
  expect(JSON.parse(localStorage.getItem('bo.separators')!)).toEqual(getSeparatorsPref());
  type('decimal', '5');
  expect(getSeparatorsPref()?.decimal).toBe(',');
  fireEvent.click(screen.getByTestId('separators-system'));
  expect(getSeparatorsPref()).toBeNull();
  expect(field('decimal').value).toBe('.');
});
