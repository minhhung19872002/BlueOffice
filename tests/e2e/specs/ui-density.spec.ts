import { expect, test } from '@playwright/test';

test('density: touch makes ribbon buttons ≥ 40px targets, compact makes them smaller', async ({
  page,
}) => {
  await page.goto('/doc');
  await page.getByRole('tab', { name: 'Xem', exact: true }).click();
  // File › Options, as the other settings of the interface.
  const pick = async (density: string) => {
    await page.getByTestId('file-tab').click();
    await page
      .getByRole('navigation', { name: 'Tệp' })
      .getByRole('button', { name: 'Tùy chọn', exact: true })
      .click();
    await page.getByLabel('Mật độ hiển thị').selectOption({ label: density });
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('backstage')).toHaveCount(0);
  };
  const heightOf = () =>
    page.evaluate(() => {
      const els = Array.from(document.querySelectorAll('[role="tabpanel"] button'));
      return Math.min(...els.map((e) => e.getBoundingClientRect().height).filter((h) => h > 0));
    });
  const normal = await heightOf();
  await pick('Gọn');
  await expect(page.locator('html')).toHaveAttribute('data-density', 'compact');
  const compact = await heightOf();
  await pick('Cảm ứng');
  await expect(page.locator('html')).toHaveAttribute('data-density', 'touch');
  const touch = await heightOf();
  expect(compact).toBeLessThan(normal);
  expect(touch).toBeGreaterThanOrEqual(40);
  // Remembered across reloads.
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-density', 'touch');
});
