import { expect, test, type Page } from '../test';

/** CORE-INK-001 in BlueSheet: the Draw tab over the cells and Review › Hide Ink. */

type Pt = [number, number];
const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]:visible`).first();
const ribbonTab = (page: Page, name: string) =>
  page.getByRole('tab', { name, exact: true }).first().click();
const layer = (page: Page) => page.getByTestId('draw-layer');

/** Pixels of the grid close to `hex`: ink the engine has drawn, not the layer over it. */
const painted = (page: Page, hex: string) =>
  page.getByTestId('sheet-canvas').evaluate((el, want) => {
    const c = (el instanceof HTMLCanvasElement ? el : el.querySelector('canvas'))!;
    const { data } = c.getContext('2d')!.getImageData(0, 0, c.width, c.height);
    const rgb = [0, 2, 4].map((i) => parseInt(want.slice(i, i + 2), 16));
    let n = 0;
    for (let i = 0; i < data.length; i += 4)
      if (rgb.reduce((d, v, k) => d + Math.abs(data[i + k]! - v), 0) < 40) n += 1;
    return n;
  }, hex);

/** Drags through points of the cell area. */
async function drag(page: Page, pts: Pt[]) {
  const box = (await layer(page).boundingBox())!;
  const [first, ...rest] = pts;
  await page.mouse.move(box.x + first![0], box.y + first![1]);
  await page.mouse.down();
  for (const [x, y] of rest) await page.mouse.move(box.x + x, box.y + y, { steps: 8 });
  await page.mouse.up();
}

async function open(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await ribbonTab(page, 'Draw');
  return errors;
}

test('a pen draws over the cells, the erasers and undo take it away', async ({ page }) => {
  const errors = await open(page);
  await cmd(page, 'draw.color.red').click();
  await expect(cmd(page, 'draw.pen')).toHaveAttribute('aria-pressed', 'true');
  const red = 'C8261E';
  await drag(page, [
    [120, 100],
    [320, 100],
  ]);
  await expect.poll(() => painted(page, red)).toBeGreaterThan(100);
  const one = await painted(page, red);
  await drag(page, [
    [120, 160],
    [320, 160],
  ]);
  await expect.poll(() => painted(page, red)).toBeGreaterThan(one * 1.5);
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, red)).toBeLessThan(one * 1.2);

  await cmd(page, 'draw.eraserStroke').click();
  await drag(page, [
    [200, 80],
    [200, 120],
  ]);
  await expect.poll(() => painted(page, red)).toBe(0);
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, red)).toBeGreaterThan(100);

  // Escape gives the cells back.
  await page.keyboard.press('Escape');
  await expect(layer(page)).toHaveCount(0);
  await expect(cmd(page, 'draw.select')).toHaveAttribute('aria-pressed', 'true');
  expect(errors).toEqual([]);
});

test('ink in the lasso is an object that moves, and Hide Ink hides it', async ({ page }) => {
  const errors = await open(page);
  await cmd(page, 'draw.color.blue').click();
  await drag(page, [
    [120, 100],
    [320, 130],
  ]);
  const blue = '1F5FBF';
  await expect.poll(() => painted(page, blue)).toBeGreaterThan(100);
  await cmd(page, 'draw.lasso').click();
  await drag(page, [
    [90, 70],
    [360, 70],
    [360, 170],
    [90, 170],
  ]);
  await expect(layer(page)).toHaveCount(0);
  await expect(page.getByTestId('shape-turn')).toBeVisible();
  await page.keyboard.press('Delete');
  await expect.poll(() => painted(page, blue)).toBe(0);
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, blue)).toBeGreaterThan(100);

  await ribbonTab(page, 'Review');
  await cmd(page, 'review.hideInk').click();
  await expect.poll(() => painted(page, blue)).toBe(0);
  await expect(cmd(page, 'review.hideInk')).toHaveAttribute('aria-pressed', 'true');
  await cmd(page, 'review.hideInk').click();
  await expect.poll(() => painted(page, blue)).toBeGreaterThan(100);
  expect(errors).toEqual([]);
});

test('ink that looks like a shape becomes one', async ({ page }) => {
  await open(page);
  await cmd(page, 'draw.pen').click();
  const ring = Array.from({ length: 33 }, (_, i): Pt => {
    const a = (i * Math.PI) / 16;
    return [300 + 60 * Math.cos(a), 180 + 60 * Math.sin(a)];
  });
  await drag(page, ring);
  await cmd(page, 'draw.inkToShape').click();
  await expect(page.getByText('Converted 1 shapes; 0 strokes kept as ink.')).toBeVisible();
  await page.keyboard.press('Control+z');
  await cmd(page, 'draw.inkToShape').click();
  await expect(page.getByText('Converted 1 shapes; 0 strokes kept as ink.')).toBeVisible();
});
