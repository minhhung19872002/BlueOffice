import { describe, expect, it } from 'vitest';
import { resources } from '@blueoffice/i18n';

const sources = import.meta.glob<string>('../src/**/*.{ts,tsx}', {
  query: '?raw',
  import: 'default',
  eager: true,
});

function has(key: string): boolean {
  let at: unknown = resources['en-US'].translation;
  for (const part of key.split('.')) at = (at as Record<string, unknown> | undefined)?.[part];
  return at !== undefined;
}

describe('texts of the slide editor', () => {
  // The two languages are compared with each other in packages/i18n; a key missing from both shows
  // as its own name on the ribbon.
  it('every key written out in the code has a text', () => {
    const used = new Set<string>();
    for (const code of Object.values(sources))
      for (const m of code.matchAll(/\bt\(\s*'(\w+(?:\.\w+)+)'/g)) if (m[1]) used.add(m[1]);
    expect(used.size).toBeGreaterThan(500);
    expect([...used].filter((k) => !has(k) && !has(`${k}_other`))).toEqual([]);
  });
});
