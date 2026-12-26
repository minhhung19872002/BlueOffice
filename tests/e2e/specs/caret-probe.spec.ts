import { expect, test } from '../test';
test('probe', async ({ page }) => {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Ta có ');
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.locator('[data-command="insert.equation"]').click();
  const dialog = page.getByTestId('equation-dialog');
  await dialog.getByTestId('equation-input').fill('a/b');
  await dialog.getByTestId('equation-ok').click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole('tab', { name: 'Phương trình', exact: true }).click();
  await page.locator('[data-command="equation.editInPlace"]').click();
  await expect(page.getByTestId('bo-math-zone')).toBeVisible();
  await page.keyboard.press('End');
  await page.waitForTimeout(500);
  const watch = async (name: string, act: () => Promise<void>) => {
    await page.evaluate(() => {
      const w = window as unknown as { log: string[]; t0: number; stop: boolean };
      w.log = []; w.t0 = performance.now(); w.stop = false;
      let last = '';
      const f = () => {
        const c = document.querySelector<HTMLElement>('[data-testid="caret"]');
        const s = c ? `${c.style.left} ${c.style.top} ${c.style.height}` : 'none';
        if (s !== last) { last = s; w.log.push(`${Math.round(performance.now() - w.t0)}ms ${s}`); }
        if (!w.stop) requestAnimationFrame(f);
      };
      f();
    });
    const t = Date.now();
    await act();
    const took = Date.now() - t;
    await page.waitForTimeout(2000);
    const log = await page.evaluate(() => { const w = window as unknown as { log: string[]; stop: boolean }; w.stop = true; return w.log; });
    console.log(`PROBE ${name} acts ${took}ms | ${log.join(' | ')}`);
  };
  await watch('type', () => page.keyboard.type('+x^2 '));
  await watch('left', () => page.keyboard.press('ArrowLeft'));
  await watch('right', () => page.keyboard.press('ArrowRight'));
  await watch('both', async () => { await page.keyboard.type('+x^2 '); await page.keyboard.press('ArrowLeft'); });
});
