import { expect, test, type Page } from '@playwright/test';
import { insertDocTable } from './docRibbon';

// Cells of a table selected as a block, with the mouse and with Shift and the arrows, as in
// desktop word processors, and what typing, Delete, Backspace and a format do with it.

const mirror = (page: Page) => page.getByTestId('doc-a11y-mirror');
const fills = (page: Page) => page.locator('.bo-sel');

/** A new document with a table of 3 x 3 cells `a11` … `a33`; the caret is in the first one. */
async function table(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  await expect(page.getByTestId('table-move-handle')).toBeVisible();
  for (let i = 0; i < 9; i++) {
    if (i) await page.keyboard.press('Tab');
    await page.keyboard.insertText(`a${Math.floor(i / 3) + 1}${(i % 3) + 1}`);
  }
  await expect(mirror(page)).toContainText('a33');
  await page.keyboard.press('Alt+Home');
  await page.keyboard.press('Alt+PageUp');
}

const caret = async (page: Page) => {
  const b = (await page.getByTestId('caret').boundingBox())!;
  return { x: b.x + 2, y: b.y + b.height / 2 };
};

test('a drag from cell to cell selects the block between them', async ({ page }) => {
  await table(page);
  const from = await caret(page);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Tab');
  await page.keyboard.press('ArrowDown');
  await expect.poll(async () => (await caret(page)).y).toBeGreaterThan(from.y + 5);
  const to = await caret(page);
  // Backwards, from the second cell of the second row to the first of all.
  await page.mouse.move(to.x, to.y);
  await page.mouse.down();
  await page.mouse.move(from.x, from.y, { steps: 6 });
  await page.mouse.up();
  await expect(fills(page)).toHaveCount(4);
  await page.keyboard.press('Control+b');
  await page.keyboard.press('Delete');
  await expect(mirror(page)).not.toContainText('a11');
  await expect(mirror(page)).not.toContainText('a22');
  for (const kept of ['a13', 'a23', 'a31', 'a33']) await expect(mirror(page)).toContainText(kept);
  await page.keyboard.press('Control+z');
  await expect(mirror(page)).toContainText('a22');
});

test('Shift and the arrows select cells; typing goes to the first one', async ({ page }) => {
  await table(page);
  await page.keyboard.press('Shift+ArrowDown');
  await expect(fills(page)).toHaveCount(2);
  await page.keyboard.press('Shift+ArrowRight');
  await expect(fills(page)).toHaveCount(4);
  await page.keyboard.press('Shift+ArrowDown');
  await expect(fills(page)).toHaveCount(6);
  await page.keyboard.press('Shift+ArrowUp');
  await expect(fills(page)).toHaveCount(4);
  await page.keyboard.type('X');
  await expect(mirror(page)).not.toContainText('a11');
  await expect(mirror(page)).toContainText('a12');
  await expect(mirror(page)).toContainText('a22');
});

test('Backspace on part of the rows asks which cells to delete', async ({ page }) => {
  await table(page);
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(fills(page)).toHaveCount(4);
  await page.keyboard.press('Backspace');
  await expect(page.getByTestId('shift-cells-ok')).toBeVisible();
  await page.getByTestId('shift-cells-ok').click();
  await expect(mirror(page)).not.toContainText('a11');
  await expect(mirror(page)).not.toContainText('a22');
  await expect(mirror(page)).toContainText('a13');
});
