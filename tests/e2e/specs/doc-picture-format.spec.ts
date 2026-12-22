import { expect, test } from '@playwright/test';

/**
 * Insert › 3D Models, the Selection pane and the Picture Styles and Alt Text commands of BlueDoc
 * on a self-made model (Wavefront OBJ: a pyramid).
 */
const OBJ = [
  'v -1 0 -1',
  'v 1 0 -1',
  'v 1 0 1',
  'v -1 0 1',
  'v 0 1.5 0',
  'f 1 2 3 4',
  'f 1 5 2',
  'f 2 5 3',
  'f 3 5 4',
  'f 4 5 1',
].join('\n');

test('a 3D model becomes a picture: selection pane, quick style, border, effect, alt text', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.locator('[data-command="layout.selectionPane"]').click();
  await expect(page.getByText(/no pictures/)).toBeVisible();

  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="insert.model3d"]').first().click();
  await (
    await chooser
  ).setFiles({ name: 'pyramid.obj', mimeType: 'model/obj', buffer: Buffer.from(OBJ) });
  const item = page.getByTestId('selection-item');
  await expect(item).toHaveText(/Picture 1/);
  await item.click();
  await expect(item).toHaveAttribute('aria-selected', 'true');

  const tab = page.locator('[data-testid="ribbon"] [role="tab"][data-tab="pictureFormat"]');
  await tab.click();
  await page.getByTestId('picture.quickStyles-menu').click();
  await page.locator('[data-picture-style="quick:2"]').click();
  await page.getByTestId('picture.border-menu').click();
  await page.locator('[data-border-weight="2.25"]').click();
  await page.getByTestId('picture.effects-menu').click();
  await page.locator('[data-effect-kind="glow"]').click();
  await page.locator('[data-picture-style^="glow:"]').nth(1).click();
  await page.locator('[data-command="picture.altText"]').click();
  await page.getByTestId('alt-text').fill('A blue pyramid');
  await page.getByTestId('alt-text-ok').click();
  await expect(item).toHaveText(/A blue pyramid/);

  // The alternative text is one undo step.
  await page.locator('canvas').first().focus();
  await page.keyboard.press('Control+z');
  await expect(item).not.toHaveText(/A blue pyramid/);
  expect(errors).toEqual([]);
});
