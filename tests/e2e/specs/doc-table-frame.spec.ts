import { expect, test, type Locator, type Page } from '@playwright/test';
import { insertDocTable } from './docRibbon';

// Print Layout around a table as in desktop word processors: column and row markers on the
// rulers, lines dragged on the page, the move handle and the size handle.

async function tableInNewDocument(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  await expect(page.getByTestId('table-move-handle')).toBeVisible();
}

const mid = async (l: Locator) => {
  const b = (await l.boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

async function drag(page: Page, from: { x: number; y: number }, dx: number, dy: number) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + dx, from.y + dy, { steps: 5 });
  await page.mouse.up();
}

const column = (page: Page, line: number) =>
  page.locator(`[data-testid="ruler-column"][data-line="${line}"]`);
const row = (page: Page, n: number) => page.locator(`[data-testid="ruler-row"][data-row="${n}"]`);

test('rulers mark the columns and rows; indents belong to the cell', async ({ page }) => {
  await tableInNewDocument(page);
  await expect(page.getByTestId('ruler-column')).toHaveCount(4);
  await expect(page.getByTestId('ruler-row')).toHaveCount(3);
  const indent = page.getByTestId('ruler-left-indent');
  const x0 = (await mid(indent)).x;
  const [a, b] = [(await mid(column(page, 0))).x, (await mid(column(page, 1))).x];
  await page.keyboard.press('Tab');
  // One column further, with the ruler's zero.
  await expect.poll(async () => (await mid(indent)).x - x0).toBeCloseTo(b - a, 0);
  await page.keyboard.press('Control+End');
  await page.keyboard.press('ArrowDown');
  await expect(page.getByTestId('ruler-column')).toHaveCount(0);
  await expect(page.getByTestId('ruler-margin-left')).toBeVisible();
});

test('a line dragged on the page or on the ruler sizes its columns and row', async ({ page }) => {
  await tableInNewDocument(page);
  const x = async (n: number) => (await mid(column(page, n))).x;
  const [x1, x2, x3] = [await x(1), await x(2), await x(3)];
  const y = (await page.getByTestId('caret').boundingBox())!.y + 5;
  await page.mouse.move(x1, y);
  await expect(page.getByTestId('table-column-line')).toHaveAttribute('data-line', '1');
  await drag(page, { x: x1, y }, 40, 0);
  await expect.poll(async () => (await x(1)) - x1).toBeCloseTo(40, -0.5);
  // The columns beside it share the change.
  expect(Math.abs((await x(2)) - x2)).toBeLessThan(1.5);
  // Escape leaves everything as it was.
  await page.mouse.move(x2, y);
  await page.mouse.down();
  await page.mouse.move(x2 + 60, y, { steps: 3 });
  await page.keyboard.press('Escape');
  await page.mouse.up();
  expect(Math.abs((await x(2)) - x2)).toBeLessThan(1.5);
  // The right edge from the ruler (steps of 1/16 inch): the table gets narrower.
  await drag(page, await mid(column(page, 3)), -50, 0);
  await expect.poll(async () => (await x(3)) - x3).toBeCloseTo(-50, -1);
  // A row from the ruler; the rows below move down.
  const [y0, y1] = [(await mid(row(page, 0))).y, (await mid(row(page, 1))).y];
  await drag(page, await mid(row(page, 0)), 0, 30);
  await expect.poll(async () => (await mid(row(page, 0))).y - y0).toBeCloseTo(30, -1);
  expect((await mid(row(page, 1))).y - y1).toBeCloseTo((await mid(row(page, 0))).y - y0, 0);
  // Every drag is one step back.
  for (let i = 0; i < 3; i++) await page.keyboard.press('Control+z');
  await expect.poll(async () => Math.abs((await x(1)) - x1)).toBeLessThan(1);
  await expect.poll(async () => Math.abs((await x(3)) - x3)).toBeLessThan(1);
});

test('the handles select, size and move the table', async ({ page }) => {
  await tableInNewDocument(page);
  const move = page.getByTestId('table-move-handle');
  const size = page.getByTestId('table-size-handle');
  const [m0, s0] = [await mid(move), await mid(size)];
  await drag(page, s0, -120, 45);
  await expect.poll(async () => (await mid(size)).x - s0.x).toBeCloseTo(-120, -0.7);
  // Each row is its set height and its half-point border.
  expect((await mid(size)).y - s0.y).toBeCloseTo(45, -1);
  expect(Math.abs((await mid(move)).x - m0.x)).toBeLessThan(1);
  await drag(page, m0, 80, 60);
  await expect.poll(async () => (await mid(move)).x - m0.x).toBeCloseTo(80, -0.7);
  expect((await mid(move)).y - m0.y).toBeCloseTo(60, -0.7);
  // A click selects the whole table: Backspace deletes it.
  await move.click();
  await page.keyboard.press('Backspace');
  await expect(move).toHaveCount(0);
});

