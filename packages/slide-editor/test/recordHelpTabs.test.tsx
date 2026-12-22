import { createI18n } from '@blueoffice/i18n';
import type { RibbonItem, RibbonTab } from '@blueoffice/ui';
import type { ReactNode } from 'react';
import { describe, expect, it } from 'vitest';
import { SLIDE_LESSONS, helpTab, recordTab } from '../src/recordHelpTabs';
import type { RibbonContext } from '../src/ribbonTabs';

const context = {
  t: ((key: string) => key) as RibbonContext['t'],
  item: ((id: string, label: string, icon: ReactNode) => ({
    id,
    label,
    icon,
    onSelect: () => undefined,
  })) as unknown as RibbonContext['item'],
} as RibbonContext;

const ids = (tab: RibbonTab) => tab.groups.map((g) => g.items.map((i: RibbonItem) => i.id));
const all = { capture: true, record: true, updates: true };
const none = { capture: false, record: false, updates: false };

describe('Record and Help tabs', () => {
  it('Record: the show, the screen, clips and saving', () => {
    expect(ids(recordTab(context, all))).toEqual([
      ['show.recordFromCurrent'],
      ['insert.screenshot'],
      ['insert.screenRecording', 'insert.video', 'insert.audio'],
      ['file.saveAsShow', 'file.exportVideo'],
    ]);
  });

  it('what the host cannot do is left out, not greyed', () => {
    expect(ids(recordTab(context, none)).flat()).not.toContain('insert.screenshot');
    expect(ids(recordTab(context, none)).flat()).not.toContain('insert.screenRecording');
    expect(ids(helpTab(context, none))).toEqual([
      ['help.search', 'options.shortcuts', 'help.training'],
    ]);
    expect(ids(helpTab(context, all)).flat()).toContain('file.checkUpdates');
  });

  it('every step of the lessons has its text in both languages', () => {
    for (const lang of ['vi-VN', 'en-US'] as const) {
      const i18n = createI18n(lang);
      for (const [lesson, steps] of Object.entries(SLIDE_LESSONS))
        for (const key of ['title', ...steps.map((s) => s.replaceAll('.', '_'))])
          expect(i18n.exists(`training.lessons.${lesson}.${key}`), `${lesson}.${key}`).toBe(true);
    }
  });
});
