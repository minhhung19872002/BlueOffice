import { expect, test, type Page } from '@playwright/test';

// A selected chart is what Copy and Cut take, never the cells under its frame. The name ends
// with "paste": it runs in the clipboard project (one spec at a time).

test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

const chart = (page: Page) => page.getByTestId('chart-selection');

async function openSheet(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel(/^Name [Bb]ox$/);
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
}

async function expectInput(page: Page, ref: string, input: string) {
  await goTo(page, ref);
  await expect(page.getByLabel(/^Formula [Bb]ar$/)).toHaveValue(input);
}

test('a chart is copied and cut, not the cells under it', async ({ page, context }) => {
  const errors = await openSheet(page);
  for (const [i, v] of ['10', '30', '20'].entries()) {
    await goTo(page, `A${i + 1}`);
    await page.keyboard.type(v);
    await page.keyboard.press('Enter');
  }
  // Something else was copied before.
  await goTo(page, 'A1:A3');
  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(1);
  await page.keyboard.press('Alt+F1');
  await expect(chart(page)).toHaveAttribute('data-chart', '0');

  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(0);
  await goTo(page, 'B20');
  await page.keyboard.press('Control+v');
  await expect(chart(page)).toHaveAttribute('data-chart', '1');

  await page.keyboard.press('Control+x');
  await expect(chart(page)).toHaveCount(0);
  await expectInput(page, 'A1', '10');
  await expectInput(page, 'A3', '20');

  const other = await context.newPage();
  const more = await openSheet(other);
  await goTo(other, 'C3');
  await other.keyboard.press('Control+v');
  await expect(chart(other)).toHaveAttribute('data-chart', '0');
  await expectInput(other, 'C3', '');

  await page.bringToFront();
  await goTo(page, 'B20');
  await page.keyboard.press('Control+v');
  await expect(chart(page)).toHaveAttribute('data-chart', '1');
  await expectInput(page, 'B20', '');
  expect([...errors, ...more]).toEqual([]);
});
