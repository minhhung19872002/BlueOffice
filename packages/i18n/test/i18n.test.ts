import { describe, expect, it } from 'vitest';
import { createI18n, formatNumber, resources } from '../src';
import enSource from '../src/locales/en-US.json?raw';
import viSource from '../src/locales/vi-VN.json?raw';

const LANGS = ['vi-VN', 'en-US'] as const;
const sources: Record<(typeof LANGS)[number], string> = { 'vi-VN': viSource, 'en-US': enSource };

function keys(obj: object, prefix = ''): string[] {
  return Object.entries(obj).flatMap(([k, v]) =>
    v && typeof v === 'object' ? keys(v as object, `${prefix}${k}.`) : [`${prefix}${k}`],
  );
}

describe('i18n', () => {
  it('vi-VN and en-US define exactly the same keys', () => {
    const vi = keys(resources['vi-VN'].translation).sort();
    const en = keys(resources['en-US'].translation).sort();
    expect(vi).toEqual(en);
    expect(vi.length).toBeGreaterThan(40);
  });

  it('has no duplicate top-level sections (a later one would silently replace the first)', () => {
    for (const lang of LANGS) {
      const raw = JSON.stringify(resources[lang].translation);
      // Parsed objects cannot show duplicates: compare the section count with the source.
      const source = sources[lang].match(/^ {2}"[^"]+": /gm) ?? [];
      expect(source.length).toBe(Object.keys(JSON.parse(raw) as object).length);
    }
  });

  it('en-US keeps to the American spelling', () => {
    // ISO 32000-1 §12.5.6.3 names a review state "Cancelled", and PDF readers show it so.
    const named = ['stateCancelled'];
    const british =
      /\b\w*(centre|colour|grey|(?:organ|real|recogn|custom|optim|minim|maxim|summar|normal|initial|visual|synchron|categor|emphas|author|capital|final|general|standard|priorit|character|memor)is(?:e|ed|es|ing|ation)|analyse|behaviour|favour|neighbour|honour|labelled|labelling|cancelled|cancelling|modelling|travell|licence|catalogue|metre|artefact)\w*/i;
    const texts = (o: object, at = ''): string[] =>
      Object.entries(o).flatMap(([k, v]) =>
        v && typeof v === 'object'
          ? texts(v as object, `${at}${k}.`)
          : british.test(String(v)) && !named.includes(k)
            ? [`${at}${k}: ${String(v)}`]
            : [],
      );
    expect(texts(resources['en-US'].translation)).toEqual([]);
  });

  it('defaults to English and interpolates', () => {
    const t = createI18n();
    expect(t.language).toBe('en-US');
    expect(t.t('status.page', { current: 2, total: 5 })).toBe('Page 2 of 5');
    void t.changeLanguage('vi-VN');
    expect(t.t('status.page', { current: 2, total: 5 })).toBe('Trang 2/5');
  });

  it('formats numbers the Vietnamese way', () => {
    expect(formatNumber(1234567.5, 'vi-VN')).toBe('1.234.567,5');
    expect(formatNumber(1234567.5, 'en-US')).toBe('1,234,567.5');
  });
});

describe('cached lookups (typing latency)', () => {
  it('follows the language and leaves interpolation to i18next', async () => {
    const i = createI18n('vi-VN');
    const t = i.getFixedT(null, 'translation');
    expect(t('commands.edit.copy')).toBe('Sao chép');
    expect(t('commands.edit.copy')).toBe('Sao chép');
    expect(t('status.words', { count: 3 })).toBe('3 từ');
    expect(t('status.words', { count: 5 })).toBe('5 từ');
    expect(i.exists('commands.edit.copy')).toBe(true);
    expect(i.exists('commands.no.such')).toBe(false);
    await i.changeLanguage('en-US');
    expect(i.getFixedT(null, 'translation')('commands.edit.copy')).toBe('Copy');
    i.addResource('en-US', 'translation', 'commands.no.such', 'Later');
    expect(i.exists('commands.no.such')).toBe(true);
  });
});
