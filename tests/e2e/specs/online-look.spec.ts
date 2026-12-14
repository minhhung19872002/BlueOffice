import { expect, test } from '@playwright/test';

// The web apps' default look follows the online office apps: a light title bar and tab strip,
// the one-row (simplified) ribbon and no rulers in BlueDoc. English, nothing remembered.
test.use({ storageState: { cookies: [], origins: [] } });

test('BlueDoc starts with the online look', async ({ page }) => {
  await page.goto('/doc');
  await expect(page.locator('html')).toHaveAttribute('data-chrome', 'light');
  await page.getByTestId('new-document').first().click();
  await expect(page.getByTestId('status-page')).toBeVisible();
  const ribbon = page.getByTestId('ribbon');
  await expect(ribbon.locator('[role="tabpanel"]:not([hidden])')).toHaveAttribute(
    'data-simplified',
    'true',
  );
  // The Home row keeps the online commands: undo, paste, font, size, bold, italic, underline.
  for (const id of ['edit.undo', 'edit.paste', 'format.bold', 'format.italic', 'format.underline'])
    await expect(ribbon.locator(`[data-command="${id}"]`).first()).toBeVisible();
  await expect(page.getByTestId('font-family')).toBeVisible();
  await expect(page.getByTestId('ruler')).toHaveCount(0);
});

for (const app of ['/sheet', '/slide']) {
  test(`${app} starts with the light chrome and one-row ribbon`, async ({ page }) => {
    await page.goto(app);
    await expect(page.locator('html')).toHaveAttribute('data-chrome', 'light');
    await expect(
      page.getByTestId('ribbon').locator('[role="tabpanel"]:not([hidden])'),
    ).toHaveAttribute('data-simplified', 'true');
  });
}
