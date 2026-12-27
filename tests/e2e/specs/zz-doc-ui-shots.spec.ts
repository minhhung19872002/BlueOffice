import { expect, test, type Page } from '../test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { newDocument, save, tab } from './docShapes';
import { insertDocTable } from './docRibbon';

const out = 'test-results/shots';
mkdirSync(out, { recursive: true });
const log: string[] = [];

async function step(name: string, f: () => Promise<void>) {
  try {
    await f();
    log.push(`ok ${name}`);
  } catch (e) {
    log.push(`FAILED ${name}: ${String(e).slice(0, 400)}`);
  }
  writeFileSync(`${out}/log.txt`, log.join('\n'));
}
const shot = (page: Page, name: string) => page.screenshot({ path: `${out}/${name}.png` });
const cmd = (page: Page, id: string) =>
  page
    .locator(`[data-testid="${id}-menu"], [data-command="${id}"]`)
    .first()
    .click({ timeout: 8000 });
const esc = async (page: Page) => {
  await page.keyboard.press('Escape');
  await page.waitForTimeout(200);
};
/** Dialog `id` opened from tab `t` by command `c`, photographed, closed. */
const dialog = (page: Page, name: string, t: string, c: () => Promise<void>, id: string) =>
  step(name, async () => {
    await tab(page, t).click();
    await c();
    await expect(page.getByTestId(id)).toBeVisible({ timeout: 8000 });
    await page.waitForTimeout(400);
    await page.getByTestId(id).screenshot({ path: `${out}/${name}.png` });
    await esc(page);
  });

test('pictures of the BlueDoc dialogs and a document made with them', async ({ page }) => {
  test.setTimeout(240_000);
  await newDocument(page);
  const line = async (text: string, key?: string) => {
    if (key) await page.keyboard.press(key);
    await page.keyboard.insertText(text);
    await page.keyboard.press('Enter');
    if (key) await page.keyboard.press('Control+Shift+n');
  };
  await page.keyboard.press('Enter');
  await line('First chapter', 'Control+Alt+1');
  await line('Text of the first chapter.');
  await line('A section of it', 'Control+Alt+2');
  await page.keyboard.insertText('Words in a theme colour');
  await page.keyboard.press('Shift+Home');
  await step('color', async () => {
    await tab(page, 'Home').click();
    await page.getByTestId('text-color').click();
    await page.waitForTimeout(500);
    await shot(page, 'color-palette');
    await page
      .getByTestId('text-color-panel')
      .locator('[data-row="theme3"]')
      .nth(5)
      .click({ timeout: 8000 });
  });
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await line('Second chapter', 'Control+Alt+1');
  await page.keyboard.insertText('A table follows.');
  await step('footnote', async () => {
    await tab(page, 'References').click();
    await page.locator('[data-command="references.noteDialog"]').first().click({ timeout: 8000 });
    await expect(page.getByTestId('footnote-dialog')).toBeVisible();
    await page.getByTestId('note-format').selectOption({ index: 1 });
    await page.waitForTimeout(300);
    await page.getByTestId('footnote-dialog').screenshot({ path: `${out}/footnote.png` });
    await page.getByTestId('footnote-insert').click();
    await page.waitForTimeout(500);
    await page.keyboard.insertText('A note numbered as the dialog says.');
    await shot(page, 'footnote-page');
    await esc(page);
  });
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await step('table', async () => {
    await tab(page, 'Insert').click();
    await insertDocTable(page, 2, 3);
    for (const w of ['Name', 'Amount', 'Pear', '12', 'Apple', '7']) {
      await page.keyboard.insertText(w);
      await page.keyboard.press('Tab');
    }
    await page.keyboard.press('Shift+Tab');
    await tab(page, 'Table Design').click();
    await page.getByTestId('table-styles').click({ timeout: 8000 });
    await page.waitForTimeout(500);
    await shot(page, 'table-gallery');
    await page.locator('[data-table-look="banner-accent1"]').click({ timeout: 8000 });
    await page.waitForTimeout(500);
  });
  await dialog(
    page,
    'caption',
    'References',
    () => cmd(page, 'references.insertCaption'),
    'caption-dialog',
  );
  await step('caption-insert', async () => {
    await tab(page, 'References').click();
    await cmd(page, 'references.insertCaption');
    await page.getByTestId('caption-label').selectOption({ label: 'Table' });
    await page.getByTestId('caption-text').click();
    await page.keyboard.press('End');
    await page.keyboard.insertText(' Fruit');
    await page.getByTestId('caption-insert').click();
    await page.waitForTimeout(500);
  });
  await page.keyboard.press('Control+Home');
  await dialog(
    page,
    'toc-dialog',
    'References',
    async () => {
      await cmd(page, 'references.insertToc');
      await page.waitForTimeout(400);
      await shot(page, 'toc-gallery');
      await page.locator('[data-command="references.customToc"]').click({ timeout: 8000 });
    },
    'toc-dialog',
  );
  await step('toc', async () => {
    await cmd(page, 'references.insertToc');
    await page.locator('[data-toc-design]').first().click({ timeout: 8000 });
    await page.waitForTimeout(800);
  });
  await dialog(
    page,
    'toc-update',
    'References',
    () => cmd(page, 'references.updateToc'),
    'toc-update',
  );
  await dialog(page, 'link', 'Insert', () => cmd(page, 'insert.link'), 'doc-link-dialog');
  await page.keyboard.press('Control+End');
  await dialog(page, 'sort', 'Home', () => cmd(page, 'format.sort'), 'sort-text-dialog');
  await step('save', async () => {
    writeFileSync(`${out}/doc-ui.docx`, await save(page));
  });
  await page.keyboard.press('Control+Home');
  await page.waitForTimeout(500);
  await page.setViewportSize({ width: 1100, height: 1400 });
  await page.waitForTimeout(1500);
  await page
    .locator('canvas')
    .first()
    .screenshot({ path: `${out}/page.png` });
  await shot(page, 'app');
  expect(log.filter((l) => l.startsWith('FAILED'))).toEqual([]);
});
