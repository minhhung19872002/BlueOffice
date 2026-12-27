import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation, runSlideCommand, slideCommand } from './slideRibbon';

const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');

test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

async function openDeck(page: Page, path: string) {
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

async function box(page: Page, testId: string) {
  const b = await page.getByTestId(testId).first().boundingBox();
  expect(b).not.toBeNull();
  return b!;
}

/**
 * Left / top of the first selection box for `expect.poll`, NaN while there is none.
 * Must not throw: `expect.poll` fails at once when its callback throws, and a paste
 * replaces the selected shape, so the box resolved by the locator can be unmounted
 * before it is measured (`boundingBox()` is then null).
 */
async function selectionAt(page: Page, axis: 'x' | 'y'): Promise<number> {
  const b = await page.getByTestId('selection-box').first().boundingBox();
  return b ? b[axis] : Number.NaN;
}

/** Select characters [from, to) of the shape text with the keyboard. */
async function selectChars(page: Page, from: number, to: number) {
  await page.keyboard.press('Control+Home');
  for (let i = 0; i < from; i++) await page.keyboard.press('ArrowRight');
  for (let i = from; i < to; i++) await page.keyboard.press('Shift+ArrowRight');
}

test('bolds part of a shape text, copies/pastes a shape, edits a table cell, saves and reopens', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, deck);
  const bold = page.getByRole('button', { name: 'Đậm', exact: true });

  // A new slide keeps the test away from the deck's own shapes.
  await page.keyboard.press('Control+m');
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \/ \d+$/);

  // Text box: type, select "chào" and make only that bold.
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.getByRole('button', { name: 'Hộp văn bản' }).click();
  // The button arms the drawing pointer; Enter puts the object in the middle of the slide.
  await page.keyboard.press('Enter');
  const tb = await box(page, 'selection-box');
  // Home tab (bold state) before editing: the keyboard stays in the text.
  await page.getByRole('tab', { name: 'Trang đầu' }).click();
  await page.mouse.dblclick(tb.x + tb.width / 2, tb.y + tb.height / 2);
  const editor = page.getByTestId('slide-text-editor');
  await expect(editor).toBeFocused();
  await expect(page.getByTestId('text-caret')).toBeAttached();
  await page.keyboard.insertText('Xin chào Việt Nam');
  await expect(editor).toHaveValue('Xin chào Việt Nam');
  await selectChars(page, 4, 8);
  await expect(page.getByTestId('text-selection')).toHaveCount(1);
  await page.keyboard.press('Control+b');
  await expect(bold).toHaveAttribute('aria-pressed', 'true');
  await selectChars(page, 0, 3);
  await expect(bold).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('Escape');
  await expect(editor).toHaveCount(0);

  // Copy / paste the text box, still selected (a click would go into its text, or beside
  // it hit nothing): the copy lands 12 pt lower right.
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  const orig = await box(page, 'selection-box');
  await page.keyboard.press('Control+c');
  // The copy reaches the system clipboard asynchronously: wait before pasting.
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe('Xin chào Việt Nam');
  await page.keyboard.press('Control+v');
  await expect.poll(async () => (await selectionAt(page, 'x')) - orig.x).toBeGreaterThan(5);
  const pasted = await box(page, 'selection-box');
  expect(pasted.y - orig.y).toBeGreaterThan(5);
  // Move the copy away so both are visible (an arrow nudges by one grid step, 6 pt).
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowDown');

  // Table: double-click a cell and type.
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.getByRole('button', { name: 'Bảng' }).click();
  // The size grid: 3 columns × 3 rows.
  await page.getByTestId('table-size-picker').locator('[data-cell="3x3"]').click();
  // The caret stands in the first cell; Escape selects the new table (60 % of the slide width).
  await expect(page.getByTestId('slide-text-editor')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect
    .poll(async () => (await page.getByTestId('selection-box').first().boundingBox())?.width ?? 0)
    .toBeGreaterThan(500);
  // Below the text boxes.
  const t0 = await box(page, 'selection-box');
  for (let i = 0; i < 20; i++) await page.keyboard.press('ArrowDown');
  await expect.poll(async () => (await selectionAt(page, 'y')) - t0.y).toBeGreaterThan(100);
  const t = await box(page, 'selection-box');
  const cell = { x: t.x + t.width / 6, y: t.y + (t.height * 3) / 6 };
  await page.getByRole('tab', { name: 'Trang đầu' }).click();
  await page.mouse.dblclick(cell.x, cell.y);
  // The cell's text is edited on the canvas (caret drawn by the engine).
  const cellEditor = page.getByTestId('slide-text-editor');
  await expect(cellEditor).toBeFocused();
  await page.keyboard.insertText('Hà Nội');
  await expect(page.getByTestId('text-caret')).toHaveCount(1);
  // Bold part of the cell text.
  await selectChars(page, 0, 2);
  await page.keyboard.press('Control+b');
  await expect(bold).toHaveAttribute('aria-pressed', 'true');
  await selectChars(page, 3, 6);
  await expect(bold).toHaveAttribute('aria-pressed', 'false');
  // Tab: next cell.
  await page.keyboard.press('Tab');
  await expect(page.getByTestId('slide-text-editor')).toHaveValue('');
  await page.keyboard.insertText('Đà Nẵng');
  await page.keyboard.press('Escape');
  await expect(page.locator('[role="tab"][data-tab="tableLayout"]')).toBeVisible();
  await expect(page.getByTestId('table-cell-selected')).toHaveCount(1);

  // Save and reopen.
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  await page.reload();
  await openDeck(page, saved);
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \/ \d+$/);
  // The bold part survived.
  // A click on the text (it starts at the left; beside it nothing is hit) goes into it, Escape
  // selects its box.
  await page.mouse.click(orig.x + 40, orig.y + orig.height / 2);
  await expect(page.getByTestId('slide-text-editor')).toBeFocused();
  await page.keyboard.press('Escape');
  const again = await box(page, 'selection-box');
  expect(Math.abs(again.x - orig.x)).toBeLessThan(2);
  await page.mouse.dblclick(again.x + 40, again.y + again.height / 2);
  await expect(page.getByTestId('slide-text-editor')).toHaveValue('Xin chào Việt Nam');
  await selectChars(page, 4, 8);
  await expect(bold).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  // Both copies are there and the table cells kept their text.
  await page.keyboard.press('Control+a');
  await expect.poll(() => page.getByTestId('selection-box').count()).toBeGreaterThanOrEqual(3);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('selection-box')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Trang đầu' }).click();
  // A click on a cell goes into its text.
  await page.mouse.click(cell.x, cell.y);
  await expect(page.getByTestId('slide-text-editor')).toHaveValue('Hà Nội');
  // The bold part survived.
  await selectChars(page, 0, 2);
  await expect(bold).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Tab');
  await expect(page.getByTestId('slide-text-editor')).toHaveValue('Đà Nẵng');
  expect(errors).toEqual([]);
});

