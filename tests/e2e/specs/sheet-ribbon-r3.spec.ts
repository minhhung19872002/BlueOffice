import { expect, test, type Page } from '@playwright/test';

async function open(page: Page, language?: string) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  if (language)
    await page.addInitScript((l) => localStorage.setItem('blueoffice.language', l), language);
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

const nameBox = (page: Page) => page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/);
const live = (page: Page) => page.getByTestId('sheet-a11y-live');
const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`).click();
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function goTo(page: Page, ref: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
}

/** Types rows from A1. */
async function fill(page: Page, rows: string[][]) {
  for (const [i, row] of rows.entries()) {
    await goTo(page, `A${i + 1}`);
    for (const text of row) {
      await page.keyboard.type(text);
      await page.keyboard.press('Tab');
    }
  }
}

const SALES = [
  ['Vùng', 'Quý 1', 'Quý 2'],
  ['Bắc', '10', '20'],
  ['Nam', '30', '40'],
  ['Trung', '50', '60'],
];

/** Every style preview stays inside its group, on one row with the group's other commands. */
async function stripFits(page: Page, prefix: string) {
  const strip = page.locator(`[data-testid^="${prefix}-strip-"]:visible`);
  await expect(strip.first()).toBeVisible();
  const wrong = await strip.evaluateAll(
    (all) =>
      all.filter((e) => {
        const box = e.getBoundingClientRect();
        const group = e.closest('[data-group]')!.getBoundingClientRect();
        return box.right > group.right || box.top - group.top > 20;
      }).length,
  );
  expect(wrong).toBe(0);
  // The previews arrive after the tab: the groups make room for them (no group is cut off).
  await expect
    .poll(() =>
      page
        .locator('[data-group]:visible')
        .evaluateAll((all) =>
          Math.round(
            Math.max(...all.map((e) => e.getBoundingClientRect().right)) -
              all[0]!.parentElement!.getBoundingClientRect().right,
          ),
        ),
    )
    .toBeLessThanOrEqual(0);
}

/** The grid's picture once it stopped changing. */
async function grid(page: Page): Promise<string> {
  let last = '';
  await expect
    .poll(async () => {
      const next = await page
        .getByTestId('sheet-canvas')
        .evaluate((c: HTMLCanvasElement) => c.toDataURL());
      const same = next === last;
      last = next;
      return same;
    })
    .toBe(true);
  return last;
}

test('View: the formula bar hides and stays hidden after a reload', async ({ page }) => {
  const errors = await open(page);
  await tab(page, 'view');
  const box = command(page, 'view.showFormulaBar');
  await expect(box).toHaveAttribute('aria-pressed', 'true');
  await box.click();
  await expect(box).toHaveAttribute('aria-pressed', 'false');
  await expect(nameBox(page)).toBeHidden();
  // The grid takes entries without it.
  await page.getByTestId('sheet-overlay').click({ position: { x: 60, y: 30 }, force: true });
  await page.keyboard.type('7');
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowUp');
  await expect(live(page)).toContainText('A1: 7');
  await page.reload();
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await expect(nameBox(page)).toBeHidden();
  await tab(page, 'view');
  await command(page, 'view.showFormulaBar').click();
  await expect(nameBox(page)).toBeVisible();
  expect(errors).toEqual([]);
});

test('View: Zoom sets a typed percentage; Switch Windows lists this window', async ({ page }) => {
  const errors = await open(page);
  await tab(page, 'view');
  await command(page, 'view.zoom').click();
  const dialog = page.getByTestId('zoom-dialog');
  await expect(dialog.getByTestId('zoom-100')).toBeChecked();
  await dialog.getByTestId('zoom-percent').fill('150');
  await dialog.getByTestId('zoom-ok').click();
  await expect(dialog).toBeHidden();
  await expect(command(page, 'view.zoom100')).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByText('150%').first()).toBeVisible();
  await page.getByTestId('window.switch-menu').click();
  await expect(page.locator('[data-command="window.current"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  expect(errors).toEqual([]);
});

test('Chart Design: styles on the ribbon, Switch Row/Column, Select Data, Move Chart', async ({
  page,
}) => {
  const errors = await open(page);
  await fill(page, SALES);
  await goTo(page, 'A1:C4');
  await page.keyboard.press('Alt+F1');
  await tab(page, 'chartDesign');
  await stripFits(page, 'chart.styles-menu');
  const first = await grid(page);
  await page.locator('[data-testid^="chart.styles-menu-strip-"]').nth(3).click();
  await expect.poll(() => grid(page)).not.toBe(first);
  // Two series over three regions become three series over two quarters.
  await command(page, 'chart.selectData').click();
  const dialog = page.getByTestId('chart-select-data');
  const series = dialog.getByTestId('chart-data-series').locator('option');
  await expect(series).toHaveCount(2);
  await dialog.getByTestId('chart-data-switch').click();
  await expect(series).toHaveCount(3);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await command(page, 'chart.switchRowColumn').click();
  await command(page, 'chart.selectData').click();
  await expect(series).toHaveCount(3);
  await dialog.getByTestId('chart-data-remove').click();
  await dialog.getByTestId('chart-data-ok').click();
  await expect(dialog).toBeHidden();
  await command(page, 'chart.selectData').click();
  await expect(series).toHaveCount(2);
  await page.keyboard.press('Escape');
  // Onto a sheet of its own: the window follows the chart, still selected.
  await command(page, 'chart.move').click();
  await page.getByTestId('chart-move-new').check();
  await expect(page.getByTestId('chart-move-name')).toHaveValue('Biểu đồ1');
  await page.getByTestId('chart-move-ok').click();
  await expect(page.getByRole('tab', { name: 'Biểu đồ1' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(command(page, 'chart.move')).toBeEnabled();
  expect(errors).toEqual([]);
});

test('PivotTable tabs: the active field and the style previews', async ({ page }) => {
  const errors = await open(page);
  await fill(page, SALES);
  await goTo(page, 'A2');
  await tab(page, 'insert');
  await command(page, 'insert.pivot').click();
  await page.getByTestId('pivot-ok').click();
  await page.getByTestId('pivot-field-0').check();
  await page.getByTestId('pivot-field-1').check();
  await expect(page.getByTestId('pivot-chip-values-0')).toBeVisible();
  await goTo(page, 'A4');
  await tab(page, 'pivot');
  const field = page.getByTestId('pivot-active-field');
  await expect(field).toHaveValue('Vùng');
  await goTo(page, 'B4');
  await expect(field).toHaveValue(/Quý 1/);
  await field.fill('Doanh thu');
  await field.press('Enter');
  await expect(page.getByTestId('pivot-chip-values-0')).toContainText('Doanh thu');
  await expect(field).toHaveValue('Doanh thu');
  await tab(page, 'pivotDesign');
  const before = await grid(page);
  const strip = page.locator('[data-testid^="pivot-styles-strip-"]');
  await expect(strip).toHaveCount(7);
  await stripFits(page, 'pivot-styles');
  await page.getByTestId('pivot-styles').click();
  await page.getByTestId('pivot-style-PivotStyleDark2').click();
  await expect.poll(() => grid(page)).not.toBe(before);
  await expect(page.getByTestId('pivot-styles-strip-PivotStyleDark2')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  expect(errors).toEqual([]);
});

for (const [language, name] of [
  ['en-US', 'Table1'],
  ['vi-VN', 'Bảng1'],
] as const)
  test(`A new table is called ${name} in the ${language} interface`, async ({ page }) => {
    const errors = await open(page, language);
    await fill(page, [
      ['A', 'B'],
      ['1', '2'],
    ]);
    await goTo(page, 'A1');
    await page.keyboard.press('Control+t');
    await page.getByTestId('create-table-ok').click();
    await tab(page, 'tableDesign');
    await expect(page.getByTestId('table-name')).toHaveValue(name);
    await expect(page.locator('[data-testid^="table-styles-strip-"]')).toHaveCount(7);
    await stripFits(page, 'table-styles');
    await expect(page.locator('[data-group="tableAuto"]')).toHaveAttribute('data-level', 'full');
    expect(errors).toEqual([]);
  });
