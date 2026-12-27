import { expect, test, type Browser, type Page } from '@playwright/test';

// The text size of Windows (Settings › Accessibility, 100–225 %) enlarges the web view of the
// desktop apps as a whole. Documents keep their size: at 100 % zoom a page, a column and a slide
// have the same number of screen pixels at every text size, as in other office programs. Here
// the display is at 125 % and the web view grows like the desktop shell's: by the pixel ratio,
// with a smaller window in CSS pixels.

const DISPLAY = 1.25;
const SIZES = [1, 1.1, 1.5];

async function atTextSize(browser: Browser, size: number, run: (page: Page) => Promise<void>) {
  const ratio = DISPLAY * size;
  const context = await browser.newContext({
    deviceScaleFactor: ratio,
    viewport: { width: Math.round(2400 / ratio), height: Math.round(1500 / ratio) },
  });
  const page = await context.newPage();
  await page.addInitScript((scale) => {
    localStorage.setItem('blueoffice.language', 'en-US');
    const tag = () => {
      if (!document.documentElement) return false;
      document.documentElement.dataset.textScale = String(scale);
      return true;
    };
    if (!tag()) {
      const wait = new MutationObserver(() => {
        if (tag()) wait.disconnect();
      });
      wait.observe(document, { childList: true });
    }
  }, size);
  try {
    await run(page);
  } finally {
    await context.close();
  }
}

/** Box of the element in screen pixels. */
async function box(page: Page, selector: string, size: number) {
  const b = (await page.locator(selector).first().boundingBox())!;
  const k = DISPLAY * size;
  return { x: b.x * k, y: b.y * k, width: b.width * k, height: b.height * k };
}

test('BlueDoc: page, caret, clicks, selection and ruler', async ({ browser }) => {
  const seen: { size: number; at: number[] }[] = [];
  for (const size of SIZES) {
    await atTextSize(browser, size, async (page) => {
      await page.goto('/doc');
      await page.getByTestId('new-document').click();
      await expect(page.getByTestId('caret')).toBeVisible();
      await page.keyboard.type('Hello wide world');
      await expect(page.getByTestId('status-zoom')).toHaveText('100%');
      const paper = await box(page, '.bo-page', size);
      const caret = async () => (await box(page, '[data-testid="caret"]', size)).x - paper.x;
      await expect.poll(caret).toBeGreaterThan(200);
      const end = await caret();
      await page.keyboard.press('Home');
      await expect.poll(caret).toBeLessThan(end - 50);
      const start = await caret();
      // A click three quarters along the line puts the caret there.
      const y = (await page.getByTestId('caret').boundingBox())!;
      const k = DISPLAY * size;
      await page.mouse.click((paper.x + start + (end - start) * 0.75) / k, y.y + y.height / 2);
      await expect.poll(caret).toBeGreaterThan(start + 20);
      const clicked = await caret();
      await page.keyboard.press('Shift+Home');
      const marked = page.locator('.bo-overlay .bo-sel').first();
      await expect(marked).toBeVisible();
      const selection = (await marked.boundingBox())!.width * k;
      const margin = (await box(page, '[data-testid="ruler-left-indent"]', size)).x - paper.x;
      // The canvas is shown pixel for pixel.
      const [bitmap, shown] = await page
        .locator('.bo-page canvas')
        .first()
        .evaluate((c: HTMLCanvasElement) => [c.width, c.getBoundingClientRect().width]);
      expect(Math.abs(bitmap! - shown! * k)).toBeLessThan(0.1);
      seen.push({
        size,
        at: [paper.width, paper.height, start, end, clicked, selection, margin],
      });
    });
  }
  // A4 or Letter: the width in inches at 120 pixels per inch.
  const inches = seen[0]!.at[0]! / (96 * DISPLAY);
  expect(Math.min(Math.abs(inches - 8.27), Math.abs(inches - 8.5))).toBeLessThan(0.02);
  for (const s of seen.slice(1)) {
    s.at.forEach((v, i) => {
      // The marker of the ruler has a size of its own (it belongs to the interface).
      const room = i === 6 ? 8 : 1.6;
      expect(Math.abs(v - seen[0]!.at[i]!), `value ${i} at ${s.size}`).toBeLessThan(room);
    });
  }
});

test('BlueSheet: cells, clicks and the cell being edited', async ({ browser }) => {
  const seen: number[][] = [];
  for (const size of SIZES) {
    await atTextSize(browser, size, async (page) => {
      await page.goto('/sheet');
      await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
      const overlay = page.getByTestId('sheet-overlay');
      await expect(overlay).toHaveAttribute('data-sel', 'A1');
      const selected = () =>
        page.getByTestId('fill-handle').evaluate((el) => {
          const r = el.parentElement!.getBoundingClientRect();
          return [r.left, r.top, r.width, r.height];
        });
      await expect(page.getByTestId('fill-handle')).toBeVisible();
      const k = DISPLAY * size;
      const grid = await box(page, '[data-testid="sheet-canvas"]', size);
      const [ax, ay, aw, ah] = (await selected()).map((v) => v * k) as [
        number,
        number,
        number,
        number,
      ];
      // Two columns and three rows further: C4.
      await page.mouse.click((ax + 2.5 * aw) / k, (ay + 3.5 * ah) / k);
      await expect(overlay).toHaveAttribute('data-sel', 'C4');
      const c = (await selected()).map((v) => v * k);
      seen.push([ax - grid.x, ay - grid.y, aw, ah, c[0]! - grid.x, c[1]! - grid.y]);
      await page.keyboard.type('Test');
      await page.keyboard.press('Enter');
      await expect(overlay).toHaveAttribute('data-sel', 'C5');
    });
  }
  for (const s of seen.slice(1))
    s.forEach((v, i) => expect(Math.abs(v - seen[0]![i]!), `value ${i}`).toBeLessThan(2.6));
});

test('BlueSlide: the slide at 100 %', async ({ browser }) => {
  const widths: number[] = [];
  for (const size of SIZES) {
    await atTextSize(browser, size, async (page) => {
      await page.goto('/slide');
      await page.getByTestId('new-presentation').click();
      const slide = page.getByTestId('slide-overlay');
      await expect(slide).toBeVisible();
      const zoom = async () =>
        Number((await page.getByTestId('status-zoom').innerText()).replace(/\D/g, ''));
      // The number says how large the slide is, at every text size.
      const width = (await box(page, '[data-testid="slide-overlay"]', size)).width;
      widths.push(width / (await zoom()));
      // The drawing is shown pixel for pixel, never between two pixels (blurred text).
      const canvas = page.locator('canvas[class*="mainSlide"]');
      for (let step = 0; step < 3; step++) {
        const off = () =>
          canvas.evaluate((c: HTMLCanvasElement) => {
            const r = c.getBoundingClientRect();
            const k = window.devicePixelRatio;
            const far = (v: number) => Math.abs(v - Math.round(v));
            return Math.max(
              far(r.left * k),
              far(r.top * k),
              Math.abs(r.width * k - c.width),
              Math.abs(r.height * k - c.height),
            );
          });
        await expect.poll(off, `text size ${size}, zoom step ${step}`).toBeLessThan(0.05);
        await page.getByTestId('status-zoom-in').click();
      }
    });
  }
  for (const w of widths) expect(w / widths[0]!).toBeCloseTo(1, 1);
});
