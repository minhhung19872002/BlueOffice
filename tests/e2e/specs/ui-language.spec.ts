import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// The interface speaks one language: English unless the person chose Vietnamese. Each app is
// opened in both; every ribbon tab, the menus and galleries of its buttons, the File screen
// and the common dialogs are read (texts, accessible names, tooltips, placeholders):
// * no key of the locale files is shown as it is (`commands.edit.copy`),
// * English: no Vietnamese letters; both: no text that only the other locale has.
// packages/ui/test/ui-language.test.ts checks the source; this is what reaches the screen.

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
type Tree = { [key: string]: string | Tree };
const leaves = (o: Tree): string[] =>
  Object.values(o).flatMap((v) => (typeof v === 'string' ? [v] : leaves(v)));
const tree = (l: string) =>
  JSON.parse(readFileSync(join(root, `packages/i18n/src/locales/${l}.json`), 'utf8')) as Tree;
const LOCALES = { 'en-US': tree('en-US'), 'vi-VN': tree('vi-VN') };
const VALUES = {
  'en-US': new Set(leaves(LOCALES['en-US'])),
  'vi-VN': new Set(leaves(LOCALES['vi-VN'])),
};
type Lang = keyof typeof LOCALES;

const VIETNAMESE = /[ăâđêôơưàáảãạằắẳẵặầấẩẫậèéẻẽẹềếểễệìíỉĩịòóỏõọồốổỗộờớởỡợùúủũụừứửữựỳýỷỹỵ]/iu;
const KEY = new RegExp(`(^|\\s)(${Object.keys(LOCALES['en-US']).join('|')})(\\.[A-Za-z][\\w-]*)+$`);

/** Texts in the other language on purpose. */
const ALLOWED: Record<Lang, RegExp> = {
  // The language itself, the currency, the decree and the Vietnamese documents it governs
  // (their English names keep the Vietnamese one in brackets); single letters of the symbols.
  'en-US':
    /^\p{L}$|Tiếng Việt|₫|NĐ-CP|\((công văn|quyết định|tờ trình|biên bản|hợp đồng|báo cáo|giấy mời|kế hoạch|Nơi nhận|Chữ ký|Quốc hiệu|Kính gửi|Căn cứ)\)/u,
  // Names stored in the files: styles of the document, the master and its layouts.
  'vi-VN':
    /^(English|Normal|No Spacing|Heading \d|Title|Subtitle|Strong|Emphasis|Quote|List Paragraph|Title Slide|Blank)$/,
};

/** Every visible text of the page outside the document: texts, names, tooltips. */
async function texts(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    // The document itself and its accessibility mirror; text marked as another language.
    const skip =
      'canvas, script, style, [data-testid$="a11y-mirror"], [data-testid="sheet-a11y-grid"], .bo-page, [data-ui-language="any"]';
    const out = new Set<string>();
    const add = (s: string | null) => {
      const v = s?.replace(/\s+/g, ' ').trim();
      if (v) out.add(v);
    };
    const visit = (el: Element) => {
      if (el.matches(skip)) return;
      if (!el.checkVisibility({ visibilityProperty: true })) return;
      for (const a of ['aria-label', 'title', 'placeholder', 'alt', 'aria-description'])
        add(el.getAttribute(a));
      for (const n of el.childNodes) {
        if (n.nodeType === Node.TEXT_NODE) add(n.textContent);
        else if (n.nodeType === Node.ELEMENT_NODE) visit(n as Element);
      }
    };
    visit(document.body);
    add(document.title);
    return [...out];
  });
}

class Reader {
  readonly problems = new Map<string, string>();
  seen = 0;
  constructor(
    readonly page: Page,
    readonly lang: Lang,
  ) {}

  async read(where: string): Promise<void> {
    const own = VALUES[this.lang];
    const other = VALUES[this.lang === 'en-US' ? 'vi-VN' : 'en-US'];
    for (const s of await texts(this.page)) {
      this.seen++;
      const wrong =
        KEY.test(s) ||
        ((this.lang === 'en-US' && VIETNAMESE.test(s)) || (other.has(s) && !own.has(s))
          ? !ALLOWED[this.lang].test(s)
          : false);
      if (wrong && !this.problems.has(s)) this.problems.set(s, where);
    }
  }

