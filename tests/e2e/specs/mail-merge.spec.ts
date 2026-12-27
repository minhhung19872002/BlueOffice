import { expect, test, type Page } from '../test';
import { openDocMenu, runDocCommand } from './docRibbon';

// DOC-MERGE-001: recipients from a CSV, fields, a silent rule shown in the text and in the
// list of rules, preview, and the merged document.

const page1 = (page: Page) => page.locator('.bo-page[data-page="1"]');
const mirror = (page: Page) => page.getByTestId('doc-a11y-mirror');

const CSV = 'Ten,Tinh\nAn,Huế\nBình,Hà Nội\nChi,Huế\n';

async function start(page: Page) {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Gửi thư' }).click();
  const chooser = page.waitForEvent('filechooser');
  await runDocCommand(page, 'mailings.selectRecipients');
  await (
    await chooser
  ).setFiles({ name: 'khach.csv', mimeType: 'text/csv', buffer: Buffer.from(CSV) });
}

/** Rules › Skip Record If: the province is Hà Nội. */
async function skipHanoi(page: Page) {
  await openDocMenu(page, 'mailings.rules', 'mergeWrite');
  await page.locator('[data-command="mailings.rule.skipIf"]:visible').click();
  await page.getByTestId('merge-rule-field').selectOption('Tinh');
  await page.getByTestId('merge-rule-value').fill('Hà Nội');
  await page.getByTestId('merge-rule-ok').click();
  await expect(page.getByTestId('merge-rule-ok')).toBeHidden();
}

test('mail merge: fields, a visible rule, preview and the merged document', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await start(page);
  await expect(page.locator('[data-command="mailings.preview"]:visible')).toBeEnabled();
  await skipHanoi(page);
  // The rule has no text of its own: a mark shows where it is.
  await expect(page1(page)).toHaveAttribute('data-rules', '1');

  await page.keyboard.insertText('Gửi ');
  await openDocMenu(page, 'mailings.insertField', 'mergeWrite');
  await page.locator('[data-command="mailings.field.Ten"]:visible').click();
  // The text for screen readers names a field an object.
  const field = mirror(page).locator('[role="img"]');
  await expect(field).toHaveCount(1);

  // Preview: the first record that is not skipped, then the next one.
  const record = page.getByTestId('merge-record');
  await page.locator('[data-command="mailings.preview"]:visible').click();
  await expect(record).toHaveValue('1');
  await expect(page1(page)).not.toHaveAttribute('data-rules', '1');
  await page.locator('[data-command="mailings.preview"]:visible').click();
  await expect(page1(page)).toHaveAttribute('data-rules', '1');

  await openDocMenu(page, 'mailings.finish', 'mergeFinish');
  const opened = page.context().waitForEvent('page');
  await page.locator('[data-command="mailings.mergeDocument"]:visible').click();
  const merged = await opened;
  // One page per record: the skipped one has none.
  await expect(merged.locator('.bo-page')).toHaveCount(2);
  await expect(page1(merged)).toHaveAttribute('data-rendered', 'true');
  await expect(mirror(merged)).toContainText('Gửi An');
  await expect(mirror(merged)).toContainText('Gửi Chi');
  await expect(mirror(merged)).not.toContainText('Gửi Bình');
  // The main document stays, with its rule and its field.
  await expect(page1(page)).toHaveAttribute('data-rules', '1');
  expect(errors).toEqual([]);
});

test('mail merge: a typed list, its entries and a directory', async ({ page }) => {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Gửi thư' }).click();
  await openDocMenu(page, 'mailings.start', 'mergeData');
  await page.locator('[data-command="mailings.kind.directory"]:visible').click();
  await runDocCommand(page, 'mailings.newList');
  const list = page.getByTestId('merge-list');
  await list.locator('[data-cell="0-1"]').fill('An');
  await list.getByTestId('merge-list-new').click();
  await list.locator('[data-cell="1-1"]').fill('Bình');
  const download = page.waitForEvent('download');
  await list.getByTestId('merge-list-ok').click();
  expect((await download).suggestedFilename()).toMatch(/\.csv$/);
  await expect(list).toHaveCount(0);
  await openDocMenu(page, 'mailings.insertField', 'mergeWrite');
  await page.locator('[data-command="mailings.field.Tên"]:visible').click();
  await openDocMenu(page, 'mailings.finish', 'mergeFinish');
  await expect(page.locator('[data-command="mailings.finishEmail"]:visible')).toBeDisabled();
  const opened = page.context().waitForEvent('page');
  await page.locator('[data-command="mailings.finishDocument"]:visible').click();
  await page.getByTestId('merge-finish-ok').click();
  const merged = await opened;
  // The records follow each other on one page.
  await expect(mirror(merged)).toContainText('Bình');
  await expect(mirror(merged)).toContainText('An');
  await expect(merged.locator('.bo-page')).toHaveCount(1);
});

test('mail merge: the list of rules goes to a rule and removes it', async ({ page }) => {
  await start(page);
  await skipHanoi(page);
  await openDocMenu(page, 'mailings.rules', 'mergeWrite');
  await page.locator('[data-command="mailings.showRules"]:visible').click();
  const items = page.getByTestId('merge-rules-item');
  await expect(items).toHaveCount(1);
  await expect(items.first()).toContainText('SKIPIF');
  await page.getByTestId('merge-rules-remove').click();
  await expect(items).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page1(page)).toHaveAttribute('data-rules', '0');
});
