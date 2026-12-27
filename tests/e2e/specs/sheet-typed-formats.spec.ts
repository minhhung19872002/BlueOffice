import { expect, test, type Page } from '../test';

/** The formula bar shows a number the way its cell does; digits typed over a percentage stay one. */

test.use({ locale: 'en-US' });

const bar = (page: Page) => page.getByLabel('Formula bar');
const nameBox = (page: Page) => page.getByLabel('Name box');
const input = (page: Page) => page.getByLabel('Cell editor');

async function go(page: Page, cell: string) {
  await nameBox(page).fill(cell);
  await nameBox(page).press('Enter');
  await expect(nameBox(page)).toHaveValue(cell);
}

test('percentages, dates and times are edited as they are shown', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);

  await go(page, 'B2');
  await page.keyboard.type('50%');
  await page.keyboard.press('Enter');
  await go(page, 'B2');
  await expect(bar(page)).toHaveValue('50%');
  await page.keyboard.press('F2');
  await expect(input(page)).toHaveValue('50%');
  await page.keyboard.press('Escape');

  // The sign comes with the first digit, also after a minus; one typed as well is the same.
  for (const [typed, shown] of [
    ['5', '5%'],
    ['-7', '-7%'],
    ['12%', '12%'],
    ['.5', '50%'],
    ['=1/4', '=1/4'],
  ]) {
    await page.keyboard.type(typed!);
    if (typed === '5') await expect(bar(page)).toHaveValue('5%');
    await page.keyboard.press('Enter');
    await go(page, 'B2');
    await expect(bar(page)).toHaveValue(shown!);
  }

  await go(page, 'C2');
  await page.keyboard.type('3/15/2023 14:05');
  await page.keyboard.press('Enter');
  await go(page, 'C2');
  await expect(bar(page)).toHaveValue('3/15/2023  2:05:00 PM');
  await page.keyboard.press('F2');
  await page.keyboard.press('Enter');
  await go(page, 'C2');
  await expect(bar(page)).toHaveValue('3/15/2023  2:05:00 PM');
});
