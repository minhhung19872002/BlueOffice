import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Quick Styles, WordArt, theme effects, Reset, text to a smart diagram, the colour modes of the
// view, the monitor of the show, screenshots and screen recordings, the Record and Help tabs.

const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');

const errors: string[] = [];

test.beforeEach(async ({ page }) => {
  errors.length = 0;
  page.on('pageerror', (e) => errors.push(e.message));
  // The system picker cannot be driven: a canvas stands in for the shared window.
  await page.addInitScript(() => {
    navigator.mediaDevices.getDisplayMedia = () => {
      const c = document.createElement('canvas');
      c.width = 320;
      c.height = 200;
      const ctx = c.getContext('2d')!;
      let n = 0;
      const draw = () => {
        ctx.fillStyle = n++ % 2 ? '#0a7' : '#07a';
        ctx.fillRect(0, 0, 320, 200);
      };
      draw();
      setInterval(draw, 50);
      return Promise.resolve(c.captureStream(20));
    };
  });
  await page.goto('/slide');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở', exact: true }).click();
  await (await chooser).setFiles(deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
});

test.afterEach(() => expect(errors).toEqual([]));

const tab = (page: Page, id: string) =>
  page.locator(`[data-testid="ribbon"] [role="tab"][data-tab="${id}"]`).click();

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function fromMenu(page: Page, menu: string, id: string) {
  await page.getByTestId(`${menu}-menu`).first().click();
  await page.getByTestId(`${menu}-menu-panel`).locator(`[data-command="${id}"]`).first().click();
}

/** A tile of the whole shape style gallery on the Shape tab. */
async function fromStrip(page: Page, id: string) {
  await page.getByTestId('shape-styles-gallery').first().click();
  await page.getByTestId('quick-styles').locator(`[data-command="${id}"]`).click();
}

/** Pixels of the slide being edited. */
const pixels = (page: Page) =>
  page
    .getByTestId('slide-stage')
    .locator('canvas')
    .first()
    .evaluate((c) => (c as HTMLCanvasElement).toDataURL());

/** Selects the object at a point of the slide (fractions of its size). */
async function select(page: Page, fx: number, fy: number) {
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.click(o.x + o.width * fx, o.y + o.height * fy);
  await expect(cmd(page, 'format.bold')).toBeEnabled();
}

/** Runs `act` and waits for the slide to be drawn differently. */
async function changes(page: Page, act: () => Promise<unknown>) {
  await page.waitForTimeout(300);
  const before = await pixels(page);
  await act();
  await expect.poll(() => pixels(page)).not.toBe(before);
}

test('WordArt, its style, a quick style and theme effects', async ({ page }) => {
  await tab(page, 'insert');
  await changes(page, () => fromMenu(page, 'insert.wordArtMenu', 'insert.wordArt.4'));
  await tab(page, 'shapeFormat');
  await changes(page, () => fromMenu(page, 'format.wordArtMenu', 'format.wordArt.9'));
  await changes(page, () => fromStrip(page, 'format.quickStyle.37'));
  await tab(page, 'design');
  await changes(page, () => fromMenu(page, 'design.effectsMenu', 'design.effects.glow'));
  await changes(page, () => page.keyboard.press('Control+z'));
});

test('Reset puts a moved placeholder back', async ({ page }) => {
  await tab(page, 'home');
  // What the layout says, then the same again after a move.
  await cmd(page, 'slide.reset').click();
  await page.waitForTimeout(500);
  const before = await pixels(page);
  await select(page, 0.48, 0.3);
  await changes(page, async () => {
    for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowDown');
  });
  await cmd(page, 'slide.reset').click();
  await expect.poll(() => pixels(page)).toBe(before);
});

test('text becomes a smart diagram', async ({ page }) => {
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 /);
  await tab(page, 'home');
  await select(page, 0.2, 0.29);
  await changes(page, () => fromMenu(page, 'format.toDiagramMenu', 'format.toSmartArt.process'));
});

test('Grayscale and Black and White change the view, not the file', async ({ page }) => {
  await tab(page, 'view');
  const stage = page.getByTestId('slide-stage').locator('canvas').first();
  for (const mode of ['grayscale', 'blackWhite', 'color']) {
    await cmd(page, `view.${mode}`).click();
    await expect(stage).toHaveAttribute('data-color-mode', mode);
    await expect(cmd(page, `view.${mode}`)).toHaveAttribute('aria-pressed', 'true');
  }
  await expect(page.getByTestId('status-modified')).toHaveCount(0);
});

test('Slide Show: monitor list and presenter view choice', async ({ page }) => {
  await tab(page, 'slideShow');
  await expect(page.getByTestId('ribbon-monitor')).toHaveValue('auto');
  const box = cmd(page, 'show.usePresenter');
  await box.click();
  const stored = () => page.evaluate(() => localStorage.getItem('bo.slide.monitor'));
  await expect.poll(stored).toContain('"presenter":false');
});

