import { expect, test, type Page } from '@playwright/test';

// CORE-MATH-009: equations on slides are inserted, changed and kept; the ribbon of a master view.

test.use({ viewport: { width: 1600, height: 900 } });

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
const status = (page: Page) => page.getByTestId('slide-status');

async function newDeck(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(status(page)).toHaveText(/^Slide 1/);
}

/** The picture goes into the report: looks are checked by eye. */
async function picture(page: Page, name: string) {
  await test.info().attach(name, { body: await page.screenshot(), contentType: 'image/png' });
}

test('an equation is inserted, changed by a double click and kept in the file', async ({
  page,
}) => {
  await newDeck(page);
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await expect(page.locator('[data-equation="quadratic"] svg')).toBeVisible();
  await picture(page, 'slide-equation-menu');
  await page.locator('[data-equation="quadratic"]').click();
  await expect(page.getByTestId('selection-box').first()).toBeVisible();
  await expect(page.getByRole('tab', { name: 'Equation', exact: true })).toBeVisible();

  // Double click on the equation: its text; the new content takes the place of the old one.
  const box = (await page.getByTestId('selection-box').first().boundingBox())!;
  await page.mouse.dblclick(box.x + box.width / 2, box.y + box.height / 2);
  const input = page.getByTestId('equation-input');
  await expect(input).toHaveValue(/√/);
  await picture(page, 'slide-equation-edit');
  await expect(page.getByTestId('equation-display')).toHaveCount(0);
  await page.getByTestId('equation-latex').check();
  await input.fill('\\frac{a}{b}');
  await page.getByTestId('equation-ok').click();
  await expect(page.getByTestId('equation-dialog')).toBeHidden();
  await page.getByRole('tab', { name: 'Equation', exact: true }).click();
  await picture(page, 'slide-equation-tab');

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  await page.reload();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open', exact: true }).click();
  await (await chooser).setFiles(saved);
  await expect(status(page)).toHaveText(/^Slide 1/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.dblclick(o.x + o.width / 2, o.y + o.height / 2);
  await expect(input).toHaveValue('a/b');
});

test('a master view shows the tabs that work on masters', async ({ page }) => {
  await newDeck(page);
  const tabs = page.getByTestId('ribbon').getByRole('tab');
  await expect(tabs.filter({ hasText: /^Design$/ })).toHaveCount(1);
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await cmd(page, 'view.slideMaster').click();
  await expect(tabs.filter({ hasText: /^(Design|Slide Show|Record)$/ })).toHaveCount(0);
  await expect(tabs.filter({ hasText: /^(Transitions|Animations)$/ })).toHaveCount(2);
  // The theme is changed here now.
  await expect(page.getByTestId('design.themes-menu')).toBeVisible();
  await expect(page.getByTestId('design.fontsMenu-menu')).toBeVisible();
  await picture(page, 'slide-master-tab');
  await cmd(page, 'master.close').click();
  await expect(page.getByRole('tab', { name: 'Home', exact: true })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(tabs.filter({ hasText: /^(Design|Slide Show)$/ })).toHaveCount(2);
});
