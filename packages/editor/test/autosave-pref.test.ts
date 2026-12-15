// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest';
import {
  autosaveInterval,
  clampMinutes,
  loadAutosavePref,
  saveAutosavePref,
} from '../src/autosavePref';

describe('autosave preference', () => {
  afterEach(() => localStorage.clear());
  it('uses the default until chosen, then the minutes or off', () => {
    expect(autosaveInterval(loadAutosavePref(), 15_000)).toBe(15_000);
    saveAutosavePref({ on: true, minutes: 5 });
    expect(autosaveInterval(loadAutosavePref(), 15_000)).toBe(300_000);
    saveAutosavePref({ on: false, minutes: 5 });
    expect(autosaveInterval(loadAutosavePref(), 15_000)).toBe(0);
  });
  it('keeps the minutes between 1 and 120', () => {
    expect(clampMinutes(0)).toBe(1);
    expect(clampMinutes(500)).toBe(120);
    expect(clampMinutes(Number.NaN)).toBe(10);
  });
});
