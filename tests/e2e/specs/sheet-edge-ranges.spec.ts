import { expect, test, type Page } from '../test';

/** Header edges with several ranges selected: which columns follow, as measured on the reference. */

const box = async (page: Page) => (await page.getByTestId('sheet-canvas').boundingBox())!;

async function open(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
}

/** Presses the headers of A and C (64 px columns after a 40 px header), the second with Ctrl. */
async function selectAandC(page: Page, y: number) {
  const c = await box(page);
  await page.mouse.click(c.x + 40 + 30, c.y + y);
  await page.keyboard.down('Control');
  await page.mouse.click(c.x + 40 + 64 * 2 + 30, c.y + y);
  await page.keyboard.up('Control');
  await expect(page.getByTestId('selection-extra')).toHaveCount(1);
}

/** Drags the edge that is `at` px right of the row headers by 20 px. */
async function drag(page: Page, at: number) {
  const c = await box(page);
  await page.mouse.move(c.x + 40 + at, c.y + 10);
  await expect(page.getByTestId('sheet-canvas')).toHaveCSS('cursor', 'col-resize');
  await page.mouse.down();
  await page.mouse.move(c.x + 40 + at + 20, c.y + 10, { steps: 4 });
  await page.mouse.up();
}

/** The cell of row 5 shown `at` px right of the row headers. */
async function cellAt(page: Page, at: number, name: string) {
  const c = await box(page);
  await expect(async () => {
    await page.mouse.click(c.x + 40 + at, c.y + 20 + 20 * 4 + 10);
    await expect(page.getByLabel('Name box')).toHaveValue(name, { timeout: 500 });
  }).toPass();
}

test('all selected columns follow the edge of one of them, the others stay', async ({ page }) => {
  await open(page);
  await selectAandC(page, 10);
  await drag(page, 64 * 3);
  // A 84, B 64, C 84.
  await cellAt(page, 80, 'A5');
  await cellAt(page, 88, 'B5');
  await cellAt(page, 144, 'B5');
  await cellAt(page, 152, 'C5');
  await cellAt(page, 228, 'C5');
  await cellAt(page, 236, 'D5');
});

test('with cells selected only the dragged column follows', async ({ page }) => {
  await open(page);
  await selectAandC(page, 30);
  await drag(page, 64 * 3);
  await cellAt(page, 68, 'B5');
  await cellAt(page, 208, 'C5');
  await cellAt(page, 216, 'D5');
});