test('pastes a slide copied from another deck, with its pictures; kept after reopen', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  // Copy the first slide (pictures) of one deck…
  await openDeck(page, join(here, '..', '..', 'corpus', 'slide', 'slide-images-crop.pptx'));
  await runSlideCommand(page, 'slide.copy');
  // …and paste it into another deck after its first slide.
  await openDeck(page, deck);
  const status = await page.getByTestId('slide-status').textContent();
  const n = Number(/\/ (\d+)/.exec(status ?? '')?.[1] ?? 0);
  const paste = await slideCommand(page, 'slide.paste');
  await expect(paste).toBeEnabled();
  await paste.click();
  await expect(page.getByTestId('slide-status')).toHaveText(`Slide 2 / ${n + 1}`);
  await expect(page.getByTestId('thumb-2')).toBeVisible();
  // Saved and reopened: the pasted slide is there.
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  await page.reload();
  await openDeck(page, saved);
  await expect(page.getByTestId('slide-status')).toHaveText(`Slide 1 / ${n + 1}`);
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(`Slide 2 / ${n + 1}`);
  expect(errors).toEqual([]);
});

test('pastes a chart slide (chart, workbook) into another deck; kept after reopen', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  // Slide 2 of this deck holds a chart with its embedded workbook.
  await openDeck(page, join(here, '..', '..', 'corpus', 'slide', 'slide-edit-paste-chart.pptx'));
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \//);
  await runSlideCommand(page, 'slide.copy');
  await openDeck(page, join(here, '..', '..', 'corpus', 'slide', 'slide-shapes-presets.pptx'));
  const status = await page.getByTestId('slide-status').textContent();
  const n = Number(/\/ (\d+)/.exec(status ?? '')?.[1] ?? 0);
  await runSlideCommand(page, 'slide.paste');
  await expect(page.getByTestId('slide-status')).toHaveText(`Slide 2 / ${n + 1}`);
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  await page.reload();
  await openDeck(page, saved);
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(`Slide 2 / ${n + 1}`);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  expect(errors).toEqual([]);
});
