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
});
