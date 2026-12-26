import { expect, test } from '@playwright/test';
// TEMPORARY (never committed): the tables of the same document as Word shows them.
const width = 1164, dpr = 1600 / width, out = 'D:/tmp/bo-tests/doc/cmp/n-';
test.use({ deviceScaleFactor: dpr });
test('table shots', async ({ page }) => {
  test.setTimeout(120_000);
  await page.addInitScript(() => {
    localStorage.setItem('blueoffice.language', 'en-US');
    localStorage.setItem('blueoffice.webLayout', 'classic');
    const tag = () => { if (document.documentElement) { document.documentElement.dataset.os = 'windows'; return true; } return false; };
    if (!tag()) { const o = new MutationObserver(() => { if (tag()) o.disconnect(); }); o.observe(document, { childList: true }); }
  });
  await page.setViewportSize({ width, height: Math.round(900 / dpr) });
  await page.goto('/doc');
  await page.addStyleTag({ content: '[data-group="history"]{display:none!important}' });
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open a file' }).first().click();
  await (await chooser).setFiles('D:/tmp/bo-tests/doc/cmp/Report.docx');
  await expect(page.getByTestId('caret')).toBeVisible({ timeout: 30_000 });
  await page.waitForTimeout(1500);
  const tab = (id: string) => page.locator(`[data-testid="ribbon"] [role="tab"][data-tab="${id}"]`).click();
  for (const id of ['home', 'insert', 'layout', 'references', 'review']) {
    await tab(id); await page.mouse.move(700, 600); await page.waitForTimeout(700);
    await page.screenshot({ path: `D:/tmp/bo-tests/doc/cmp/1164/b-${id}.png` });
  }
  await tab('layout');
  await page.locator('[data-testid*="lign"][data-testid$="-menu"], [data-testid$="arrange.align-menu"]').first().click();
  await page.waitForTimeout(500);
  await page.screenshot({ path: out + 'align.png' });
  await page.keyboard.press('Escape');
  await page.mouse.move(700, 500); await page.mouse.wheel(0, 160); await page.waitForTimeout(800);
  await page.mouse.click(400, 590); await page.waitForTimeout(1200);
  await page.keyboard.press('End');
  for (const name of ['Home', 'Table Design', 'Table Layout']) {
    await page.getByRole('tab', { name, exact: true }).click(); await page.waitForTimeout(900);
    await page.screenshot({ path: `${out}${name.replace(' ', '')}.png` });
  }
  await page.mouse.wheel(0, 160); await page.waitForTimeout(800);
  await page.mouse.move(500, 480); await page.waitForTimeout(600);
  await page.screenshot({ path: out + 'handles.png' });
});
