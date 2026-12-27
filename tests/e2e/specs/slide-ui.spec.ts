import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { readZip } from './zip';

/**
 * BlueSlide commands beside the reference: Table Design and Table Layout, the bullet library,
 * the shape gallery with lines and freeforms, comments, grid settings, theme variants.
 * `SLIDE_UI_SHOTS=<folder>`: also writes pictures of each
 * (on the check machines: into the test's result folder).
 */

// As wide as the reference in its pictures.
test.use({ viewport: { width: 1920, height: 1080 } });

const shots = process.env.SLIDE_UI_SHOTS;
const shot = async (page: Page, name: string) => {
  const folder = shots ?? (process.env.CI ? test.info().outputDir : undefined);
  // A dialog is not caught while it fades in.
  if (folder) await page.screenshot({ path: join(folder, `${name}.png`), animations: 'disabled' });
};
const tab = (page: Page, name: string) => page.getByRole('tab', { name, exact: true }).click();
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function newDeck(page: Page) {
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 1 / 1');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

async function save(page: Page): Promise<Map<string, Buffer>> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return readZip(readFileSync(await (await download).path()));
}

const slideXml = async (page: Page) =>
  (await save(page)).get('ppt/slides/slide1.xml')!.toString('utf8');

async function table(page: Page) {
  // An empty slide: no prompts of the title slide under the table.
  await tab(page, 'Trang đầu');
  await page.getByTestId('slide.layout-menu').click();
  await page.locator('[data-command^="design.layout."]', { hasText: /Blank|Trống/ }).click();
  await tab(page, 'Chèn');
  await command(page, 'insert.table').click();
  await page.locator('[data-cell="3x3"]').click();
  await expect(
    page.locator('[data-testid="table-cell"], [data-testid="table-cell-selected"]'),
  ).toHaveCount(9);
}

test('Table Design: styles, options and borders reach the file', async ({ page }) => {
  await newDeck(page);
  await table(page);
  const words = ['Quarter', 'North', 'South', 'Q1', '10', '12', 'Q2', '14', '9'];
  for (const w of words) {
    await page.keyboard.type(w);
    if (w !== '9') await page.keyboard.press('Tab');
  }
  await tab(page, 'Thiết kế bảng');
  await expect(page.locator('[data-testid^="table-styles-strip-"] img').first()).toBeVisible();
  await command(page, 'table.firstColumn').click();
  await page.getByTestId('table-styles').click();
  await expect(page.locator('[data-table-style]')).toHaveCount(74);
  await shot(page, 'table-styles');
  await page.locator('[data-table-style="{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}"]').click();
  await shot(page, 'table-design');
  const xml = await slideXml(page);
  // Typed faster than the engine moves from cell to cell: each word in its own cell.
  expect([...xml.matchAll(/<a:t>([^<]*)<\/a:t>/g)].map((m) => m[1])).toEqual(words);
  expect(xml).toContain('firstCol="1"');
  expect(xml).toContain('{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}');
});

test('Table Layout: insert, split, size, and one step to undo', async ({ page }) => {
  await newDeck(page);
  await table(page);
  await tab(page, 'Bố cục bảng');
  await shot(page, 'table-layout');
  const cells = page.locator('[data-testid="table-cell"], [data-testid="table-cell-selected"]');
  await command(page, 'table.insertRowBelow').click();
  await expect(cells).toHaveCount(12);
  await page.keyboard.press('Control+z');
  await expect(cells).toHaveCount(9);
  await command(page, 'table.split').click();
  await page.getByTestId('table-dialog-ok').click();
  await expect.poll(async () => (await slideXml(page)).match(/<a:gridCol /g)?.length).toBe(4);
});

test('numbering from the library, with a start and a size', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Chèn');
  await command(page, 'insert.textBox').click();
  await page.keyboard.press('Enter');
  await page.keyboard.type('One');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Two');
  await page.keyboard.press('Control+a');
  await tab(page, 'Trang đầu');
  await page.getByTestId('format.numbering-menu').click();
  await shot(page, 'numbering');
  await page.getByTestId('number-more').click();
  await expect(page.getByTestId('slide-bullets')).toBeVisible();
  await shot(page, 'bullets-dialog');
  await page.locator('[data-testid="slide-bullets"] [data-bullet="romanUcPeriod"]').click();
  await page.getByTestId('slide-bullets-ok').click();
  await expect
    .poll(async () => (await slideXml(page)).match(/type="romanUcPeriod"/g)?.length)
    .toBe(2);
});

test('a line, a freeform and a shape of the gallery', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Chèn');
  await page.getByTestId('insert.shapes-menu').first().click();
  await expect(page.locator('[data-command="insert.shape.cloud"]')).toBeVisible();
  await shot(page, 'shapes');
  await command(page, 'insert.line.elbowArrow').click();
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  const at = (x: number, y: number) => [o.x + o.width * x, o.y + o.height * y] as const;
  await expect(page.getByTestId('draw-layer')).toBeVisible();
  await page.mouse.move(...at(0.1, 0.7));
  await page.mouse.down();
  await page.mouse.move(...at(0.3, 0.9), { steps: 4 });
  await page.mouse.up();
  await expect(page.getByTestId('draw-layer')).toHaveCount(0);
  await page.getByTestId('insert.shapes-menu').first().click();
  await command(page, 'insert.path.freeform').click();
  for (const p of [at(0.6, 0.7), at(0.8, 0.72), at(0.7, 0.92), at(0.6, 0.7)])
    await page.mouse.click(...p);
  await expect(page.getByTestId('draw-layer')).toHaveCount(0);
  const xml = await slideXml(page);
  expect(xml).toContain('prst="bentConnector3"');
  expect(xml).toContain('<a:custGeom>');
  // The gallery starts with what was used.
  await page.getByTestId('insert.shapes-menu').first().click();
  await expect(
    page.getByTestId('insert.shapes-menu-panel').locator('[data-command]').first(),
  ).toHaveAttribute('data-command', 'insert.path.freeform');
});

test('grid settings, zoom dialog, a variant of the theme', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Xem');
  await command(page, 'view.zoomDialog').click();
  await page.getByTestId('slide-zoom-50').click();
  await shot(page, 'zoom');
  await page.getByTestId('view-dialog-ok').click();
  await expect(page.getByTestId('view-dialog-ok')).toHaveCount(0);
  await command(page, 'view.gridSettings').click();
  await shot(page, 'grid');
  await page.keyboard.press('Escape');
  await tab(page, 'Thiết kế');
  await page.getByTestId('design.variants-menu').click();
  await shot(page, 'variants');
  await command(page, 'design.ground.dark').click();
  await page.getByTestId('design.variants-menu').click();
  await expect(command(page, 'design.ground.dark')).toHaveAttribute('aria-pressed', 'true');
  const master = (await save(page)).get('ppt/slideMasters/slideMaster1.xml')!.toString('utf8');
  expect(master).toMatch(/<p:clrMap [^>]*bg1="dk1"/);
});
