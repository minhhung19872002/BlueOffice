import { expect, test, type Page } from '@playwright/test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runSlideCommand } from './slideRibbon';

// Theme colours of text, highlight and background; the Format pane of shapes, pictures and the
// background: textures, compound and gradient outlines, inner shadows, columns, crop.

const corpus = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'corpus', 'slide');
const errors: string[] = [];

test.beforeEach(async ({ page }) => {
  errors.length = 0;
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở', exact: true }).click();
  await (await chooser).setFiles(join(corpus, 'slide-text-bullets.pptx'));
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
});

test.afterEach(() => expect(errors).toEqual([]));

const tab = (page: Page, id: string) =>
  page.locator(`[data-testid="ribbon"] [role="tab"][data-tab="${id}"]`).click();

const pixels = (page: Page) =>
  page
    .getByTestId('slide-stage')
    .locator('canvas')
    .first()
    .evaluate((c) => (c as HTMLCanvasElement).toDataURL());

/** Runs `act` and waits for the slide to be drawn differently. */
async function changes(page: Page, act: () => Promise<unknown>) {
  await page.waitForTimeout(300);
  const before = await pixels(page);
  await act();
  await expect.poll(() => pixels(page)).not.toBe(before);
}

/** Types a number into a field of the pane. */
async function number(page: Page, id: string, value: string) {
  await page.getByTestId(id).fill(value);
  await page.getByTestId(id).press('Enter');
}

async function drawRect(page: Page) {
  await tab(page, 'insert');
  await runSlideCommand(page, 'insert.rect');
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.move(o.x + o.width * 0.3, o.y + o.height * 0.4);
  await page.mouse.down();
  await page.mouse.move(o.x + o.width * 0.6, o.y + o.height * 0.8, { steps: 5 });
  await page.mouse.up();
}

test('text, highlight and background take the colours of the theme', async ({ page }) => {
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.click(o.x + o.width * 0.48, o.y + o.height * 0.3);
  await tab(page, 'home');
  for (const id of ['format.colorMenu', 'format.highlightMenu']) {
    await changes(page, async () => {
      await page.getByTestId(`${id}-menu`).first().click();
      await page.locator('[data-color="accent2-60-40"]').click();
    });
  }
  await tab(page, 'design');
  await changes(page, async () => {
    await page.getByTestId('design.backgroundMenu-menu').first().click();
    await page.locator('[data-color="accent1-20-80"]').click();
  });
});

test('the background takes a texture, on every slide, and goes back', async ({ page }) => {
  await tab(page, 'design');
  await page.getByTestId('design.backgroundMenu-menu').first().click();
  await page.locator('[data-command="design.formatBackground"]:visible').first().click();
  await expect(page.getByTestId('format-background')).toBeVisible();
  await changes(page, () => page.getByTestId('format-background-fill-picture').click());
  await changes(page, async () => {
    await page.getByTestId('format-background-fill-texture').click();
    await page.locator('[data-tile="oak"]').click();
  });
  await changes(page, () => number(page, 'format-background-fill-sx', '50'));
  await page.getByTestId('format-background-all').click();
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('format-background-fill-picture')).toBeChecked();
  await expect(page.getByTestId('format-background-fill-sx')).toHaveValue('50');
  await page.getByTestId('thumb-1').click();
  await changes(page, () => page.getByTestId('format-background-reset').click());
  await expect(page.getByTestId('format-background-fill-solid')).toBeChecked();
  await expect(page.getByTestId('format-background-reset')).toBeDisabled();
});

test('a shape: outline, inner shadow, proportions, columns', async ({ page }) => {
  await drawRect(page);
  await tab(page, 'home');
  await page.locator('[data-command="format.shapePane"]:visible').first().click();
  await page.getByTestId('format-section-line').click();
  await page.getByTestId('format-line-solid').click();
  await changes(page, () => number(page, 'format-line-width', '12'));
  await changes(page, async () => {
    await page.getByTestId('format-line-compound').click();
    await page.locator('[data-tile="thickThin"]').click();
  });
  await changes(page, () => page.getByTestId('format-line-gradient').click());
  await page.getByTestId('format-page-effects').click();
  await page.getByTestId('format-section-shadow').click();
  await changes(page, async () => {
    await page.getByTestId('format-shadow-presets').click();
    await page.locator('[data-tile="inner-45"]').click();
  });
  await page.getByTestId('format-page-size').click();
  const width = page.getByTestId('format-w');
  const before = Number(await width.inputValue());
  // The box is ticked once the engine answered.
  await page.getByTestId('format-lock-aspect').click();
  await expect(page.getByTestId('format-lock-aspect')).toBeChecked();
  await changes(page, () => number(page, 'format-scale-h', '50'));
  await expect.poll(async () => Number(await width.inputValue())).toBeCloseTo(before / 2, 1);
  await page.getByTestId('format-section-textBox').click();
  await number(page, 'format-columns', '2');
  await expect(page.getByTestId('format-column-gap')).toBeEnabled();
});

test('a picture has a page of its own', async ({ page }) => {
  const buffer = await page.getByTestId('slide-stage').screenshot();
  await tab(page, 'insert');
  const chooser = page.waitForEvent('filechooser');
  await runSlideCommand(page, 'insert.picture');
  await (await chooser).setFiles({ name: 'photo.png', mimeType: 'image/png', buffer });
  // The ribbon turns to the picture's tab once it is there.
  await expect(page.getByTestId('selection-box')).toBeVisible();
  await tab(page, 'home');
  await page.locator('[data-command="format.shapePane"]:visible').first().click();
  await page.getByTestId('format-page-picture').click();
  await changes(page, () => number(page, 'format-picture-bright', '-60'));
  await page.getByTestId('format-section-pictureTransparency').click();
  await changes(page, () => number(page, 'format-picture-alpha', '50'));
  await page.getByTestId('format-section-crop').click();
  const w = Number(await page.getByTestId('format-crop-picture-w').inputValue());
  await changes(page, () => number(page, 'format-crop-picture-w', String((w * 2).toFixed(2))));
  await expect(page.getByTestId('format-crop-w')).toHaveValue(String(w));
});