test('Record: a screenshot, a screen recording, a show file', async ({ page }) => {
  await tab(page, 'record');
  await changes(page, () => fromMenu(page, 'insert.screenshot', 'insert.screenshot'));
  // The new picture brought its own tab forward.
  await tab(page, 'record');
  await cmd(page, 'insert.screenRecording').click();
  await expect(page.getByTestId('screen-recording')).toBeVisible();
  await page.waitForTimeout(1200);
  await changes(page, () => page.getByTestId('screen-recording-stop').click());
  await expect(page.getByTestId('screen-recording')).toHaveCount(0);
  await tab(page, 'record');
  const download = page.waitForEvent('download');
  await cmd(page, 'file.saveAsShow').click();
  const file = await download;
  expect(file.suggestedFilename()).toMatch(/\.ppsx$/);
  expect(
    readFileSync(await file.path())
      .subarray(0, 2)
      .toString(),
  ).toBe('PK');
});

test('Help: shortcuts and lessons', async ({ page }) => {
  await tab(page, 'help');
  await cmd(page, 'help.training').click();
  await expect(page.getByTestId('training-pane')).toBeVisible();
  await cmd(page, 'options.shortcuts').click();
  await expect(page.getByRole('dialog')).toBeVisible();
});

test('prompts of a new slide, the Paragraph dialog, Format Shape and Replace Fonts', async ({
  page,
}) => {
  // Wide enough for every group of the Home tab.
  await page.setViewportSize({ width: 1600, height: 900 });
  await tab(page, 'home');
  await cmd(page, 'slide.new').click();
  const prompts = page.getByTestId('placeholder-prompt');
  await expect(prompts.first()).toBeVisible();
  // A table goes into the content placeholder, in one step.
  const inserts = page.getByTestId('placeholder-inserts');
  await inserts.locator('[data-insert="table"]').click();
  await page.locator('[data-cell="3x2"]').click();
  await expect(inserts).toHaveCount(0);
  await expect(prompts).toHaveCount(1);
  await page.keyboard.press('Control+z');
  await expect(inserts).toHaveCount(1);
  await expect(page.getByTestId('selection-box')).toHaveCount(0);
  // So does a diagram.
  await inserts.locator('[data-insert="diagram"]').click();
  await page.getByTestId('smartart-ok').click();
  await expect(inserts).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await expect(inserts).toHaveCount(1);
  // Never in the thumbnails.
  await expect(
    page.locator('[data-testid^="thumb-"] [data-testid="placeholder-prompt"]'),
  ).toHaveCount(0);

  await page.getByTestId('thumb-1').click();
  await expect(prompts).toHaveCount(0);
  await select(page, 0.48, 0.3);
  // Esc closes the dialog only: the object stays selected.
  await cmd(page, 'format.paragraphDialog').click();
  await expect(page.getByTestId('paragraph-dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('paragraph-dialog')).toHaveCount(0);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await cmd(page, 'format.paragraphDialog').click();
  await page.getByTestId('paragraph-align').selectOption('distribute');
  await page.getByTestId('paragraph-tabs').click();
  await page.getByTestId('slide-tabs-pos').fill('1.5');
  await page.getByTestId('slide-tabs-decimal').click();
  await page.getByTestId('slide-tabs-set').click();
  await expect(page.getByTestId('slide-tabs-list').locator('option')).toHaveCount(1);
  await page.getByTestId('slide-tabs-ok').click();
  await changes(page, () => page.getByTestId('paragraph-ok').click());

  await fromMenu(page, 'edit.replace', 'edit.replaceFonts');
  await expect(page.getByTestId('replace-fonts-from')).not.toHaveValue('');
  await page.getByTestId('replace-fonts-to').selectOption('Tinos');
  await changes(page, () => page.getByTestId('replace-fonts-ok').click());
  await expect(page.getByTestId('replace-fonts-from').locator('option')).toContainText(['Tinos']);
  await page.keyboard.press('Escape');

  await tab(page, 'insert');
  await fromMenu(page, 'insert.wordArtMenu', 'insert.wordArt.4');
  await tab(page, 'home');
  await cmd(page, 'format.shapePane').click();
  await page.getByTestId('format-page-size').click();
  const x = page.getByTestId('format-x');
  await changes(page, async () => {
    await x.fill('1');
    await x.press('Enter');
  });
  await expect(x).toHaveValue('1');
  await page.getByTestId('format-page-paint').click();
  for (const kind of ['gradient', 'pattern', 'solid'])
    await changes(page, () => page.getByTestId(`format-fill-${kind}`).click());
  // Shape Fill offers the same theme colours; the pane shows the choice.
  await page.getByTestId('format.fillMenu-menu').first().click();
  await changes(page, () => page.locator('[data-color="accent2"]').click());
  await expect(page.getByTestId('format-fill-solid')).toBeChecked();
  await changes(page, () => page.keyboard.press('Control+z'));
  // Undo works from the pane.
  await page.getByTestId('format-fill-solid').focus();
  await changes(page, () => page.keyboard.press('Control+z'));
  await expect(page.getByTestId('format-fill-pattern')).toBeChecked();
  await page.getByTestId('format-section-line').click();
  await changes(page, () => page.getByTestId('format-line-solid').click());
});
