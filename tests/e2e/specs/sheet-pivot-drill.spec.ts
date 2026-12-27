import { expect, test, type Page } from '../test';

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Hộp tên');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
}

async function valueOf(page: Page, ref: string) {
  await goTo(page, ref);
  return page.getByLabel('Thanh công thức');
}

/** Clicks the + / − button in front of the pivot item in a cell. */
async function clickButton(page: Page, ref: string) {
  await goTo(page, ref);
  const cell = page.getByTestId('fill-handle').locator('..');
  const b = (await cell.boundingBox())!;
  // The button starts 4.2 pt after the edge of the cell and is 6.6 pt wide.
  await page.mouse.click(b.x + 10, b.y + b.height / 2);
}

test('BlueSheet: the buttons of pivot items collapse and expand them', async ({ page }) => {
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const rows = [
    ['Vùng', 'Loại', 'Tiền'],
    ['Bắc', 'A', '1'],
    ['Bắc', 'B', '2'],
    ['Nam', 'A', '4'],
  ];
  for (const [i, row] of rows.entries()) {
    await goTo(page, `A${i + 1}`);
    for (const v of row) {
      await page.keyboard.type(v);
      await page.keyboard.press('Tab');
    }
  }
  await goTo(page, 'B2');
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.locator('[data-command="insert.pivot"]').click();
  await page.getByTestId('pivot-ok').click();
  await expect(page.getByRole('tab', { name: 'Sheet2' })).toHaveAttribute('aria-selected', 'true');
  for (const f of [0, 1, 2]) await page.getByTestId(`pivot-field-${f}`).check();
  await expect(await valueOf(page, 'A4')).toHaveValue('Bắc');

  await clickButton(page, 'A4');
  await expect(await valueOf(page, 'A5')).toHaveValue('Nam');
  await clickButton(page, 'A4');
  await expect(await valueOf(page, 'A5')).not.toHaveValue('Nam');

  // The whole field from the ribbon.
  await goTo(page, 'A4');
  await page.getByRole('tab', { name: 'Phân tích bảng tổng hợp', exact: true }).click();
  await page.locator('[data-command="pivot.collapseField"]').click();
  await expect(await valueOf(page, 'A5')).toHaveValue('Nam');
  await expect(await valueOf(page, 'A6')).toHaveValue('Tổng cộng');
  await goTo(page, 'A5');
  await page.locator('[data-command="pivot.expandField"]').click();
  await expect(await valueOf(page, 'A5')).not.toHaveValue('Nam');

  // A double click on the name of an item does the same as its button.
  await goTo(page, 'A4');
  const b = (await page.getByTestId('fill-handle').locator('..').boundingBox())!;
  await page.mouse.dblclick(b.x + 30, b.y + b.height / 2);
  await expect(await valueOf(page, 'A5')).toHaveValue('Nam');
});
