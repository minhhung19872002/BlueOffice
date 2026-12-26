import { expect, test, type Page } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { clickOpen } from './sheetFile';

const fixture = (name: string) =>
  fileURLToPath(new URL(`../../../crates/bo-engine/tests/fixtures/${name}`, import.meta.url));

async function openFile(page: Page, name: string) {
  await page.goto('/sheet');
  const root = page.locator('[data-app="sheet"]');
  await expect(root).toHaveAttribute('aria-busy', 'false');
  const seq = Number(await root.getAttribute('data-load-seq'));
  const chooser = page.waitForEvent('filechooser');
  await clickOpen(page);
  await (await chooser).setFiles(fixture(name));
  await expect
    .poll(async () => Number(await root.getAttribute('data-load-seq')))
    .toBeGreaterThan(seq);
  await expect(root).toHaveAttribute('aria-busy', 'false');
}

test('BlueSheet: a sheet that runs right to left is clicked, walked and filled from the right', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await openFile(page, 'right-to-left.xlsx');
  const canvas = page.getByTestId('sheet-canvas');
  const box = (await canvas.boundingBox())!;
  const name = page.getByLabel('Hộp tên');
  // Column A is the one beside the row numbers, which are at the right.
  await page.mouse.click(box.x + box.width - 60, box.y + 30);
  await expect(name).toHaveValue('A1');
  await page.keyboard.press('ArrowLeft');
  await expect(name).toHaveValue('B1');
  await page.keyboard.press('ArrowRight');
  await expect(name).toHaveValue('A1');
  await page.keyboard.press('Tab');
  await expect(name).toHaveValue('B1');
  // Below everything: a drag to the left takes the next columns.
  await page.mouse.move(box.x + box.width - 60, box.y + 30);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 260, box.y + 70, { steps: 5 });
  await page.mouse.up();
  await expect(name).not.toHaveValue(/^B/);
  // Scrolling along the sheet brings the later columns to the left edge.
  await name.click();
  await name.fill('Z1');
  await name.press('Enter');
  await expect(name).toHaveValue('Z1');
  const handle = (await page.getByTestId('fill-handle').boundingBox())!;
  expect(handle.x).toBeGreaterThanOrEqual(box.x - 6);
  expect(handle.x).toBeLessThan(box.x + box.width / 2);
  await page.mouse.click(handle.x + 20, handle.y - 6);
  await expect(name).toHaveValue('Z1');
  expect(errors).toEqual([]);
});

test('BlueSheet: a chart sheet of an old workbook shows its chart and takes no typing', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await openFile(page, 'chart-sheets.xls');
  await page.getByRole('tab', { name: 'Pie', exact: true }).click();
  await expect(page.getByRole('tab', { name: 'Pie', exact: true })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(page.getByTestId('fill-handle')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Data', exact: true }).click();
  await expect(page.getByTestId('fill-handle')).toBeVisible();
  expect(errors).toEqual([]);
});

test('BlueSheet: a drag past the left edge goes on along a sheet that runs right to left', async ({
  page,
}) => {
  await openFile(page, 'right-to-left.xlsx');
  const box = (await page.getByTestId('sheet-canvas').boundingBox())!;
  const cols = async () => {
    const sel = await page.getByTestId('sheet-overlay').getAttribute('data-sel');
    const last = /:([A-Z]+)\d+$/.exec(sel ?? '')?.[1] ?? 'A';
    return [...last].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0);
  };
  await page.mouse.move(box.x + box.width - 60, box.y + 30);
  await page.mouse.down();
  await page.mouse.move(box.x + 30, box.y + 50, { steps: 5 });
  const seen = await cols();
  await page.mouse.move(box.x - 8, box.y + 50, { steps: 3 });
  await expect.poll(cols, { timeout: 15_000 }).toBeGreaterThan(seen + 5);
  // Over the row numbers at the right the grid comes back.
  await page.mouse.move(box.x + box.width - 5, box.y + 50, { steps: 3 });
  await expect.poll(cols, { timeout: 15_000 }).toBe(1);
  await page.mouse.up();
});
