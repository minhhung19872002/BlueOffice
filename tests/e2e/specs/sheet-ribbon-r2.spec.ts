import { expect, test, type Page } from '@playwright/test';

async function open(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Hộp tên');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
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

const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`).click();
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
const live = (page: Page) => page.getByTestId('sheet-a11y-live');
const nameBox = (page: Page) => page.getByLabel('Hộp tên');

/** Picture of the grid, once it stopped changing. */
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

test('Format as Table: the picked style makes a styled table, then restyles it', async ({
  page,
}) => {
  const errors = await open(page);
  await fill(page, [
    ['Tên', 'Số'],
    ['A', '1'],
    ['B', '2'],
  ]);
  await goTo(page, 'A2');
  await page.getByTestId('format.asTable-menu').click();
  await page.getByTestId('table-style-TableStyleMedium3').click();
  const dialog = page.getByTestId('create-table');
  await expect(dialog.getByTestId('create-table-range')).toHaveValue('A1:B3');
  await dialog.getByTestId('create-table-ok').click();
  await expect(dialog).toBeHidden();
  await goTo(page, 'A2');
  const before = await grid(page);
  await page.getByTestId('format.asTable-menu').click();
  await expect(page.getByTestId('table-style-TableStyleMedium3')).toBeVisible();
  await page.getByTestId('table-style-TableStyleDark1').click();
  await expect(page.getByTestId('create-table')).toHaveCount(0);
  await expect.poll(() => grid(page)).not.toBe(before);
  // The table and its style are one undo step each; the grid still has the keyboard.
  await page.keyboard.press('Control+z');
  await expect(page.locator('[role="tab"][data-tab="tableDesign"]')).toBeVisible();
  await expect.poll(() => grid(page)).toBe(before);
  await page.keyboard.press('Control+z');
  await expect(page.locator('[role="tab"][data-tab="tableDesign"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('Gridlines and headings: View boxes of both tabs, one state', async ({ page }) => {
  const errors = await open(page);
  await goTo(page, 'B2');
  const all = await grid(page);
  await tab(page, 'page');
  await page.getByTestId('page-view-gridlines').click();
  await expect(page.getByTestId('page-view-gridlines')).not.toBeChecked();
  await expect(page.getByTestId('page-print-gridlines')).not.toBeChecked();
  await expect.poll(() => grid(page)).not.toBe(all);
  await page.getByTestId('page-view-headings').click();
  await expect(page.getByTestId('page-view-headings')).not.toBeChecked();
  await grid(page);
  // Without headings the first cell starts at the corner of the grid.
  await page.getByTestId('sheet-overlay').click({ position: { x: 8, y: 8 }, force: true });
  await expect(nameBox(page)).toHaveValue('A1');
  await tab(page, 'view');
  await expect(command(page, 'view.gridlines')).toHaveAttribute('aria-pressed', 'false');
  await command(page, 'view.headings').click();
  await command(page, 'view.gridlines').click();
  await goTo(page, 'B2');
  await expect.poll(() => grid(page)).toBe(all);
  expect(errors).toEqual([]);
});

test('Zoom to Selection fills the window with the selected cells', async ({ page }) => {
  await open(page);
  await goTo(page, 'D10:K30');
  await tab(page, 'view');
  await command(page, 'view.zoomSelection').click();
  await grid(page);
  const box = await page.getByTestId('sheet-canvas').boundingBox();
  await page.mouse.click(box!.x + box!.width / 2, box!.y + box!.height / 2);
  await expect(nameBox(page)).toHaveValue(/^[E-J](1[2-9]|2[0-8])$/);
  await command(page, 'view.zoom100').click();
  await grid(page);
});

test('Theme colors and a background change the sheet; the background goes away again', async ({
  page,
}) => {
  const errors = await open(page);
  await goTo(page, 'A1');
  await tab(page, 'page');
  await page.getByTestId('page.themeColors-menu').click();
  await page.locator('[data-theme-id="slate"]').click();
  await page.getByTestId('page.themeColors-menu').click();
  await expect(page.locator('[data-theme-id="slate"]')).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');
  const plain = await grid(page);
  const chooser = page.waitForEvent('filechooser');
  await command(page, 'page.background').click();
  await (
    await chooser
  ).setFiles({
    name: 'dot.png',
    mimeType: 'image/png',
    // One red pixel.
    buffer: Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC',
      'base64',
    ),
  });
  await expect(command(page, 'page.background')).toContainText('Xoá nền');
  await expect.poll(() => grid(page)).not.toBe(plain);
  await command(page, 'page.background').click();
  await expect(command(page, 'page.background')).not.toContainText('Xoá nền');
  await expect.poll(() => grid(page)).toBe(plain);
  expect(errors).toEqual([]);
});

test('Comments: next, previous and delete', async ({ page }) => {
  const errors = await open(page);
  await tab(page, 'review');
  await expect(command(page, 'review.deleteComment')).toBeDisabled();
  for (const ref of ['B2', 'D5']) {
    await goTo(page, ref);
    await command(page, 'review.newComment').click();
    const composer = page.getByTestId('comment-threads').locator('textarea').first();
    await composer.fill(`Ghi chú ${ref}`);
    await composer.press('Control+Enter');
    await expect(page.getByTestId('comment-threads')).toContainText(`Ghi chú ${ref}`);
  }
  await goTo(page, 'A1');
  await command(page, 'review.nextComment').click();
  await expect(nameBox(page)).toHaveValue('B2');
  await command(page, 'review.nextComment').click();
  await expect(nameBox(page)).toHaveValue('D5');
  await command(page, 'review.nextComment').click();
  await expect(nameBox(page)).toHaveValue('B2');
  await command(page, 'review.prevComment').click();
  await expect(nameBox(page)).toHaveValue('D5');
  await command(page, 'review.deleteComment').click();
  await expect(page.getByTestId('comment-threads')).not.toContainText('Ghi chú D5');
  await expect(command(page, 'review.deleteComment')).toBeDisabled();
  expect(errors).toEqual([]);
});

test('Link to a place: a click on the cell follows it', async ({ page }) => {
  const errors = await open(page);
  await goTo(page, 'B2');
  await page.keyboard.press('Control+k');
  const dialog = page.getByTestId('sheet-link');
  await dialog.getByTestId('sheet-link-kind').selectOption('place');
  await dialog.getByTestId('sheet-link-cell').fill('F9');
  await dialog.getByTestId('sheet-link-text').fill('Tới F9');
  await dialog.getByTestId('sheet-link-ok').click();
  await expect(dialog).toBeHidden();
  await goTo(page, 'B2');
  await expect(live(page)).toContainText('Tới F9');
  await goTo(page, 'A1');
  await grid(page);
  const at = await page.getByTestId('sheet-canvas').boundingBox();
  // B2: one default column and row further than the first cell.
  await page.mouse.click(at!.x + 32 + 64 + 30, at!.y + 20 + 20 + 10);
  await expect(nameBox(page)).toHaveValue('F9');
  expect(errors).toEqual([]);
});

test('Reapply filters again after a value changed', async ({ page }) => {
  const errors = await open(page);
  await fill(page, [['Vùng'], ['Bắc'], ['Nam'], ['Bắc']]);
  await goTo(page, 'C1');
  await page.keyboard.type('=SUBTOTAL(103,A2:A4)');
  await page.keyboard.press('Enter');
  await goTo(page, 'A1:A4');
  await tab(page, 'data');
  // Nothing to apply again before there is a filter.
  await expect(command(page, 'data.reapply')).toHaveAttribute('aria-disabled', 'true');
  await command(page, 'data.filter').click();
  await goTo(page, 'A1');
  await page.keyboard.press('Alt+ArrowDown');
  await page.getByTestId('filter-search').fill('Bắc');
  await page.getByTestId('filter-ok').click();
  await goTo(page, 'C1');
  await expect(live(page)).toContainText('C1: 2,');
  // A visible row stops matching: it stays until the filter is applied again.
  await goTo(page, 'A2');
  await page.keyboard.type('Nam');
  await page.keyboard.press('Enter');
  await goTo(page, 'C1');
  await expect(live(page)).toContainText('C1: 2,');
  await goTo(page, 'A1');
  await expect(command(page, 'data.reapply')).not.toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Control+Alt+l');
  await goTo(page, 'C1');
  await expect(live(page)).toContainText('C1: 1,');
  expect(errors).toEqual([]);
});

test('Forecast Sheet adds a sheet with the forecast', async ({ page }) => {
  const errors = await open(page);
  await fill(page, [
    ['Kỳ', 'Doanh số'],
    ...Array.from({ length: 8 }, (_, i) => [String(i + 1), String(10 + i * 2)]),
  ]);
  await goTo(page, 'A1');
  await tab(page, 'data');
  await command(page, 'data.forecastSheet').click();
  const dialog = page.getByTestId('forecast');
  await expect(dialog.getByTestId('forecast-start')).toHaveValue('8');
  await dialog.getByTestId('forecast-end').fill('10');
  await dialog.getByTestId('forecast-ok').click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('tab', { name: 'Dự báo' })).toBeVisible();
  await goTo(page, 'A11');
  await expect(live(page)).toContainText('A11: 10');
  expect(errors).toEqual([]);
});

test('From Table/Range makes the table and opens its query', async ({ page }) => {
  const errors = await open(page);
  await fill(page, [
    ['Tên', 'Số'],
    ['A', '1'],
    ['B', '2'],
  ]);
  await goTo(page, 'A2');
  await tab(page, 'data');
  await command(page, 'data.fromTable').click();
  await page.getByTestId('create-table-ok').click();
  const editor = page.getByTestId('query-editor');
  await expect(editor).toContainText('Tên');
  await expect(editor).toContainText('Nguồn: bảng');
  expect(errors).toEqual([]);
});

// The desktop window at 1600 px and 125 % (1280 CSS px): icon-only Alignment, and the decimal
// buttons on a third row of Number; a wide window shows two rows and the labels.
for (const [width, rows] of [
  [1240, 3],
  [1266, 3],
  [1280, 3],
  [1700, 2],
] as const)
  test(`Home at ${width} px: Number has ${rows} rows, every arrow has the text colour`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.addInitScript(() => {
      localStorage.setItem('blueoffice.language', 'en-US');
      localStorage.setItem('blueoffice.webLayout', 'classic');
      // The desktop has no File and History groups on Home.
      localStorage.setItem(
        'blueoffice.ribbon.sheet',
        JSON.stringify({ ribbon: { hidden: ['group:home/file', 'group:home/history'] } }),
      );
    });
    await open(page);
    const top = async (id: string) => Math.round((await command(page, id).boundingBox())!.y);
    await expect
      .poll(async () => (await top('format.decimalInc')) > (await top('format.percent')) + 10)
      .toBe(rows === 3);
    expect(await top('format.decimalDec')).toBe(await top('format.decimalInc'));
    const labelled = (await command(page, 'format.wrap').boundingBox())!.width > 60;
    expect(labelled).toBe(rows === 2);
    const colour = (id: string) => page.locator(id).evaluate((e) => getComputedStyle(e).color);
    const dark = await colour('[data-testid="format.asTable-menu"]');
    for (const id of ['format.borders', 'format.fillColor', 'format.fontColor'])
      expect(await colour(`[data-command="${id}"]`), id).toBe(dark);
  });
