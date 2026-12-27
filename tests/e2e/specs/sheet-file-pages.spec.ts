import { expect, test } from '../test';

/** The File screen of a workbook: the Print page with its preview, the editing options. */

test.use({ locale: 'en-US' });

test('Ctrl+P shows settings and preview; Options sets where Enter leads', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const box = page.getByLabel('Name box');

  await page.keyboard.type('Pens');
  await page.keyboard.press('Enter');
  await expect(box).toHaveValue('A2');

  await page.keyboard.press('Control+p');
  const file = page.getByTestId('backstage');
  await expect(file).toHaveAttribute('data-page', 'print');
  await expect(page.getByTestId('print-preview-count')).toHaveText('of 1');
  await expect(page.getByTestId('print-go')).toBeEnabled();
  // The preview uses the height of the window, not the room of the old dialog.
  const paper = await page.getByTestId('print-panel').locator('canvas').boundingBox();
  expect(paper?.height ?? 0).toBeGreaterThan(400);

  // Landscape turns the previewed page.
  await page.getByTestId('print-orientation').click();
  await page.getByTestId('print-orientation-landscape').click();
  await expect
    .poll(async () => {
      const b = await page.getByTestId('print-panel').locator('canvas').boundingBox();
      return b ? b.width > b.height : false;
    })
    .toBe(true);

  await page.getByTestId('print-setup').click();
  await expect(file).toHaveCount(0);
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'File', exact: true }).click();
  await file.getByRole('button', { name: 'Options' }).click();
  await page.getByTestId('edit-option-enterWay').selectOption('right');
  await page.keyboard.press('Escape');
  await expect(file).toHaveCount(0);
  await box.fill('C3');
  await box.press('Enter');
  await expect(box).toHaveValue('C3');
  await page.keyboard.type('7');
  await page.keyboard.press('Enter');
  await expect(box).toHaveValue('D3');
  await page.keyboard.press('Shift+Enter');
  await expect(box).toHaveValue('C3');
});
