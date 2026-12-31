// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { focusBack } from '../src/focusBack';

it('the Enter that ends a box does not reach the document as a character', async () => {
  const box = document.body.appendChild(document.createElement('input'));
  let done: Promise<unknown> = Promise.resolve();
  let focused = 0;
  box.addEventListener('keydown', () => {
    done = focusBack(Promise.resolve(1), () => void (focused += 1));
  });
  const enter = new KeyboardEvent('keydown', { key: 'Enter', cancelable: true, bubbles: true });
  // The test's DOM keeps no `window.event`.
  Object.defineProperty(window, 'event', { value: enter, configurable: true });
  box.dispatchEvent(enter);
  Object.defineProperty(window, 'event', { value: undefined, configurable: true });
  await done;
  expect(enter.defaultPrevented).toBe(true);
  expect(focused).toBeGreaterThan(0);
  box.remove();
});
