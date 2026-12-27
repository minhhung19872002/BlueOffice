import { expect, it } from 'vitest';
import { localNow } from '../src/web/localNow';

it('counts the time on the local clock', () => {
  const at = new Date('2026-12-27T22:30:00Z');
  // 05:30 of the next day in Vietnam (UTC+7).
  at.getTimezoneOffset = () => -420;
  expect(new Date(localNow(at)).toISOString()).toBe('2026-12-28T05:30:00.000Z');
});
