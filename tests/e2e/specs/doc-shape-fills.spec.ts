import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { documentXml, draw, newDocument, reopen, save } from './docShapes';

/**
 * Shape Fill of BlueDoc: a pattern chosen by the keyboard alone, and a picture from a file.
 * BO_E2E_OUT keeps the pictures and files.
 */

const OUT = process.env.BO_E2E_OUT;
if (OUT) mkdirSync(OUT, { recursive: true });

/** Colour of the page picture at (`x`, `y`) of the window. */
const pixel = (page: Page, x: number, y: number) =>
  page.evaluate(
    ([px, py]) => {
      const canvas = document.querySelector('canvas');
      if (!canvas) return [];
      const box = canvas.getBoundingClientRect();
      const k = canvas.width / box.width;
      const at = [(px! - box.left) * k, (py! - box.top) * k].map(Math.round);
      return [...canvas.getContext('2d')!.getImageData(at[0]!, at[1]!, 1, 1).data.slice(0, 3)];
    },
    [x, y],
  );

/** Colours of a 16 × 16 px square of the page. */
const colors = async (page: Page, x: number, y: number) => {
  const seen = new Set<string>();
  for (let i = 0; i < 16; i += 1) seen.add(String(await pixel(page, x + i, y + (i % 5))));
  return seen;
};

/** Tab until `selector` has the focus. */
async function tabTo(page: Page, selector: string) {
  for (let i = 0; i < 80; i++) {
    if (await page.locator(selector).evaluate((el) => el === document.activeElement)) return;
    await page.keyboard.press('Tab');
  }
  throw new Error(`${selector} cannot be reached by Tab`);
}

test('a pattern is chosen by the keyboard and survives .docx', async ({ page }) => {
  test.setTimeout(60_000);
  await newDocument(page);
  await draw(page, 'rect', [140, 160, 200, 120]);
  const box = (await page.locator('.bo-object-handles').first().boundingBox())!;
  await page.getByTestId('shape.fill-menu').focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-part="pattern"]')).toBeVisible();
  await tabTo(page, '[data-part="pattern"]');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-choice^="pattern:"]')).toHaveCount(48);
  await page.getByTestId('pattern-fg').fill('#c00000');
  await page.getByTestId('pattern-bg').fill('#ffff00');
  await tabTo(page, '[data-choice="pattern:lgCheck"]');
  if (OUT) await page.screenshot({ path: join(OUT, 'pattern-fill.png') });
  const scan = await new AxeBuilder({ page }).include('[role="menu"]').analyze();
  expect(scan.violations.map((v) => `${v.id}: ${v.nodes[0]?.html}`)).toEqual([]);
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-part="pattern"]')).toBeHidden();
  await expect
    .poll(() => colors(page, box.x + 60, box.y + 60))
    .toEqual(new Set(['192,0,0', '255,255,0']));

  const file = await save(page);
  if (OUT) writeFileSync(join(OUT, 'pattern-fill.docx'), file);
  expect(documentXml(file)).toContain('<a:pattFill prst="lgCheck">');
  await reopen(page, file);
  await expect
    .poll(() => colors(page, box.x + 60, box.y + 60))
    .toEqual(new Set(['192,0,0', '255,255,0']));
});

test('a picture from a file fills the shape; undo; .docx', async ({ page }) => {
  test.setTimeout(60_000);
  await newDocument(page);
  await draw(page, 'ellipse', [140, 160, 200, 120]);
  const box = (await page.locator('.bo-object-handles').first().boundingBox())!;
  const middle = () => pixel(page, box.x + box.width / 2, box.y + box.height / 2);
  const before = await middle();
  // A picture of one colour, made in the page.
  const png = await page.evaluate(() => {
    const c = document.createElement('canvas');
    c.width = c.height = 20;
    const g = c.getContext('2d')!;
    g.fillStyle = '#ff8000';
    g.fillRect(0, 0, 20, 20);
    return c.toDataURL('image/png').split(',')[1]!;
  });
  await page.getByTestId('shape.fill-menu').click();
  await page.locator('[data-part="picture"]').click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-choice="fill-picture"]').click();
  await (
    await chooser
  ).setFiles({ name: 'orange.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') });
  await expect.poll(middle).toEqual([255, 128, 0]);
  // Inside the ellipse only.
  expect(await pixel(page, box.x + 4, box.y + 4)).toEqual([255, 255, 255]);
  if (OUT) await page.screenshot({ path: join(OUT, 'picture-fill.png') });

  await page.keyboard.press('Control+z');
  await expect.poll(middle).toEqual(before);
  await page.keyboard.press('Control+y');
  await expect.poll(middle).toEqual([255, 128, 0]);

  const file = await save(page);
  if (OUT) writeFileSync(join(OUT, 'picture-fill.docx'), file);
  expect(documentXml(file)).toMatch(/<a:blipFill[^>]*><a:blip r:embed="/);
  await reopen(page, file);
  await expect.poll(middle).toEqual([255, 128, 0]);
});
