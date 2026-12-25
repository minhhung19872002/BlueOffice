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
  await expect(item).toHaveAttribute('aria-current', 'true');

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

test('Picture Format sizes, places, hides and renames', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.locator('[data-command="layout.selectionPane"]').click();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="insert.model3d"]').first().click();
  await (
    await chooser
  ).setFiles({ name: 'pyramid.obj', mimeType: 'model/obj', buffer: Buffer.from(OBJ) });
  const item = page.getByTestId('selection-item');
  await item.click();
  // In line with the text: it cannot be hidden, and has no layer.
  const eye = page.getByTestId('selection-eye');
  await expect(eye).toHaveCount(0);

  await page
    .locator('[data-testid="ribbon"] [role="tab"][data-tab="pictureFormat"]')
    .filter({ hasText: 'Picture Format' })
    .click();
  const width = page.getByTestId('layout-pictureWidth');
  const height = page.getByTestId('layout-pictureHeight');
  await expect(width).toBeEnabled();
  const ratio = Number(await width.inputValue()) / Number(await height.inputValue());
  await width.fill('2');
  await width.press('Enter');
  await expect(height).toHaveValue(new RegExp(`^${String(2 / ratio).slice(0, 3)}`));
  await expect(page.locator('[data-command="picture.order.forward"]').first()).toHaveAttribute(
    'aria-disabled',
    'true',
  );
  await page.getByTestId('picture.artistic-menu').click();
  await expect(page.locator('[data-artistic] img')).toHaveCount(23);
  await page.locator('[data-artistic="Blur"]').click();
  await page.getByTestId('picture.crop-menu').click();
  await page.getByTestId('picture-crop-shape-cloud').click();
  await page.locator('[data-command="picture.sizeDialog"]').click();
  await page.getByTestId('drawing-height').fill('1');
  await page.getByTestId('drawing-size-ok').click();
  await expect(height).toHaveValue('1');
  await page.getByTestId('picture.positionMenu-menu').click();
  await page.locator('[data-place="mc"]').click();
  await expect(eye).toBeVisible();
  await eye.click();
  await expect(eye).toHaveAttribute('aria-label', 'Show Picture 1');
  await page.getByTestId('selection-show-all').click();
  await expect(eye).toHaveAttribute('aria-label', 'Hide Picture 1');
  await item.dblclick();
  await page.getByTestId('selection-name').fill('Pyramid');
  await page.getByTestId('selection-name').press('Enter');
  await expect(item).toHaveText('Pyramid');
  expect(errors).toEqual([]);
});

test('the Selection pane reaches an object while a text box is open, and changes its layer', async ({
  page,
}) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.locator('[data-command="layout.selectionPane"]').click();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const items = page.getByTestId('selection-item');
  for (const n of [1, 2]) {
    await page.getByTestId('insert.textBox-menu').click();
    await page.locator('[data-textbox]').nth(1).click();
    await expect(items).toHaveCount(n);
  }
  await items.first().click();
  await expect(items.first()).toHaveAttribute('aria-current', 'true');
  await expect(page.getByTestId('selection-forward')).toBeEnabled();
  await page.getByTestId('selection-forward').click();
  await page.getByTestId('selection-eye').first().click();
  await expect(page.getByTestId('selection-eye').first()).toHaveAttribute('aria-label', /^Show /);
});