  check(): void {
    test.info().annotations.push({ type: 'texts read', description: String(this.seen) });
    const list = [...this.problems].map(([s, where]) => `[${where}] ${s.slice(0, 160)}`);
    expect(list, list.join('\n')).toEqual([]);
    expect(this.seen).toBeGreaterThan(1000);
  }
}

/** Dialogs opened from the ribbon, by command (the ones a new file enables). */
const DIALOGS: Record<string, string[]> = {
  doc: [
    'format.fontDialog',
    'edit.replace',
    'insert.link',
    'insert.bookmark',
    'insert.onlineVideo',
    'insert.chart',
    'insert.smartArt',
    'insert.dateTime',
    'insert.field',
    'insert.symbol',
    'references.caption',
    'references.crossReference',
    'review.wordCount',
    'review.language',
    'view.zoomDialog',
  ],
  sheet: [
    'format.fontTab',
    'insert.link',
    'insert.chart',
    'insert.pivotTable',
    'insert.table',
    'formulas.insertFunction',
    'formulas.nameManager',
    'data.sort',
    'data.textToColumns',
    'data.validation',
    'data.consolidate',
    'review.protectSheet',
    'view.zoomDialog',
  ],
  slide: [
    'insert.link',
    'insert.chart',
    'insert.smartArt',
    'insert.headerFooter',
    'insert.symbol',
    'design.slideSize',
    'show.setup',
    'show.customShows',
    'view.zoomDialog',
    'view.gridSettings',
  ],
};

const OPEN = '[role=dialog]:visible, [role=menu]:visible, [role=listbox]:visible';

/** Closes what is open (menus, dialogs, panes over the page). */
async function dismiss(page: Page): Promise<void> {
  for (let i = 0; i < 4 && (await page.locator(OPEN).count()) > 0; i++) {
    await page.keyboard.press('Escape');
    await page.waitForTimeout(120);
  }
  // A panel that stays open beside the document (symbols) has its own button.
  const close = page
    .locator('[role=dialog]:visible')
    .getByRole('button', { name: /^(Close|Đóng)$/ });
  if ((await close.count()) > 0) await close.last().click();
}

async function walk(r: Reader, app: 'doc' | 'sheet' | 'slide'): Promise<void> {
  const { page } = r;
  await r.read(`${app} window`);
  const tabs = page.locator(
    '[role=tablist][data-testid=ribbon-tabs] [role=tab], [data-testid=ribbon] [role=tab]',
  );
  const done = new Set<string>();
  const names = await tabs.count();
  expect(names).toBeGreaterThan(5);
  for (let i = 0; i < names; i++) {
    const tab = tabs.nth(i);
    if (!(await tab.isVisible())) continue;
    const name = (await tab.innerText()).trim();
    await tab.click();
    await page.waitForTimeout(150);
    await r.read(`${app} › ${name}`);
    // Menus and galleries of the tab's buttons, groups the ribbon folded.
    const openers = page.locator(
      '[role=tabpanel][data-state=active] :is([data-testid$="-menu"], [data-testid$="-gallery"], [data-testid^="ribbon-group-"])',
    );
    const ids = await openers.evaluateAll((els) =>
      els
        .filter((e) => e.checkVisibility() && !e.matches(':disabled, [aria-disabled=true]'))
        .map((e) => e.getAttribute('data-testid')!),
    );
    for (const id of new Set(ids)) {
      const b = page.locator(`[role=tabpanel][data-state=active] [data-testid="${id}"]`).first();
      if (!(await b.isVisible())) continue;
      await b.click({ timeout: 5_000 });
      await page.waitForTimeout(150);
      await r.read(`${app} › ${name} › ${id}`);
      await dismiss(page);
    }
    for (const id of DIALOGS[app]!) {
      if (done.has(id)) continue;
      const b = page
        .locator(`[role=tabpanel][data-state=active] [data-command="${id}"]:visible`)
        .first();
      if ((await b.count()) === 0 || !(await b.isEnabled())) continue;
      done.add(id);
      await b.click();
      await page.waitForTimeout(500);
      await r.read(`${app} dialog ${id}`);
      await dismiss(page);
    }
  }
  test.info().annotations.push({ type: 'dialogs read', description: [...done].join(' ') });
  // The walk is worth something: most dialogs were found and read.
  expect(done.size, [...done].join(' ')).toBeGreaterThanOrEqual(5);

  // The File screen: each of its pages.
  await page.getByTestId('file-tab').click();
  const screen = page.getByTestId('backstage');
  await expect(screen).toBeVisible();
  const pages = screen.getByRole('navigation').getByRole('button');
  const n = await pages.count();
  for (let i = 0; i < n; i++) {
    if (!(await screen.isVisible())) break;
    // Close would leave the file; the pages say which one is shown.
    const label = (await pages.nth(i).innerText()).trim();
    if (/^(Close|Đóng|Save|Lưu)$/.test(label) || !(await pages.nth(i).isEnabled())) continue;
    await pages.nth(i).click();
    await page.waitForTimeout(250);
    await r.read(`${app} › File › ${label}`);
  }
  await page.keyboard.press('Escape');
}

