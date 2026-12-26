import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { documentXml, draw, newDocument, reopen, save, tab } from './docShapes';

/**
 * Layout dialog of BlueDoc: size and position in percent of the page or its margins, and Lock
 * aspect ratio; here by the keyboard alone. BO_E2E_OUT keeps the picture and the file.
 */

const OUT = process.env.BO_E2E_OUT;
if (OUT) mkdirSync(OUT, { recursive: true });

test('percentages and the lock: dialog, .docx and reopening', async ({ page }) => {
  test.setTimeout(60_000);
  await newDocument(page);
  await draw(page, 'rect', [140, 160, 200, 120]);
  const handles = page.locator('.bo-object-handles').first();
  const width = async () => (await handles.boundingBox())!.width;
  const before = await width();

  await page.locator('[data-command="picture.sizeDialog"]').first().focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByTestId('drawing-size');
  await expect(dialog).toBeVisible();
  const lock = dialog.getByTestId('drawing-lock');
  await expect(lock).not.toBeChecked();
  await lock.focus();
  await page.keyboard.press('Space');
  await expect(lock).toBeChecked();
  await dialog.getByTestId('drawing-width-relative').focus();
  await page.keyboard.press('Space');
  await page.keyboard.press('Tab');
  await expect(dialog.getByTestId('drawing-width-percent')).toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('50');
  if (OUT) await page.screenshot({ path: join(OUT, 'relative-size.png') });
  const scan = await new AxeBuilder({ page }).include('[data-testid="drawing-size"]').analyze();
  expect(scan.violations.map((v) => `${v.id}: ${v.nodes[0]?.html}`)).toEqual([]);

  await dialog.getByTestId('layout-tab-position').click();
  await dialog.getByTestId('layout-x-relative').focus();
  await page.keyboard.press('Space');
  await page.keyboard.press('Tab');
  await expect(dialog.getByTestId('layout-x-percent')).toBeFocused();
  await page.keyboard.press('Control+a');
  await page.keyboard.type('25');
  if (OUT) await page.screenshot({ path: join(OUT, 'relative-position.png') });
  const second = await new AxeBuilder({ page }).include('[data-testid="drawing-size"]').analyze();
  expect(second.violations.map((v) => `${v.id}: ${v.nodes[0]?.html}`)).toEqual([]);
  await dialog.getByTestId('drawing-size-ok').press('Enter');
  await expect(dialog).toBeHidden();
  await expect.poll(width).toBeGreaterThan(before + 50);
  const wide = (await handles.boundingBox())!;

  const file = await save(page);
  if (OUT) writeFileSync(join(OUT, 'relative-size.docx'), file);
  const xml = documentXml(file);
  expect(xml).toContain('<wp14:pctWidth>50000</wp14:pctWidth>');
  expect(xml).toContain('<wp14:pctPosHOffset>25000</wp14:pctPosHOffset>');
  expect(xml).toContain('noChangeAspect="1"');

  await reopen(page, file);
  await page.mouse.click(wide.x + wide.width / 2, wide.y + wide.height / 2);
  await expect(handles).toBeVisible();
  await expect.poll(width).toBeCloseTo(wide.width, 0);
  await tab(page, 'Shape Format').click();
  await page.locator('[data-command="picture.sizeDialog"]').first().click();
  await expect(dialog.getByTestId('drawing-width-percent')).toHaveValue('50');
  await expect(dialog.getByTestId('drawing-lock')).toBeChecked();
});
