/**
 * The templates of File › New in the three apps, all made by BlueOffice: administrative documents
 * (`TemplateDialogs`), workbooks (`bo_engine::templates::sheets`) and presentation themes
 * (`bo_engine::slide_edit::master::THEMES`). The pictures come from `bo-cli templates`.
 */
import type { VariantApp } from '@blueoffice/platform';
import { TEMPLATE_THUMBNAILS, TEMPLATES } from './TemplateDialogs';

/** Workbook templates (`template` command) and their pictures in both languages. */
export const SHEET_TEMPLATES: Readonly<Record<string, { en: string; vi: string }>> = {
  budget: {
    en: new URL('../../../assets/templates/sheet/budget.en.png', import.meta.url).href,
    vi: new URL('../../../assets/templates/sheet/budget.vi.png', import.meta.url).href,
  },
  invoice: {
    en: new URL('../../../assets/templates/sheet/invoice.en.png', import.meta.url).href,
    vi: new URL('../../../assets/templates/sheet/invoice.vi.png', import.meta.url).href,
  },
  tasks: {
    en: new URL('../../../assets/templates/sheet/tasks.en.png', import.meta.url).href,
    vi: new URL('../../../assets/templates/sheet/tasks.vi.png', import.meta.url).href,
  },
  calendar: {
    en: new URL('../../../assets/templates/sheet/calendar.en.png', import.meta.url).href,
    vi: new URL('../../../assets/templates/sheet/calendar.vi.png', import.meta.url).href,
  },
  loan: {
    en: new URL('../../../assets/templates/sheet/loan.en.png', import.meta.url).href,
    vi: new URL('../../../assets/templates/sheet/loan.vi.png', import.meta.url).href,
  },
  timesheet: {
    en: new URL('../../../assets/templates/sheet/timesheet.en.png', import.meta.url).href,
    vi: new URL('../../../assets/templates/sheet/timesheet.vi.png', import.meta.url).href,
  },
};

/** Themes a presentation can start with (`newDeck` with `theme`). */
export const SLIDE_TEMPLATES: Readonly<Record<string, string>> = {
  harbor: new URL('../../../assets/templates/slide/harbor.png', import.meta.url).href,
  lotus: new URL('../../../assets/templates/slide/lotus.png', import.meta.url).href,
  bamboo: new URL('../../../assets/templates/slide/bamboo.png', import.meta.url).href,
  ember: new URL('../../../assets/templates/slide/ember.png', import.meta.url).href,
  slate: new URL('../../../assets/templates/slide/slate.png', import.meta.url).href,
};

export interface FileTemplate {
  id: string;
  /** i18n keys of its name and of what it is for. */
  name: string;
  detail?: string;
  picture: string;
}

/** The templates of `app`, their pictures in the language of the interface. */
export function templatesOf(app: VariantApp, language: string): FileTemplate[] {
  if (app === 'doc')
    return TEMPLATES.map((id) => ({
      id,
      name: `templates.${id}.name`,
      detail: `templates.${id}.description`,
      picture: TEMPLATE_THUMBNAILS[id],
    }));
  if (app === 'sheet')
    return Object.entries(SHEET_TEMPLATES).map(([id, picture]) => ({
      id,
      name: `sheetTemplates.${id}.name`,
      detail: `sheetTemplates.${id}.description`,
      picture: language.startsWith('vi') ? picture.vi : picture.en,
    }));
  return Object.entries(SLIDE_TEMPLATES).map(([id, picture]) => ({
    id,
    name: `slideEditor.design.theme.${id}`,
    picture,
  }));
}

/** The serial of today's date in a workbook (ECMA-376 Part 1, §18.17.4.1). */
export function todaySerial(now = new Date()): number {
  return Math.round(
    (Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) - Date.UTC(1899, 11, 30)) /
      86_400_000,
  );
}