test('a table shows its handles under the pointer, wherever the caret is', async ({ page }) => {
  await tableInNewDocument(page);
  const move = page.getByTestId('table-move-handle');
  const at = await mid(page.getByTestId('caret'));
  const line = (await mid(column(page, 1))).x;
  await page.keyboard.press('Control+End');
  await page.keyboard.press('ArrowDown');
  await page.mouse.move(at.x + 300, at.y + 400);
  await expect(move).toHaveCount(0);
  await page.mouse.move(at.x + 10, at.y);
  await expect(move).toBeVisible();
  await page.mouse.move(line, at.y);
  await expect(page.getByTestId('table-column-line')).toHaveAttribute('data-line', '1');
  await drag(page, { x: line, y: at.y }, 30, 0);
  // The caret goes to the table that was changed.
  await expect(column(page, 1)).toBeVisible();
  expect((await mid(column(page, 1))).x - line).toBeCloseTo(30, -0.7);
});

test('a pen draws over the table: no handles in its way', async ({ page }) => {
  await tableInNewDocument(page);
  await page.getByRole('tab', { name: 'Draw', exact: true }).click();
  await page.locator('[data-command="draw.pen"]').first().click();
  await expect(page.getByTestId('table-move-handle')).toHaveCount(0);
  await page.locator('[data-command="draw.select"]').first().click();
  await expect(page.getByTestId('table-move-handle')).toBeVisible();
});

test('handles of a table under the pointer follow it when text above grows', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Above');
  await page.keyboard.press('Enter');
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  const move = page.getByTestId('table-move-handle');
  await expect(move).toBeVisible();
  const cell = await mid(page.getByTestId('caret'));
  await page.keyboard.press('Control+Home');
  await expect(page.getByTestId('ruler-column')).toHaveCount(0);
  await page.mouse.move(cell.x + 20, cell.y);
  await expect(move).toBeVisible();
  const before = await mid(move);
  await page.keyboard.press('Enter');
  await expect(move).toHaveCount(0);
  // Still over the table (now a line lower): its new place, not the one found before.
  await page.mouse.move(cell.x + 24, cell.y + 12);
  await expect(move).toBeVisible();
  expect((await mid(move)).y - before.y).toBeGreaterThan(10);
});

test('handles in the lower pane of a split window and in Web Layout', async ({ page }) => {
  await tableInNewDocument(page);
  const move = page.getByTestId('table-move-handle');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="window.split"]').first().click();
  const lower = page.getByTestId('document-view-split');
  const top = (await lower.boundingBox())!.y;
  // The caret's table: its handle in the pane that has the keyboard.
  expect((await mid(move)).y).toBeLessThan(top);
  const sheet = (await lower.locator('.bo-page').first().boundingBox())!;
  const above = (await page
    .getByTestId('document-view')
    .locator('.bo-page')
    .first()
    .boundingBox())!;
  const at = await mid(page.getByTestId('caret').first());
  await page.mouse.move(at.x + 10, sheet.y + (at.y - above.y));
  await expect.poll(async () => (await mid(move)).y).toBeGreaterThan(top);
  await move.click();
  await page.keyboard.press('Backspace');
  await expect(move).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await page.locator('[data-command="window.split"]').first().click();
  await expect(lower).toHaveCount(0);
  await page.locator('[data-command="view.webLayout"]').first().click();
  await expect(move).toBeVisible();
  const line = page.getByTestId('table-size-handle');
  const s0 = await mid(line);
  await drag(page, s0, -80, 0);
  await expect.poll(async () => (await mid(line)).x - s0.x).toBeCloseTo(-80, -0.7);
  // Dragged, it is put beside its paragraph.
  const m0 = await mid(move);
  await drag(page, m0, 60, 40);
  await expect.poll(async () => (await mid(move)).x - m0.x).toBeCloseTo(60, -0.7);
  expect((await mid(move)).y - m0.y).toBeCloseTo(40, -1);
});
