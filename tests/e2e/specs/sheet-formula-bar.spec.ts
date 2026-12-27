import { expect, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
});

test('Cancel, Enter and Insert Function stand beside the name box', async ({ page }) => {
  const bar = page.getByLabel('Formula bar', { exact: true });
  const name = page.getByLabel('Name box');
  const [cancel, enter] = [page.getByTestId('formula-cancel'), page.getByTestId('formula-enter')];
  await expect(cancel).toBeDisabled();
  await expect(enter).toBeDisabled();
  await page.keyboard.type('12');
  await enter.click();
  // Taken, and the cell stays the active one.
  await expect(name).toHaveValue('A1');
  await expect(bar).toHaveValue('12');
  await expect(enter).toBeDisabled();
  await page.keyboard.type('99');
  await cancel.click();
  await expect(bar).toHaveValue('12');
  await page.getByTestId('formula-insert-function').click();
  await expect(page.getByRole('dialog')).toBeVisible();
});

test('the arrow of the name box lists the names and goes to one', async ({ page }) => {
  const name = page.getByLabel('Name box');
  await page.getByTestId('name-list').click();
  await expect(page.getByText('No names in this workbook')).toBeVisible();
  await page.keyboard.press('Escape');
  await name.fill('C5');
  await name.press('Enter');
  await name.fill('Budget');
  await name.press('Enter');
  await name.fill('A1');
  await name.press('Enter');
  await expect(name).toHaveValue('A1');
  await page.getByTestId('name-list').click();
  await page.getByRole('menuitem', { name: 'Budget' }).click();
  // The name of the selected cells, while exactly they are selected.
  await expect(name).toHaveValue('Budget');
  await page.getByTestId('sheet-overlay').click({ position: { x: 20, y: 10 } });
  await expect(name).not.toHaveValue('Budget');
  await name.fill('B2:B4');
  await name.press('Enter');
  await expect(name).toHaveValue('B2');
  await name.fill('Months');
  await name.press('Enter');
  await expect(name).toHaveValue('Months');
  await name.fill('B2:B3');
  await name.press('Enter');
  await expect(name).toHaveValue('B2');
});
