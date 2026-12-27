import { expect, test, type Page } from '@playwright/test';
import { insertDocTable } from './docRibbon';

async function desktopLook(page: Page) {
  await page.addInitScript(() => {
    localStorage.setItem('blueoffice.language', 'en-US');
    localStorage.setItem('blueoffice.webLayout', 'classic');
    const tag = () => {
      if (document.documentElement) document.documentElement.dataset.os = 'windows';
      return !!document.documentElement;
    };
    if (!tag()) {
      const o = new MutationObserver(() => tag() && o.disconnect());
      o.observe(document, { childList: true });
    }
  });
}

// The desktop look: every tab of the ribbon is as high as the others, so the page never moves.
// Wider letters stand for the interface font of other systems (Ubuntu's, 2026-12-25): the groups
// shrink to icons at widths where they keep their names here.
for (const [width, spacing] of [
  [1282, 0],
  [1165, 0],
  [1165, 0.7],
] as const) {
  const font = spacing ? ' in a wider font' : '';
  test(`all tabs of the ribbon have one height at ${width} px${font}`, async ({ page }) => {
    await desktopLook(page);
    await page.setViewportSize({ width, height: 780 });
    await page.goto('/doc');
    await page.getByTestId('new-document').click();
    await expect(page.getByTestId('caret')).toBeVisible();
    if (spacing)
      await page.addStyleTag({
        content: `[data-testid="ribbon"] * { letter-spacing: ${spacing}px }`,
      });
    // A table and the header it stands under: their tabs too.
    await page.getByRole('tab', { name: 'Insert', exact: true }).click();
    await insertDocTable(page);
    const high: Record<string, string[]> = {};
    const measure = async () => {
      const ids = await page
        .locator('[data-testid="ribbon"] [role="tab"][data-tab]')
        .evaluateAll((tabs) => tabs.map((t) => (t as HTMLElement).dataset.tab ?? ''));
      for (const id of ids) {
        await page.locator(`[data-testid="ribbon"] [role="tab"][data-tab="${id}"]`).click();
        await page.waitForTimeout(150);
        // The body keeps the tallest tab's height: a tab's own height is that of its content.
        const h = await page
          .locator('[data-testid="ribbon"] [role="tabpanel"][data-state="active"]')
          .evaluate((panel) => {
            const body = panel.parentElement!;
            const kept = body.style.minHeight;
            body.style.minHeight = '0';
            const own = panel.getBoundingClientRect().height;
            body.style.minHeight = kept;
            const inner = [...panel.querySelectorAll<HTMLElement>(':scope > [data-group]')].map(
              (g) => {
                const items = g.firstElementChild as HTMLElement;
                const top = items.getBoundingClientRect().top;
                const end = Math.max(
                  0,
                  ...[...items.children].map((c) => c.getBoundingClientRect().bottom - top),
                );
                return `${g.dataset.group} ${Math.round(end)}`;
              },
            );
            return { own: Math.round(own), inner };
          });
        (high[h.own] ??= []).push(`${id} (${h.inner.join(', ')})`);
      }
    };
    await expect(page.locator('[data-tab="tableDesign"]')).toBeVisible();
    await measure();
    const box = (await page.locator('.bo-page').first().boundingBox())!;
    await page.mouse.dblclick(box.x + box.width * 0.4, box.y + 25);
    await expect(page.locator('[data-tab="headerFooter"]')).toBeVisible();
    await measure();
    expect(Object.keys(high), JSON.stringify(high, null, 1)).toHaveLength(1);
  });
}

// Home › Styles: the room left over shows more styles, and the corner button stays clear.
test('the style gallery takes the free room of the Home tab', async ({ page }) => {
  await desktopLook(page);
  await page.setViewportSize({ width: 1165, height: 780 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const tiles = page.getByTestId('styles-gallery').locator('[data-style-id]');
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect.poll(() => tiles.count()).toBeGreaterThanOrEqual(3);
  const narrow = await tiles.count();
  await page.setViewportSize({ width: 1700, height: 780 });
  await expect.poll(() => tiles.count()).toBeGreaterThan(narrow);
  const free = await page
    .locator('[data-testid="ribbon"] [role="tabpanel"][data-state="active"]')
    .evaluate(
      (p) => p.getBoundingClientRect().right - p.lastElementChild!.getBoundingClientRect().right,
    );
  expect(free).toBeGreaterThanOrEqual(0);
});

test('boxes and buttons of the ribbon use its font', async ({ page }) => {
  await desktopLook(page);
  await page.setViewportSize({ width: 1500, height: 780 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const ribbon = page.getByTestId('ribbon');
  for (const id of ['home', 'layout', 'references', 'review']) {
    await ribbon.locator(`[role="tab"][data-tab="${id}"]`).click();
    // The browser's own font for form controls would show as another family.
    const other = await ribbon.evaluate((el) => {
      const family = getComputedStyle(el).fontFamily;
      return [...el.querySelectorAll('button, input, select')]
        .filter((c) => getComputedStyle(c).fontFamily !== family)
        .map((c) => c.getAttribute('aria-label') ?? c.textContent);
    });
    expect(other, id).toEqual([]);
  }
});
