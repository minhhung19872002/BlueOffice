import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { documentXml, draw, newDocument, reopen, save, tab } from './docShapes';

/** Edit Points and Edit Wrap Points of BlueDoc, with the pointer and with the keyboard. */

const dots = (page: Page) => page.getByTestId('edit-point');
const out = process.env.BO_E2E_OUT;

async function editPoints(page: Page, id = 'shape.editPoints') {
  await tab(page, 'Shape Format').click();
  await page.getByTestId('shape.change-menu').click();
  await page.locator(`[data-command="${id}"]`).last().click();
  await expect(page.getByTestId('edit-points')).toBeVisible();
}

const center = async (page: Page, n: number) => {
  const b = (await dots(page).nth(n).boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

test('points are dragged, added and bent; undo, .docx and reopening', async ({ page }) => {
  await newDocument(page);
  await draw(page, 'rect', [200, 200, 240, 140]);
  await editPoints(page);
  await expect(dots(page)).toHaveCount(4);
  // The top left corner follows the pointer; the opposite one stays where it is.
  const [from, still] = [await center(page, 0), await center(page, 2)];
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x - 60, from.y + 30, { steps: 4 });
  await page.mouse.up();
  await expect.poll(async () => Math.round((await center(page, 0)).x - from.x)).toBe(-60);
  await expect.poll(async () => Math.round((await center(page, 0)).y - from.y)).toBe(30);
  expect(Math.abs((await center(page, 2)).x - still.x)).toBeLessThan(1.5);
  // A click on the outline adds a point there.
  const [a, b] = [await center(page, 1), await center(page, 2)];
  await page.mouse.click(a.x, (a.y + b.y) / 2);
  await expect(dots(page)).toHaveCount(5);
  // Its menu makes it a smooth one, with two control points.
  await dots(page).nth(2).click({ button: 'right' });
  await page.locator('[data-menu-command="points.smooth"]').click();
  await expect(page.getByTestId('edit-control')).toHaveCount(2);
  if (out) {
    mkdirSync(out, { recursive: true });
    await page.screenshot({ path: join(out, 'edit-points.png') });
  }
  const file = await save(page);
  if (out) writeFileSync(join(out, 'edit-points.docx'), file);
  const xml = documentXml(file);
  expect(xml).toContain('<a:custGeom>');
  expect(xml).toContain('<a:cubicBezTo>');
  // One change, one undo step.
  await page.keyboard.press('Control+z');
  await expect(page.getByRole('alert')).toHaveCount(0);
  expect(documentXml(await save(page))).not.toContain('<a:cubicBezTo>');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('edit-points')).toHaveCount(0);

  await reopen(page, file);
  const box = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.click(box.x + 300, box.y + 270);
  await editPoints(page);
  await expect(dots(page)).toHaveCount(5);
});

test('the keyboard alone edits the points and the wrap points', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Text around the shape. '.repeat(60));
  await draw(page, 'ellipse', [240, 90, 200, 120]);
  // Ribbon to Edit Points with the keys.
  await tab(page, 'Shape Format').focus();
  await page.getByTestId('shape.change-menu').focus();
  await page.keyboard.press('Enter');
  const entry = page.locator('[data-command="shape.editPoints"]').last();
  await entry.focus();
  await page.keyboard.press('Enter');
  await expect(dots(page).first()).toBeFocused();
  const n = await dots(page).count();
  await page.keyboard.press('Insert');
  await expect(dots(page)).toHaveCount(n + 1);
  await expect(dots(page).nth(1)).toBeFocused();
  const from = await center(page, 1);
  for (let i = 0; i < 3; i++) await page.keyboard.press('Shift+ArrowUp');
  await expect.poll(async () => from.y - (await center(page, 1)).y).toBeGreaterThan(30);
  await expect(page.getByTestId('edit-points-said')).toContainText('Point 2:');
  // The change is made: it is still there after another one, and the point keeps the focus.
  await page.waitForTimeout(700);
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('edit-points-menu')).toBeVisible();
  const axe = await new AxeBuilder({ page })
    .include('[data-testid="edit-points"]')
    .include('[data-testid="edit-points-menu"]')
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect(axe.violations).toEqual([]);
  await page.keyboard.press('Escape');
  await expect(dots(page).nth(1)).toBeFocused();
  await page.keyboard.press('Delete');
  await expect(dots(page)).toHaveCount(n);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('edit-points')).toHaveCount(0);

  // The text goes around the wrap points.
  await editPoints(page, 'picture.wrapPoints');
  await expect(dots(page).first()).toBeFocused();
  await page.keyboard.press('Shift+ArrowLeft');
  await page.waitForTimeout(700);
  if (out) await page.screenshot({ path: join(out, 'wrap-points.png') });
  await page.keyboard.press('Escape');
  const xml = documentXml(await save(page));
  expect(xml).toContain('<wp:wrapTight');
  expect(xml).toContain('<wp:wrapPolygon edited="1">');
});