async function open(page: Page, app: 'doc' | 'sheet' | 'slide', lang: Lang): Promise<void> {
  if (lang === 'en-US')
    await page.addInitScript(() => localStorage.removeItem('blueoffice.language'));
  await page.goto(`/${app}`);
  await expect(page.locator('html')).toHaveAttribute('lang', lang === 'en-US' ? 'en' : 'vi');
}

for (const lang of ['en-US', 'vi-VN'] as const) {
  test(`BlueDoc speaks ${lang} only`, async ({ page }) => {
    test.setTimeout(600_000);
    const r = new Reader(page, lang);
    await open(page, 'doc', lang);
    await expect(page.getByTestId('new-document')).toBeVisible();
    await r.read('doc start screen');
    await page.getByTestId('new-document').click();
    await expect(page.getByTestId('caret')).toBeVisible();
    await page.keyboard.insertText('123');
    await walk(r, 'doc');
    r.check();
  });

  test(`BlueSheet speaks ${lang} only`, async ({ page }) => {
    test.setTimeout(600_000);
    const r = new Reader(page, lang);
    await open(page, 'sheet', lang);
    await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
    await walk(r, 'sheet');
    r.check();
  });

  test(`BlueSlide speaks ${lang} only`, async ({ page }) => {
    test.setTimeout(600_000);
    const r = new Reader(page, lang);
    await open(page, 'slide', lang);
    await r.read('slide start screen');
    await page.getByTestId('new-presentation').click();
    await expect(page.getByTestId('slide-overlay')).toBeVisible();
    await walk(r, 'slide');
    r.check();
  });
}

test('English: numbers are typed and shown with a decimal point', async ({ page }) => {
  await open(page, 'sheet', 'en-US');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const cell = page.getByTestId('sheet-a11y-grid');
  await page.keyboard.type('1.5');
  await page.keyboard.press('Enter');
  await page.keyboard.type('=A1*3');
  await page.keyboard.press('Enter');
  await expect(cell).toContainText('4.5');
});

for (const app of ['sheet', 'slide'] as const) {
  test(`${app}: File › Options switches the language and the choice is remembered`, async ({
    page,
  }) => {
    await page.goto(`/${app}`);
    await page.getByTestId('file-tab').click();
    const screen = page.getByTestId('backstage');
    await screen.getByRole('button', { name: 'Tùy chọn', exact: true }).click();
    await screen.locator('[data-command="view.toggleLanguage"]').click();
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.getByTestId('file-tab')).toHaveText('File');
    await page.reload();
    await expect(page.getByTestId('file-tab')).toHaveText('File');
  });
}
