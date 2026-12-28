// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest';
import { loadLastMargins, saveLastMargins } from '../src/pageDefaults';

beforeEach(() => localStorage.clear());

describe('Margins › Last Custom Setting', () => {
  it('is there once margins were typed', () => {
    expect(loadLastMargins()).toBeNull();
    saveLastMargins({ marginTop: 900, marginBottom: 800, marginLeft: 700, marginRight: 600 });
    expect(loadLastMargins()).toEqual({
      marginTop: 900,
      marginBottom: 800,
      marginLeft: 700,
      marginRight: 600,
      mirrorMargins: false,
    });
  });

  it('ignores what is no set of margins', () => {
    localStorage.setItem('bluedoc.pageSetup.lastMargins', '{"marginTop":"x"}');
    expect(loadLastMargins()).toBeNull();
  });
});
