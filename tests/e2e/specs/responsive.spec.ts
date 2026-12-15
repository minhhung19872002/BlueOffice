import { expect, test, type Page } from '@playwright/test';

// Narrow to wide windows (phone, tablet, laptop, desktop), light and dark: the page never
// scrolls sideways (only the document area may), the ribbon tab strip stays one row as in the
// desktop apps, and the status bar keeps its position / zoom readouts inside the window.
const sizes = [
  [375, 812],
  [768, 1024],
  [1366, 768],
  [1920, 1080],
] as const;
const apps = [
  { path: '/doc', ready: (p: Page) => expect(p.getByTestId('status-bar')).toBeVisible() },
  { path: '/sheet', ready: (p: Page) => expect(p.getByTestId('sheet-canvas')).toBeVisible() },
  { path: '/slide', ready: (p: Page) => expect(p.getByTestId('ribbon')).toBeVisible() },
];

for (const scheme of ['light', 'dark'] as const) {
  for (const [width, height] of sizes) {
    test.describe(`${width}×${height} ${scheme}`, () => {
      test.use({ viewport: { width, height }, colorScheme: scheme });
      for (const app of apps) {
        test(`${app.path} fits the window`, async ({ page }) => {
          await page.goto(app.path);
          await app.ready(page);
          const m = await page.evaluate(() => {
            const vw = document.documentElement.clientWidth;
            const tabs = document.querySelector<HTMLElement>(
              '[data-testid="ribbon"] [role="tablist"]',
            );
            const tab = tabs?.querySelector<HTMLElement>('[role="tab"]');
            const inView = (sel: string) => {
              const el = document.querySelector(sel);
              if (!el) return null;
              const r = el.getBoundingClientRect();
              return r.width > 0 && r.left >= -1 && r.right <= vw + 1;
            };
            return {
              pageScroll: document.documentElement.scrollWidth - vw,
              bodyScroll: document.body.scrollWidth - document.body.clientWidth,
              tabRows:
                tabs && tab
                  ? Math.round(
                      tabs.getBoundingClientRect().height / tab.getBoundingClientRect().height,
                    )
                  : 1,
              bar: inView('[data-testid="status-bar"]'),
              zoom: inView('[data-testid="status-zoom"]'),
            };
          });
          expect(m.pageScroll, 'page scrolls sideways').toBeLessThanOrEqual(0);
          expect(m.bodyScroll, 'body scrolls sideways').toBeLessThanOrEqual(0);
          expect(m.tabRows, 'ribbon tabs in one row').toBe(1);
          expect(m.bar, 'status bar inside the window').toBe(true);
          if (m.zoom !== null) expect(m.zoom, 'zoom readout inside the window').toBe(true);
        });
      }
    });
  }
}

test('BlueDoc fits the page width on a phone and keeps 100 % on a wide window', async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 740 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const zoom = page.getByTestId('status-zoom');
  await expect(zoom).not.toHaveText(/100\s*%/);
  const box = await page.locator('canvas').first().boundingBox();
  expect(box, 'the page is drawn').not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(0);
  expect(box!.x + box!.width).toBeLessThanOrEqual(375);

  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await expect(page.getByTestId('status-zoom')).toHaveText(/100\s*%/);
});

// BlueDoc with a document: every ribbon tab and a task pane stay inside the window at each
// size, light and dark (the tab strip may scroll, the page itself never).
for (const scheme of ['light', 'dark'] as const) {
  for (const [width, height] of sizes) {
    test(`BlueDoc document, ribbon tabs and task pane fit ${width}×${height} ${scheme}`, async ({
      page,
    }) => {
      test.setTimeout(90_000);
      await page.emulateMedia({ colorScheme: scheme });
      await page.setViewportSize({ width, height });
      await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
      await page.goto('/doc');
      await page.getByTestId('new-document').click();
      await expect(page.getByTestId('caret')).toBeVisible();
      const overflow = () =>
        page.evaluate(() => {
          const vw = document.documentElement.clientWidth;
          const panel = document.querySelector('[role="tabpanel"]')?.getBoundingClientRect();
          return {
            page: document.documentElement.scrollWidth - vw,
            panel: panel ? Math.max(0, panel.right - vw - 1, -panel.left - 1) : 0,
          };
        });
      const tabs = page.getByRole('tablist').first().getByRole('tab');
      const count = await tabs.count();
      for (let i = 0; i < count; i++) {
        await tabs.nth(i).scrollIntoViewIfNeeded();
        await tabs.nth(i).click();
        const o = await overflow();
        const name = await tabs.nth(i).innerText();
        expect(o.page, `${name}: page scrolls sideways`).toBeLessThanOrEqual(0);
        expect(o.panel, `${name}: ribbon panel outside the window`).toBe(0);
      }
      // On a phone the Mailings groups are collapsed: run the command from command search.
      await page.keyboard.press('Alt+q');
      await page.getByTestId('command-search-input').fill('Step-by-step merge wizard');
      await page.keyboard.press('Enter');
      const wizard = page.getByTestId('merge-wizard');
      await expect(wizard).toBeVisible();
      const box = (await wizard.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(-1);
      expect(box.x + box.width).toBeLessThanOrEqual(width + 1);
      expect((await overflow()).page).toBeLessThanOrEqual(0);
    });
  }
}
