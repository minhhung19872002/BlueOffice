import { test, expect, type Page } from '@playwright/test';

// Quick access icons on the accent title bar (desktop look): in the text colour of the bar,
// dimmed while the command is off — never the grey the button component gives a white surface.

test.use({ locale: 'en-US' });

/** WCAG 2.x contrast ratio of two `rgb(…)` colours. */
function contrast(a: string, b: string): number {
  const lum = (c: string) => {
    const [r, g, bl] = (c.match(/[\d.]+/g) ?? []).slice(0, 3).map((v) => {
      const s = Number(v) / 255;
      return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    }) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p) as [number, number];
  return (x + 0.05) / (y + 0.05);
}

const looks = (page: Page) =>
  page.getByTestId('qat').evaluate((qat) => {
    let bar: Element | null = qat;
    while (bar && getComputedStyle(bar).backgroundColor === 'rgba(0, 0, 0, 0)')
      bar = bar.parentElement;
    const { color, backgroundColor } = getComputedStyle(bar!);
    return {
      text: color,
      back: backgroundColor,
      icons: [...qat.querySelectorAll('button')].map((b) => ({
        id: b.dataset.command,
        off: b.disabled,
        width: b.getBoundingClientRect().width,
        opacity: getComputedStyle(b).opacity,
        color: getComputedStyle(b.querySelector('svg')!).color,
      })),
    };
  });

for (const app of ['doc', 'sheet', 'slide']) {
  test(`/${app}: Save, Undo and Redo are readable on the title bar`, async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('blueoffice.webLayout', 'classic'));
    await page.goto(`/${app}`);
    await expect(page.getByTestId('qat').locator('button').first()).toBeVisible();
    const r = await looks(page);
    expect(contrast(r.text, r.back)).toBeGreaterThanOrEqual(4.5);
    expect(r.icons.map((i) => i.id)).toEqual(
      expect.arrayContaining(['qat:file.save', 'qat:edit.undo', 'qat:edit.redo']),
    );
    for (const i of r.icons) {
      expect(i.color, i.id).toBe(r.text);
      expect(i.width, i.id).toBeLessThanOrEqual(32);
      expect(i.width, i.id).toBeGreaterThanOrEqual(24);
      expect(i.opacity, i.id).toBe(i.off ? '0.45' : '1');
    }
    // Under the pointer the icon stays in that colour and the bar shows through the button.
    const on = page.getByTestId('qat').locator('button:enabled').first();
    if (await on.count()) {
      await on.hover();
      await page.waitForTimeout(300);
      expect((await looks(page)).icons.every((i) => i.color === r.text)).toBe(true);
      expect(await on.evaluate((b) => getComputedStyle(b).backgroundColor)).toBe(
        'rgba(255, 255, 255, 0.16)',
      );
    }
    if (process.env.QAT_OUT)
      await page.screenshot({
        path: `${process.env.QAT_OUT}/titlebar-icons-${app}-after.png`,
        clip: { x: 0, y: 0, width: 640, height: 120 },
      });
  });
}
