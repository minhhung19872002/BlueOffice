import { expect, test } from '../test';
import { fileURLToPath } from 'node:url';

test.setTimeout(180_000);
for (const name of ['w-fixed', 'w-auto']) {
  test(`cost ${name}`, async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
    await page.goto('/sheet');
    const canvas = page.getByTestId('sheet-canvas');
    await expect(canvas).toHaveAttribute('data-rendered', /\d+/);
    const next = () =>
      page.evaluate(() => {
        const w = window as unknown as { took: number | null };
        w.took = null;
        const c = document.querySelector('[data-testid=sheet-canvas]')!;
        const t = performance.now();
        const o = new MutationObserver(() => {
          o.disconnect();
          w.took = Math.round(performance.now() - t);
        });
        o.observe(c, { attributes: true, attributeFilter: ['data-rendered'] });
      });
    const took = async () =>
      (await page.waitForFunction(() => (window as unknown as { took: number | null }).took)).jsonValue();
    const chooser = page.waitForEvent('filechooser');
    await page.keyboard.press('Control+o');
    const file = await chooser;
    await next();
    await file.setFiles(fileURLToPath(new URL(`./zz-${name}.xlsx`, import.meta.url)));
    console.log(`PERF ${name} open and first drawing ${await took()} ms`);
    const heights: string[] = [];
    const t0 = Date.now();
    let last = 0;
    while (Date.now() - t0 < 8000) {
      const h = await page.evaluate(() =>
        Math.max(...[...document.querySelectorAll('div')].map((d) => d.scrollHeight)),
      );
      if (h !== last) heights.push(`${Date.now() - t0}:${h}`);
      last = h;
      await page.waitForTimeout(50);
    }
    console.log(`PERF ${name} scroll height ${heights.join(' ')}`);
    await page.keyboard.press('Control+Home');
    for (let i = 0; i < 5; i++) {
      await page.keyboard.type(`x${i}`);
      await page.waitForTimeout(400);
      await next();
      await page.keyboard.press('Enter');
      console.log(`PERF ${name} edit ${await took()} ms`);
      await page.waitForTimeout(400);
    }
    await page.keyboard.press('Control+Home');
    await page.keyboard.press('Control+Space');
    for (let i = 0; i < 5; i++) {
      await page.waitForTimeout(600);
      await next();
      await page.keyboard.press('Control+b');
      console.log(`PERF ${name} column bold ${await took()} ms`);
    }
  });
}
