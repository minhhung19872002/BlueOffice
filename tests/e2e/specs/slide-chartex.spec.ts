import { expect, test, type Page } from '@playwright/test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation } from './slideRibbon';

// CORE-CHART-004: chartex charts ([MS-ODRAWXML] 2.24) made, edited and kept on a slide.
const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');

async function openDeck(page: Page, path: string) {
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

test('inserts a waterfall chart on a slide, edits it, saves and reopens it as a chart', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, deck);
  await page.keyboard.press('Control+m');
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \/ \d+$/);

  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.getByRole('button', { name: 'Biểu đồ', exact: true }).click();
  await expect(page.getByTestId('chart-dialog')).toBeVisible();
  await page.getByTestId('chart-group-waterfall').check();
  await page.getByTestId('chart-ok').click();
  await page.getByTestId('chart-title').fill('Dòng tiền');
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toBeHidden();
  await expect(page.getByTestId('selection-box').first()).toBeVisible();

  // The chart tab edits the selected chartex chart: same type, new title.
  await page.getByRole('tab', { name: 'Thiết kế biểu đồ' }).click();
  await page.locator('[data-command="chart.changeType"]').click();
  await expect(page.getByTestId('chart-kind')).toHaveAttribute('data-value', 'waterfall');
  await page.getByTestId('chart-group-funnel').check();
  await page.getByTestId('chart-ok').click();
  await expect(page.getByTestId('chart-dialog')).toBeHidden();
  await page.locator('[data-command="chart.edit"]').click();
  await expect(page.getByTestId('chart-title')).toHaveValue('Dòng tiền');
  await page.getByTestId('chart-title').fill('Phễu bán hàng');
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toBeHidden();

  // Saved and reopened: a chart again (selectable, the chart tab edits it).
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  await page.reload();
  await openDeck(page, saved);
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \//);
  const o = await page.getByTestId('slide-overlay').boundingBox();
  expect(o).not.toBeNull();
  await page.mouse.click(o!.x + o!.width / 2, o!.y + o!.height / 2);
  await page.getByRole('tab', { name: 'Thiết kế biểu đồ' }).click();
  await page.locator('[data-command="chart.edit"]').click();
  await expect(page.getByTestId('chart-title')).toHaveValue('Phễu bán hàng');
  await page.keyboard.press('Escape');
  await page.locator('[data-command="chart.changeType"]').click();
  await expect(page.getByTestId('chart-kind')).toHaveAttribute('data-value', 'funnel');
  expect(errors).toEqual([]);
});
