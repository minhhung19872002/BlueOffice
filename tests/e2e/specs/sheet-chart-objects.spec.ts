// Charts with the other objects over the cells: selected together, moved to the pixel, lined up,
// grouped, copied and deleted, as in the desktop spreadsheet.
import { expect, test, type Page } from '@playwright/test';

// Wide enough for Insert > Shapes to have its own button.
test.use({ viewport: { width: 1900, height: 900 } });

const nameBox = (page: Page) => page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/);
const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`);
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function goTo(page: Page, ref: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
}

const chart = (page: Page, n = 0) =>
  page.locator(`[data-testid="chart-selection"][data-chart="${n}"]`);
const shape = (page: Page, n = 0) =>
  page.locator(`[data-testid="shape-selection"][data-shape="${n}"]`);
const boxOf = async (l: ReturnType<typeof chart>) => (await l.boundingBox())!;

async function drag(page: Page, from: [number, number], by: [number, number]) {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(from[0] + by[0] / 2, from[1] + by[1] / 2, { steps: 3 });
  await page.mouse.move(from[0] + by[0], from[1] + by[1], { steps: 3 });
  await page.mouse.up();
}

test('a chart and a shape are selected, moved, lined up, grouped and copied together', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  for (const [i, v] of ['10', '30', '20'].entries()) {
    await goTo(page, `A${i + 1}`);
    await page.keyboard.type(v);
    await page.keyboard.press('Enter');
  }
  await goTo(page, 'A1:A3');
  await page.keyboard.press('Alt+F1');
  await expect(chart(page)).toBeVisible();
  await expect(nameBox(page)).toHaveValue('Chart 1');
  await expect(chart(page).locator('[data-handle]')).toHaveCount(8);
  await expect(chart(page).getByTestId('shape-turn')).toHaveCount(0);

  // To the pixel, not to the next cell.
  const was = await boxOf(chart(page));
  await drag(page, [was.x + 8, was.y + was.height / 2], [83, 47]);
  await expect.poll(async () => Math.round((await boxOf(chart(page))).x - was.x)).toBe(83);
  expect(Math.round((await boxOf(chart(page))).y - was.y)).toBe(47);

  // The frame follows the chart's own edge, not the end of the last cell it is over.
  const moved = await boxOf(chart(page));
  await drag(page, [moved.x + moved.width, moved.y + moved.height], [37, 21]);
  await expect
    .poll(async () => Math.round((await boxOf(chart(page))).width - moved.width))
    .toBe(37);
  expect(Math.round((await boxOf(chart(page))).height - moved.height)).toBe(21);
  await page.keyboard.press('Control+z');
  await expect.poll(async () => Math.round((await boxOf(chart(page))).width - moved.width)).toBe(0);

  // A rectangle below it.
  await tab(page, 'insert').click();
  const c = await boxOf(chart(page));
  await page.locator('[data-testid="insert.shapes-menu"]').first().click();
  await command(page, 'insert.shape.rect').click();
  await drag(page, [c.x - 60, c.y + 20], [50, 40]);
  await expect(shape(page)).toBeVisible();
  await expect(chart(page)).toHaveCount(0);

  // Ctrl adds the chart: both have their handles, and the tab is that of shapes.
  await page.keyboard.down('Control');
  await page.mouse.click(c.x + c.width - 10, c.y + c.height - 10);
  await page.keyboard.up('Control');
  await expect(chart(page)).toBeVisible();
  await expect(shape(page)).toBeVisible();
  await expect(nameBox(page)).toHaveValue('');
  await expect(tab(page, 'shapeFormat')).toBeVisible();
  await expect(tab(page, 'chartDesign')).toHaveCount(0);

  // They move together, also by the keys.
  const [c0, s0] = [await boxOf(chart(page)), await boxOf(shape(page))];
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => Math.round((await boxOf(chart(page))).x - c0.x)).toBe(1);
  expect(Math.round((await boxOf(shape(page))).x - s0.x)).toBe(1);

  await tab(page, 'shapeFormat').click();
  await page.locator('[data-testid="arrange.alignMenu-menu"]').first().click();
  await command(page, 'arrange.align.top').click();
  await expect
    .poll(async () => Math.round((await boxOf(chart(page))).y - (await boxOf(shape(page))).y))
    .toBe(0);

  // Size: empty where they differ; a typed width is for both.
  const width = page.getByTestId('layout-pictureWidth');
  await expect(width).toHaveValue('');
  await width.fill('2');
  await width.press('Enter');
  for (const of of [chart(page), shape(page)])
    await expect.poll(async () => Math.round((await boxOf(of)).width)).toBe(192);
  await expect(width).toHaveValue('2');

  await page.locator('[data-testid="arrange.groupMenu-menu"]').first().click();
  await command(page, 'arrange.group').click();
  await expect(chart(page)).toHaveCount(0);
  await expect(shape(page)).toHaveCount(1);
  // A group with a chart does not turn.
  await expect(shape(page).getByTestId('shape-turn')).toHaveCount(0);

  // Copied and pasted: another group; deleted: gone with its chart.
  await page.keyboard.press('Control+d');
  await expect(shape(page, 1)).toBeVisible();
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('shape-selection')).toHaveCount(0);
  // Delete, copy, group and size undone.
  for (let i = 0; i < 4; i++) await page.keyboard.press('Control+z');
  await page.mouse.click(c.x + c.width - 10, c.y + c.height / 2);
  await expect(chart(page)).toBeVisible();
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('chart-selection')).toHaveCount(0);
  expect(errors).toEqual([]);
});
