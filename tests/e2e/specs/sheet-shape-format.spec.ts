import { expect, test, type Page } from '@playwright/test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const corpus = join(dirname(fileURLToPath(import.meta.url)), '../../corpus/sheet');

// The browser hands its file dialogs to the test only while somebody listens, and is told so
// without waiting: a key right after the first listener can open a dialog nobody hears of.
test.beforeEach(({ page }) => {
  page.on('filechooser', () => undefined);
});

async function openFile(page: Page, path: string) {
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(path);
}

// Wide enough for every group of the ribbon.
test.use({ viewport: { width: 1900, height: 900 } });

const frame = (page: Page) => page.getByTestId('shape-selection');
const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`);
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
/** The button that opens the menu of `id`. */
const menu = (page: Page, id: string) => page.getByTestId(`${id}-menu`).first();

/** Whether a pixel of the grid has the colour. */
const painted = (page: Page, rgb: [number, number, number]) =>
  page.evaluate(([r, g, b]) => {
    const c = document.querySelector('[data-testid="sheet-canvas"]') as HTMLCanvasElement;
    const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 0; i < d.length; i += 4) if (d[i] === r && d[i + 1] === g && d[i + 2] === b) n++;
    return n > 200;
  }, rgb);

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
});

test('a shape is drawn, coloured, described and changed on Shape Format', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await expect(tab(page, 'shapeFormat')).toHaveCount(0);
  await tab(page, 'insert').click();
  await menu(page, 'insert.shapes').click();
  await command(page, 'insert.shape.ellipse').click();
  await expect(page.getByTestId('shape-drawing')).toBeVisible();
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  await page.mouse.move(c.x + 200, c.y + 100);
  await page.mouse.down();
  await page.mouse.move(c.x + 300, c.y + 150);
  await page.mouse.move(c.x + 360, c.y + 200);
  await page.mouse.up();
  await expect(frame(page)).toHaveCount(1);
  const box = (await frame(page).boundingBox())!;
  expect(Math.abs(box.width - 160)).toBeLessThan(2);
  expect(Math.abs(box.height - 100)).toBeLessThan(2);
  // A new workbook has a theme: the shape is seen, in its first accent colour.
  await expect.poll(() => painted(page, [47, 111, 181])).toBe(true);
  await expect(page.getByLabel('Name box')).toHaveValue(/ 1$/);
  // The cells are not what is selected: their headers are not marked.
  await expect(page.getByTestId('header-mark-cols')).toHaveCount(0);

  await tab(page, 'shapeFormat').click();
  await menu(page, 'shape.fill').click();
  await page.locator('[data-color="#FF0000"], [data-color="FF0000"]').last().click();
  await expect.poll(() => painted(page, [255, 0, 0])).toBe(true);
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, [255, 0, 0])).toBe(false);
  await page.keyboard.press('Control+y');
  await expect.poll(() => painted(page, [255, 0, 0])).toBe(true);

  // The galleries are on the ribbon; the whole list has every kind of shape.
  await expect(command(page, 'insert.shape.cloud')).toBeVisible();
  await expect(page.locator('[data-testid^="format.wordArtMenu-menu-strip-"]')).toHaveCount(3);
  await menu(page, 'insert.shapes').click();
  await expect(page.locator('[role="menu"] [data-command^="insert.shape."]')).toHaveCount(157);
  await page.keyboard.press('Escape');

  // Another geometry, an outline, an effect and a description.
  await menu(page, 'shape.change').click();
  await command(page, 'shape.change.hexagon').click();
  await command(page, 'shape.altText').click();
  await page.getByTestId('cell-picture-alt-text').fill('Red area');
  await page.getByTestId('cell-picture-alt-ok').click();
  // Ctrl+1 on an object: its pane.
  await page.keyboard.press('Control+1');
  await expect(page.getByTestId('format-shape')).toBeVisible();

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = test.info().outputPath('drawn.xlsx');
  await (await download).saveAs(saved);
  await page.reload();
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await openFile(page, saved);
  await expect.poll(() => painted(page, [255, 0, 0])).toBe(true);
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(frame(page)).toHaveCount(1);
  await tab(page, 'shapeFormat').click();
  await command(page, 'shape.altText').click();
  await expect(page.getByTestId('cell-picture-alt-text')).toHaveValue('Red area');
  expect(errors).toEqual([]);
});

test('a picture takes a style, a border and a size on Picture Format', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await openFile(page, join(corpus, 'drawing-objects-1.xlsx'));
  await expect(page.getByLabel('Name box')).toHaveValue('A1');
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  await expect
    .poll(async () => {
      await page.mouse.click(c.x + 173, c.y + 80);
      return frame(page).count();
    })
    .toBe(1);
  await expect(tab(page, 'shapeFormat')).toHaveCount(0);
  await tab(page, 'pictureFormat').click();
  await expect(page.locator('[data-testid^="picture.quickStyles-menu-strip-"]')).toHaveCount(7);
  // Artistic Effects draws the picture with each effect.
  await menu(page, 'picture.artistic').click();
  await expect(
    page.locator('[role="menu"] img[src^="data:"], [role="menu"] img[src^="blob:"]').nth(3),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  // The gallery takes the focus and gives it back.
  await menu(page, 'picture.quickStyles').click();
  await expect(page.getByTestId('picture.quickStyles-menu-panel')).toBeVisible();
  await page.keyboard.press('Escape');
  // A picture has a page of its own in the pane, and no text.
  await page.keyboard.press('Control+1');
  await expect(page.getByTestId('format-page-picture')).toBeVisible();
  await expect(page.getByTestId('format-text-options')).toBeHidden();
  await page.keyboard.press('Control+1');
  await menu(page, 'picture.border').click();
  await page.locator('[data-color="#FF0000"], [data-color="FF0000"]').last().click();
  await menu(page, 'picture.border').click();
  await page.locator('[data-border-weight="6"]').click();
  await expect.poll(() => painted(page, [255, 0, 0])).toBe(true);
  // The height box: the width follows.
  const was = (await frame(page).boundingBox())!;
  const height = page.getByLabel(/^Height/).first();
  await height.fill('2');
  await height.press('Enter');
  await expect.poll(async () => Math.round((await frame(page).boundingBox())!.height)).toBe(192);
  const now = (await frame(page).boundingBox())!;
  expect(Math.abs(now.width / now.height - was.width / was.height)).toBeLessThan(0.02);

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await (await download).saveAs(test.info().outputPath('picture.xlsx'));

  // From a shape, which has a text box, to the picture: the keys still reach the sheet.
  await tab(page, 'insert').click();
  await menu(page, 'insert.shapes').click();
  await command(page, 'insert.shape.ellipse').click();
  await page.mouse.move(c.x + 800, c.y + 300);
  await page.mouse.down();
  await page.mouse.move(c.x + 850, c.y + 340);
  await page.mouse.move(c.x + 900, c.y + 380);
  await page.mouse.up();
  await expect(tab(page, 'shapeFormat')).toHaveCount(1);
  await page.mouse.click(c.x + 173, c.y + 80);
  await expect(tab(page, 'pictureFormat')).toHaveCount(1);
  await page.keyboard.press('Control+1');
  await expect(page.getByTestId('format-page-picture')).toBeVisible();
  await page.keyboard.press('Control+z');

  // Picture Layout: a diagram with the picture and a place for its caption, one undo step.
  await tab(page, 'pictureFormat').click();
  await menu(page, 'picture.layout').click();
  await page.locator('[data-picture-layout="pictureStrip"]').click();
  await expect(page.getByTestId('smartart-selection')).toHaveCount(1);
  await expect(tab(page, 'pictureFormat')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await expect(page.getByTestId('smartart-selection')).toHaveCount(0);

  // The pages have it too, not a grey stand-in.
  await tab(page, 'view').click();
  await command(page, 'view.pageLayout').click();
  await expect
    .poll(() =>
      page.getByTestId('page-layout-page-0').evaluate((el) => {
        const c = el.querySelector('canvas')!;
        const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
        const [seen, grey] = [new Set<number>(), 0xe0e0e0];
        for (let i = 0; i < d.length; i += 4)
          seen.add((d[i]! << 16) | (d[i + 1]! << 8) | d[i + 2]!);
        return seen.has(0xff0000) && !seen.has(grey);
      }),
    )
    .toBe(true);
  expect(errors).toEqual([]);
});

test('WordArt is put in the middle of the view', async ({ page }) => {
  await tab(page, 'insert').click();
  await menu(page, 'insert.wordArtMenu').click();
  await expect(
    page.locator('[data-testid="word-art"] [data-command^="insert.wordArt."]'),
  ).toHaveCount(20);
  await command(page, 'insert.wordArt.1').click();
  await expect(frame(page)).toHaveCount(1);
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  const b = (await frame(page).boundingBox())!;
  expect(Math.abs(b.x + b.width / 2 - c.x - c.width / 2)).toBeLessThan(3);
  expect(Math.abs(b.y + b.height / 2 - c.y - c.height / 2)).toBeLessThan(3);
  await expect.poll(() => painted(page, [47, 111, 181])).toBe(true);
  // One step.
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, [47, 111, 181])).toBe(false);
});
