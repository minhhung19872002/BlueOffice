import { expect, test } from '@playwright/test';
// TEMPORARY (never committed): open arrowheads in the browser.
test.use({ deviceScaleFactor: 2 });
test('arrow shots', async ({ page }) => {
  test.setTimeout(120_000);
  await page.addInitScript(() => { localStorage.setItem('blueoffice.language', 'en-US'); });
  await page.setViewportSize({ width: 1300, height: 1000 });
  await page.goto('/doc');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open a file' }).first().click();
  await (await chooser).setFiles('D:/tmp/bo-tests/doc/arrow/a.docx');
  await expect(page.getByTestId('caret')).toBeVisible({ timeout: 30_000 });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: 'D:/tmp/bo-tests/doc/arrow/n.png' });
});
