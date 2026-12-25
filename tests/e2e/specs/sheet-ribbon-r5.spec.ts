import { expect, test, type Page } from '@playwright/test';

/** The desktop look (24 px rows). */
async function open(page: Page) {
  await page.addInitScript(() => {
    localStorage.setItem('blueoffice.language', 'en-US');
    localStorage.setItem('blueoffice.webLayout', 'classic');
  });
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await page.evaluate(() => (document.documentElement.dataset.os = 'windows'));
}

const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`);

/**
 * How much wider than in Segoe UI the ribbon's text is here: 1 on Windows, more where another
 * font takes its place. The windows below grow by it, so what is tested stays the same.
 */
async function textWidth(page: Page) {
  const w = await page.evaluate(() => {
    const c = document.createElement('canvas').getContext('2d')!;
    c.font = `100px ${getComputedStyle(document.querySelector('[role="tab"][data-tab]')!).fontFamily}`;
    return c.measureText('Freeze Panes Arrange All Switch Windows Page Break Preview').width;
  });
  return Math.max(1, w / SEGOE_UI);
}
const SEGOE_UI = 2715.82;

// A window 1602 px wide on a 125 % screen, with text at its normal size and at 110 %.
for (const [scale, width, level] of [
  [1.25, 1282, 'full'],
  [1.375, 1165, 'full'],
] as const)
  test.describe(`a ${width} px wide window`, () => {
    test.use({ deviceScaleFactor: scale, viewport: { width, height: 780 } });

    test('the grid stays where it is on every ribbon tab', async ({ page }) => {
      await open(page);
      const tops: Record<string, number> = {};
      for (const t of await page.locator('[role="tab"][data-tab]').all()) {
        const id = (await t.getAttribute('data-tab'))!;
        await t.click();
        tops[id] = (await page.getByTestId('sheet-canvas').boundingBox())!.y;
      }
      expect(Object.keys(tops)).toContain('page');
      const y = Object.values(tops);
      expect(Math.max(...y) - Math.min(...y), JSON.stringify(tops)).toBeLessThan(0.1);
    });

    test('View keeps the names of the large Window buttons', async ({ page }) => {
      await open(page);
      const wider = await textWidth(page);
      if (process.platform === 'win32') expect(wider).toBeCloseTo(1, 3);
      if (wider > 1.001)
        await page.setViewportSize({ width: Math.ceil(width * wider), height: 780 });
      await tab(page, 'view').click();
      const group = page.locator('[data-group="window"]');
      await expect(group).toHaveAttribute('data-level', level);
      for (const name of [
        /New\s+Window/,
        /Arrange\s+All/,
        /Freeze\s+Panes/,
        /Split/,
        /Switch\s+Windows/,
      ])
        await expect(group).toContainText(name);
    });
  });

test('Undo and Redo are grey with nothing to undo or redo', async ({ page }) => {
  await open(page);
  const quick = (id: string) => page.locator(`[data-command="qat:${id}"]`);
  await expect(quick('edit.undo')).toBeDisabled();
  await expect(quick('edit.redo')).toBeDisabled();
  await page.getByTestId('sheet-canvas').click({ position: { x: 200, y: 100 } });
  await page.keyboard.type('5');
  await page.keyboard.press('Enter');
  await expect(quick('edit.undo')).toBeEnabled();
  await page.keyboard.press('Control+z');
  await expect(quick('edit.undo')).toBeDisabled();
  await expect(quick('edit.redo')).toBeEnabled();
});

test('Help finds commands, lists the shortcuts and shows the lessons', async ({ page }) => {
  await open(page);
  await tab(page, 'help').click();
  const group = page.locator('[data-group="help"]');
  await group.locator('[data-command="help.training"]').click();
  const pane = page.getByTestId('training-pane');
  await expect(pane.locator('[data-training-command]')).toHaveCount(4);
  await pane.locator('[data-training-command="format.cells"]').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await group.locator('[data-command="options.shortcuts"]').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await group.locator('[data-command="help.search"]').click();
  await expect(page.getByTestId('command-search-input')).toBeVisible();
});
