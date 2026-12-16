// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest';
import { loadDesignDefaults, saveDesignDefaults } from '../src/designDefaults';

describe('design defaults', () => {
  afterEach(() => localStorage.clear());
  it('keeps the chosen design and ignores an empty or broken one', () => {
    expect(loadDesignDefaults()).toBeNull();
    saveDesignDefaults({ theme: 'slate', styleSet: null, documentStyleSet: 'capital' });
    expect(loadDesignDefaults()).toEqual({
      theme: 'slate',
      styleSet: null,
      documentStyleSet: 'capital',
    });
    saveDesignDefaults({ theme: null, styleSet: null, documentStyleSet: null });
    expect(loadDesignDefaults()).toBeNull();
    localStorage.setItem('bluedoc.design.default', '{oops');
    expect(loadDesignDefaults()).toBeNull();
  });

  it('keeps theme colours and fonts picked apart, drops malformed ones', () => {
    const colors = Array.from({ length: 12 }, (_, i) => `00000${i.toString(16)}`.slice(-6));
    saveDesignDefaults({
      theme: null,
      styleSet: null,
      documentStyleSet: null,
      colors,
      major: 'Georgia',
      minor: 'Verdana',
    });
    expect(loadDesignDefaults()).toEqual({
      theme: null,
      styleSet: null,
      documentStyleSet: null,
      colors,
      major: 'Georgia',
      minor: 'Verdana',
    });
    localStorage.setItem(
      'bluedoc.design.default',
      JSON.stringify({ colors: ['red', 'blue'], major: 'Georgia' }),
    );
    expect(loadDesignDefaults()).toBeNull();
  });
});
