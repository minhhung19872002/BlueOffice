// @vitest-environment happy-dom
import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it } from 'vitest';
import { EditOptions, enterWay, getEditPrefs } from '../src/editPrefs';

it('sets where Enter leads and what typing adds', () => {
  render(<EditOptions />);
  expect([enterWay(false), enterWay(true)]).toEqual(['down', 'up']);
  fireEvent.change(screen.getByTestId('edit-option-enterWay'), { target: { value: 'right' } });
  expect([enterWay(false), enterWay(true)]).toEqual(['right', 'left']);
  fireEvent.click(screen.getByTestId('edit-option-enterMoves'));
  expect(enterWay(false)).toBeNull();
  expect((screen.getByTestId('edit-option-enterWay') as HTMLSelectElement).disabled).toBe(true);
  fireEvent.click(screen.getByTestId('edit-option-autoPercent'));
  expect(getEditPrefs()).toMatchObject({ autoPercent: false, autoComplete: true });
  expect(JSON.parse(localStorage.getItem('bo.sheet.edit') ?? '{}')).toMatchObject({
    enterMoves: false,
    enterWay: 'right',
  });
});
