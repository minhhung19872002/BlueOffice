import { expect, test, type Page } from '@playwright/test';

// Numbers follow the region of the browser, not the language of the interface: what a cell shows
// can be typed back (crates/bo-engine/tests/region.rs has charts, formulas and CSV text).

async function sheet(page: Page, language: string): Promise<void> {
  await page.addInitScript((l) => {
    localStorage.setItem('blueoffice.language', l);
    localStorage.removeItem('blueoffice.region');
  }, language);
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
}

/** Types into A1 downwards. */
async function type(page: Page, ...cells: string[]): Promise<void> {
  for (const c of cells) {
    await page.keyboard.type(c);
    await page.keyboard.press('Enter');
  }
}

async function goTo(page: Page, cell: string): Promise<void> {
  const name = page.getByLabel('Name box');
  await name.fill(cell);
  await name.press('Enter');
}

test.describe('Vietnamese region, English interface', () => {
  test.use({ locale: 'vi-VN', viewport: { width: 1600, height: 900 } });
  test('numbers have a decimal comma', async ({ page }) => {
    await sheet(page, 'en-US');
    await type(page, '1,5', '2,5', '=ROUND(A1*A2;1)');
    await goTo(page, 'A1');
    await expect(page.getByLabel('Formula bar', { exact: true })).toHaveValue('1,5');
    await goTo(page, 'A2:A3');
    // 2,5 + 3,8: read as numbers, summed and shown with the comma.
    await expect(page.getByTestId('status-sum')).toContainText('6,3');
    // Signs of thousands and decimals together, typed and calculated.
    await goTo(page, 'C1');
    await type(page, '1.234.567,89', '=C1/2', '=SUM(C1:C2)');
    await goTo(page, 'C1');
    await expect(page.getByLabel('Formula bar', { exact: true })).toHaveValue('1234567,89');
    // Looks are checked by eye, beside the reference application.
    const body = await page.screenshot();
    await test.info().attach('sheet-region', { body, contentType: 'image/png' });
  });
});

test.describe('American region, English interface', () => {
  test.use({ locale: 'en-US' });
  test('numbers have a decimal point', async ({ page }) => {
    await sheet(page, 'en-US');
    await type(page, '1.5', '2.5', '=ROUND(A1*A2,1)');
    await goTo(page, 'A2:A3');
    await expect(page.getByTestId('status-sum')).toContainText('6.3');
  });
});
