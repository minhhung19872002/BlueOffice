/**
 * The tabs of a selected PivotTable, table and chart: the buttons that change the object as a
 * whole, in the browser with the real engine.
 */
import { expect, test, type Page } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { clickOpen, titleBar } from './sheetFile';

const corpus = (name: string) =>
  fileURLToPath(new URL(`../../corpus/sheet/${name}`, import.meta.url));

async function open(page: Page, file: string, sheet = 0) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => {
    delete (window as { showOpenFilePicker?: unknown }).showOpenFilePicker;
    localStorage.setItem('blueoffice.language', 'en-US');
  });
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  // Wait for the file itself: loading it puts the cursor back on A1.
  const root = page.locator('[data-app="sheet"]');
  await expect(root).toHaveAttribute('aria-busy', 'false');
  const seq = Number(await root.getAttribute('data-load-seq'));
  const chooser = page.waitForEvent('filechooser');
  await clickOpen(page);
  await (await chooser).setFiles(corpus(file));
  await expect
    .poll(async () => Number(await root.getAttribute('data-load-seq')))
    .toBeGreaterThan(seq);
  await page.getByTestId(`sheet-tab-${sheet}`).click();
  return errors;
}

const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`).click();
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]:visible`).first();
const live = (page: Page) => page.getByTestId('sheet-a11y-live');

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Name Box');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
}

test('a report is renamed, set up and spread over sheets by its filter', async ({ page }) => {
  const errors = await open(page, 'writer-pivots-2.xlsx', 1);
  await goTo(page, 'A5');
  await tab(page, 'pivot');
  const name = page.getByTestId('pivot-name');
  await name.fill('Sales 2026');
  await name.press('Enter');
  await expect(name).toHaveValue('Sales 2026');

  await command(page, 'pivot.options').click();
  const dialog = page.getByTestId('pivot-options-dialog');
  await expect(dialog.getByTestId('pivot-opt-name')).toHaveValue('Sales 2026');
  await dialog.getByTestId('pivot-opt-missingCaption').fill('n/a');
  await dialog.getByTestId('pivot-options-tab-display').click();
  await expect(dialog.getByTestId('pivot-opt-showHeaders')).toBeChecked();
  await dialog.getByTestId('pivot-opt-showHeaders').uncheck();
  await dialog.getByTestId('pivot-options-ok').click();
  await expect(dialog).toBeHidden();
  await expect(command(page, 'pivot.fieldHeaders')).toHaveAttribute('aria-pressed', 'false');
  await titleBar(page, 'edit.undo').click();
  await expect(command(page, 'pivot.fieldHeaders')).toHaveAttribute('aria-pressed', 'true');

  const tabs = page.locator('[data-testid^="sheet-tab-"][role="tab"]');
  const before = await tabs.count();
  await command(page, 'pivot.options').locator('xpath=following-sibling::button[1]').click();
  await page.getByRole('menuitem', { name: /Report Filter Pages/ }).click();
  await page.getByTestId('pivot-pages-ok').click();
  await expect.poll(() => tabs.count()).toBeGreaterThan(before);
  await titleBar(page, 'edit.undo').click();
  await expect(tabs).toHaveCount(before);
  expect(errors).toEqual([]);
});

test('a chart is coloured, described and sized on its Format tab', async ({ page }) => {
  const errors = await open(page, 'writer-charts-1.xlsx');
  await tab(page, 'pageLayout');
  await command(page, 'arrange.selectionPane').click();
  await page.getByTestId('selection-item').first().click();
  await tab(page, 'chartFormat');
  const reset = command(page, 'chart.reset');
  await page.getByTestId('chart-element-box').selectOption('plotArea');
  await expect(reset).toBeEnabled();
  await page.getByTestId('chart-element-box').selectOption('legend');
  await expect(reset).toBeDisabled();
  await page.getByTestId('chart-element-box').selectOption('chartArea');
  await page.locator('[data-testid^="chart-shape-styles-strip-"]').nth(1).click();
  await expect(titleBar(page, 'edit.undo')).toBeEnabled();

  await command(page, 'chart.altText').click();
  const alt = page.getByRole('dialog').getByRole('textbox');
  await alt.fill('Sales of both years');
  await page.getByRole('dialog').getByRole('button', { name: 'OK' }).click();
  await command(page, 'chart.altText').click();
  await expect(alt).toHaveValue('Sales of both years');
  await page.keyboard.press('Escape');
  expect(errors).toEqual([]);
});

test('End, then Enter goes to the last cell of the row', async ({ page }) => {
  const errors = await open(page, 'writer-pivots-2.xlsx');
  await goTo(page, 'A2');
  await page.keyboard.press('End');
  await expect(page.getByTestId('status-end-mode')).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(live(page)).toContainText(/\b[B-Z]2\b/);
  await expect(page.getByTestId('status-end-mode')).toBeHidden();
  expect(errors).toEqual([]);
});
