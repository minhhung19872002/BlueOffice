import { expect, test, type Page } from '../test';
import { mkdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { clickNew } from './sheetFile';
import { openPresentation } from './slideRibbon';
import { readZip } from './zip';

// Unsaved changes: the question before they are lost, and what is still being typed goes into
// the saved file.

const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');
const pictures = process.env.SAFE_SAVE_PICTURES;

async function picture(page: Page, name: string) {
  if (!pictures) return;
  mkdirSync(pictures, { recursive: true });
  await page.screenshot({ path: join(pictures, `safe-save-${name}.png`) });
}

/** Tries to leave the page as closing its tab does; whether the browser would ask. */
const asksOnClose = (page: Page) =>
  page.evaluate(() => {
    const e = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(e);
    return e.defaultPrevented;
  });

async function openSheet(page: Page) {
  await page.goto('/sheet');
  await expect(page.getByRole('tab', { name: 'Sheet1' })).toBeVisible();
  await expect(page.locator('[data-app="sheet"]')).toHaveAttribute('aria-busy', 'false');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
}

/** The parts of the file the next save downloads. */
async function savedBy(page: Page, act: () => Promise<void>) {
  const download = page.waitForEvent('download');
  await act();
  return readZip(readFileSync(await (await download).path()));
}
const text = (parts: Map<string, Buffer>, name: string) => parts.get(name)?.toString('utf8') ?? '';

test('the browser asks before a changed document, workbook or presentation is closed', async ({
  page,
}) => {
  await openSheet(page);
  expect(await asksOnClose(page)).toBe(false);
  await page.keyboard.type('12');
  expect(await asksOnClose(page)).toBe(true);
  await page.keyboard.press('Enter');
  expect(await asksOnClose(page)).toBe(true);

  await page.goto('/slide');
  await openPresentation(page, deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \//);
  expect(await asksOnClose(page)).toBe(false);
  await page.getByTestId('notes-editor').click();
  await page.keyboard.insertText('Nhớ chào khán giả');
  expect(await asksOnClose(page)).toBe(true);

  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  expect(await asksOnClose(page)).toBe(false);
  await page.keyboard.insertText('Xin chào');
  await expect.poll(() => asksOnClose(page)).toBe(true);
});

test('BlueSheet: New asks; Cancel, Save and Don’t save do what they say', async ({ page }) => {
  await openSheet(page);
  const root = page.locator('[data-app="sheet"]');
  const seq = async () => Number(await root.getAttribute('data-load-seq'));
  const dialog = page.getByTestId('unsaved-dialog');
  // Nothing changed: no question.
  const first = await seq();
  await clickNew(page);
  await expect.poll(seq).toBeGreaterThan(first);
  await expect(root).toHaveAttribute('aria-busy', 'false');
  await expect(dialog).toHaveCount(0);

  await page.getByLabel('Ô đang nhập').focus();
  await page.keyboard.type('Doanh thu');
  await page.keyboard.press('Enter');
  const second = await seq();
  await clickNew(page);
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Lưu', exact: true })).toBeFocused();
  await expect(dialog.getByRole('button', { name: 'Không lưu', exact: true })).toBeVisible();
  await picture(page, 'sheet-new');
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await seq()).toBe(second);
  expect(await asksOnClose(page)).toBe(true);

  // Save writes the file, then the new workbook opens.
  await page.getByLabel('Ô đang nhập').focus();
  await clickNew(page);
  const parts = await savedBy(page, () => page.getByTestId('unsaved-save').click());
  expect(text(parts, 'xl/sharedStrings.xml') + text(parts, 'xl/worksheets/sheet1.xml')).toContain(
    'Doanh thu',
  );
  await expect.poll(seq).toBeGreaterThan(second);
  await expect(root).toHaveAttribute('aria-busy', 'false');
  expect(await asksOnClose(page)).toBe(false);

  await page.getByLabel('Ô đang nhập').focus();
  await page.keyboard.type('nháp');
  await page.keyboard.press('Enter');
  const third = await seq();
  await clickNew(page);
  await page.getByTestId('unsaved-discard').click();
  await expect.poll(seq).toBeGreaterThan(third);
  expect(await asksOnClose(page)).toBe(false);
});

test('BlueSheet: Ctrl+S and the Save button save the cell being typed', async ({ page }) => {
  await openSheet(page);
  await page.keyboard.type('đang gõ');
  let parts = await savedBy(page, () => page.keyboard.press('Control+s'));
  expect(text(parts, 'xl/sharedStrings.xml') + text(parts, 'xl/worksheets/sheet1.xml')).toContain(
    'đang gõ',
  );
  await expect.poll(() => asksOnClose(page)).toBe(false);
  await page.getByLabel('Ô đang nhập').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.type('gõ tiếp');
  parts = await savedBy(page, () => page.locator('[data-command="qat:file.save"]').click());
  expect(text(parts, 'xl/sharedStrings.xml') + text(parts, 'xl/worksheets/sheet1.xml')).toContain(
    'gõ tiếp',
  );
});

test('BlueSlide: Ctrl+S in the notes saves them; New asks about unsaved changes', async ({
  page,
}) => {
  await page.goto('/slide');
  await openPresentation(page, deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \//);
  const notes = page.getByTestId('notes-editor');
  await notes.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText('Ghi chú chưa rời ô');
  const parts = await savedBy(page, () => page.keyboard.press('Control+s'));
  const all = [...parts].filter(([n]) => n.startsWith('ppt/notesSlides/notesSlide'));
  expect(all.map(([, b]) => b.toString('utf8')).join('')).toContain('Ghi chú chưa rời ô');
  await expect.poll(() => asksOnClose(page)).toBe(false);
  await expect(notes).toBeFocused();

  await page.keyboard.insertText(' — thêm');
  await page.getByTestId('thumb-1').click();
  await page.keyboard.press('Control+n');
  const dialog = page.getByTestId('unsaved-dialog');
  await expect(dialog).toContainText('slide-text-bullets.pptx');
  await picture(page, 'slide-new');
  await page.getByTestId('unsaved-cancel').click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId('thumb-1')).toBeVisible();
  expect(await asksOnClose(page)).toBe(true);
});

test('BlueSlide: views, panes, zoom and settings alone never bring the question', async ({
  page,
}) => {
  await page.goto('/slide');
  await openPresentation(page, deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \//);
  const run = async (id: string) => {
    await page.locator(`[data-command="${id}"]`).first().click();
    // The answer of the engine is in before the page is asked.
    await expect(page.getByTestId('slide-status')).toBeVisible();
    await page.waitForTimeout(150);
    expect(await asksOnClose(page), id).toBe(false);
  };
  await page.getByRole('tab', { name: 'Xem', exact: true }).click();
  // On and off again; none of them is written to the file.
  for (const id of ['view.ruler', 'view.gridlines', 'view.guides', 'view.notes'])
    for (let i = 0; i < 2; i++) await run(id);
  for (const id of ['view.outline', 'view.sorter', 'view.notesPage', 'view.normal']) await run(id);
  await run('view.slideMaster');
  await run('master.close');

  // Another slide, a selection, its pane, the zoom.
  await page.getByTestId('thumb-2').click();
  await page.getByTestId('slide-overlay').click({ position: { x: 200, y: 80 } });
  await page.keyboard.press('Alt+F10');
  await expect(page.getByTestId('selection-pane')).toBeVisible();
  await page.keyboard.press('Alt+F10');
  await page.getByTestId('status-zoom-slider').focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByTestId('slide-stage')).toHaveAttribute('data-zoomed', 'true');
  expect(await asksOnClose(page)).toBe(false);

  // A new presentation opens without a question.
  await page.getByTestId('thumb-1').click();
  await page.keyboard.press('Control+n');
  await expect(page.getByTestId('thumb-2')).toHaveCount(0);
  await expect(page.getByTestId('unsaved-dialog')).toHaveCount(0);
});

test('BlueDoc: New asks; the title bar does not say saved while the question is open', async ({
  page,
}) => {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const dialog = page.getByTestId('unsaved-dialog');
  const text = page.getByTestId('doc-a11y-mirror');
  // Nothing changed: no question.
  await page.keyboard.press('Control+n');
  await expect(page.getByTestId('caret')).toBeVisible();
  await expect(dialog).toHaveCount(0);

  await page.keyboard.insertText('Bản thảo');
  await page.keyboard.press('Control+n');
  await expect(dialog).toBeVisible();
  await expect(page.getByTestId('save-state')).toHaveText('Chưa lưu');
  await picture(page, 'doc-new');
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(text).toContainText('Bản thảo');

  await page.keyboard.press('Control+n');
  const parts = await savedBy(page, () => page.getByTestId('unsaved-save').click());
  expect(parts.get('word/document.xml')?.toString('utf8')).toContain('Bản thảo');
  await expect(text).not.toContainText('Bản thảo');
  expect(await asksOnClose(page)).toBe(false);
});

/** File › Close. */
async function clickClose(page: Page) {
  await page.getByTestId('file-tab').click();
  const screen = page.getByTestId('backstage');
  await screen.getByRole('navigation').getByRole('button', { name: 'Đóng', exact: true }).click();
  await expect(screen).toHaveCount(0);
}

/** Don't Save, and the app starts again. */
const discardAndReload = (page: Page) =>
  Promise.all([page.waitForEvent('load'), page.getByTestId('unsaved-discard').click()]);

test('File › Close asks, then the app is there without the document', async ({ page }) => {
  const dialog = page.getByTestId('unsaved-dialog');
  // The browser's own question would be one too many.
  page.on('dialog', (d) => {
    throw new Error(`asked again: ${d.type()}`);
  });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Bỏ đi');
  await clickClose(page);
  await page.getByTestId('unsaved-cancel').click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Bỏ đi');
  await clickClose(page);
  await picture(page, 'doc-close');
  await discardAndReload(page);
  await expect(page.getByTestId('new-document')).toBeVisible();
  await expect(page.getByTestId('caret')).toHaveCount(0);
  await expect(page.getByTestId('recovery')).toHaveCount(0);

  await openSheet(page);
  await page.keyboard.type('nháp');
  await clickClose(page);
  await expect(dialog).toBeVisible();
  await discardAndReload(page);
  await expect(dialog).toHaveCount(0);
  await expect(page.locator('[data-app="sheet"]')).toHaveAttribute('aria-busy', 'false');
  await expect.poll(() => asksOnClose(page)).toBe(false);

  await page.goto('/slide');
  await openPresentation(page, deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \//);
  await page.getByTestId('notes-editor').click();
  await page.keyboard.insertText('Ghi chú');
  await clickClose(page);
  await expect(page.getByTestId('save-state')).toHaveText('Chưa lưu');
  await discardAndReload(page);
  await expect(page.getByTestId('thumb-2')).toHaveCount(0);
  expect(await asksOnClose(page)).toBe(false);
});
