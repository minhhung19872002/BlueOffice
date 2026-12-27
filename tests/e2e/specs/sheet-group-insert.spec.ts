import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Sheets selected together, equations and screen pictures over the cells, the tab's menu. */

const macros = join(dirname(fileURLToPath(import.meta.url)), '../../corpus/macro/macro-vba.xlsm');
const nameBox = (page: Page) => page.getByLabel('Name box');
const tab = (page: Page, name: string) => page.getByRole('tab', { name, exact: true });
const entry = (page: Page, name: string) => page.getByRole('menuitem', { name, exact: true });
const ribbonTab = (page: Page, name: string) =>
  page.getByRole('tab', { name, exact: true }).first().click();

async function open(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

async function go(page: Page, text: string) {
  await nameBox(page).click();
  await nameBox(page).fill(text);
  await nameBox(page).press('Enter');
  await expect(nameBox(page)).toHaveValue(text);
}

async function addSheet(page: Page, name: string) {
  await page.getByLabel('Add sheet').click();
  await expect(tab(page, name)).toHaveAttribute('aria-selected', 'true');
}

test('what is typed and formatted goes to every selected sheet, as one step', async ({ page }) => {
  const errors = await open(page);
  await addSheet(page, 'Sheet2');
  await addSheet(page, 'Sheet3');
  await tab(page, 'Sheet1').click();
  await tab(page, 'Sheet3').click({ modifiers: ['Control'] });
  await tab(page, 'Sheet1').click();
  await expect(tab(page, 'Sheet3')).toHaveAttribute('aria-selected', 'true');
  await expect(tab(page, 'Sheet2')).toHaveAttribute('aria-selected', 'false');

  await go(page, 'B2');
  await page.keyboard.type('both');
  await page.keyboard.press('Enter');
  await go(page, 'B2');
  await page.keyboard.press('Control+b');

  // A sheet outside the group ends it.
  await tab(page, 'Sheet2').click();
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'false');
  await go(page, 'B2');
  await expect(page.getByLabel('Formula bar')).toHaveValue('');
  await tab(page, 'Sheet3').click();
  await go(page, 'B2');
  await expect(page.getByLabel('Formula bar')).toHaveValue('both');
  const bold = page.locator('[data-command="format.bold"]').first();
  await expect(bold).toHaveAttribute('aria-pressed', 'true');

  // One step each.
  await page.keyboard.press('Control+z');
  await expect(bold).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('Control+z');
  await tab(page, 'Sheet1').click();
  await go(page, 'B2');
  await expect(page.getByLabel('Formula bar')).toHaveValue('');
  expect(errors).toEqual([]);
});

test('Select All Sheets and Ungroup Sheets of the tab menu', async ({ page }) => {
  await open(page);
  await addSheet(page, 'Sheet2');
  await tab(page, 'Sheet2').click({ button: 'right' });
  await expect(entry(page, 'View Code')).toHaveCount(0);
  await expect(entry(page, 'Ungroup Sheets')).toHaveCount(0);
  await entry(page, 'Select All Sheets').click();
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'true');
  await tab(page, 'Sheet2').click({ button: 'right' });
  await entry(page, 'Ungroup Sheets').click();
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'false');
});

test('View Code of the tab menu shows the macros of the file', async ({ page }) => {
  await open(page);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(macros);
  await expect(page.getByText('macro-vba.xlsm').first()).toBeVisible();
  await page.locator('[data-testid^="sheet-tab-"]').first().click({ button: 'right' });
  await entry(page, 'View Code').click();
  await expect(page.getByText('Sub ', { exact: false }).first()).toBeVisible();
});

test('several tabs are moved and copied together', async ({ page }) => {
  const errors = await open(page);
  for (const n of ['Sheet2', 'Sheet3', 'Sheet4']) await addSheet(page, n);
  const names = () =>
    page.locator('[data-testid^="sheet-tab-"]').evaluateAll((l) => l.map((e) => e.textContent));
  await tab(page, 'Sheet1').click();
  await tab(page, 'Sheet3').click({ modifiers: ['Control'] });
  // Objects belong to one sheet.
  await ribbonTab(page, 'Insert');
  await expect(page.locator('[data-command="insert.table"]').first()).toBeDisabled();

  await tab(page, 'Sheet3').click({ button: 'right' });
  await entry(page, 'Move or Copy…').click();
  await page.getByTestId('sheet-move-before').selectOption('4');
  await page.getByTestId('sheet-move-ok').click();
  await expect.poll(names).toEqual(['Sheet2', 'Sheet4', 'Sheet1', 'Sheet3']);
  await expect(tab(page, 'Sheet3')).toHaveAttribute('aria-selected', 'true');
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'false');
  await expect(page.locator('[data-command="insert.table"]').first()).toBeEnabled();

  await tab(page, 'Sheet1').click({ modifiers: ['Control'] });
  await tab(page, 'Sheet1').click({ button: 'right' });
  await entry(page, 'Move or Copy…').click();
  await page.getByTestId('sheet-move-before').selectOption('0');
  await page.getByTestId('sheet-move-copy').check();
  await page.getByTestId('sheet-move-ok').click();
  await expect
    .poll(names)
    .toEqual(['Sheet1 (2)', 'Sheet3 (2)', 'Sheet2', 'Sheet4', 'Sheet1', 'Sheet3']);
  await page.keyboard.press('Control+z');
  await expect.poll(names).toEqual(['Sheet2', 'Sheet4', 'Sheet1', 'Sheet3']);
  expect(errors).toEqual([]);
});

test('an equation over the cells is typed in place', async ({ page }) => {
  const errors = await open(page);
  await go(page, 'C3');
  await ribbonTab(page, 'Insert');
  await page.locator('[data-command="insert.equation"]').first().click();
  const math = page.getByTestId('sheet-math');
  await expect(math).toBeVisible();
  // Each space builds up what was typed before it.
  await page.keyboard.type('a/b =c^2 ', { delay: 30 });
  const frame = page.getByTestId('shape-selection');
  await expect(frame).toHaveCount(1);
  await expect.poll(async () => (await frame.boundingBox())!.height).toBeGreaterThan(36);
  await page.keyboard.press('Escape');
  await expect(math).toHaveCount(0);

  // A double click puts the caret back; the box has what was typed.
  const at = (await frame.boundingBox())!;
  await page.mouse.dblclick(at.x + at.width / 2, at.y + at.height / 2);
  // An upright line has no width: Playwright calls it hidden.
  await expect(page.getByTestId('sheet-math-caret')).toHaveCount(1);
  await page.keyboard.press('End');
  await page.keyboard.type('+d', { delay: 30 });
  await expect.poll(async () => (await frame.boundingBox())!.width).toBeGreaterThan(at.width);
  await page.keyboard.press('Control+z');
  await expect(page.getByTestId('sheet-math-caret')).toHaveCount(1);

  // Left empty, the box goes.
  await page.keyboard.press('Escape');
  await go(page, 'C12');
  await page.locator('[data-command="insert.equation"]').first().click();
  await expect(math).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(math).toHaveCount(0);
  await expect(page.getByTestId('shape-selection')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a picture of the screen goes over the cells', async ({ page }) => {
  await page.addInitScript(() => {
    navigator.mediaDevices.getDisplayMedia = async () => {
      const c = document.createElement('canvas');
      [c.width, c.height] = [200, 100];
      const g = c.getContext('2d')!;
      const draw = () => {
        g.fillStyle = '#2060c0';
        g.fillRect(0, 0, 200, 100);
        requestAnimationFrame(draw);
      };
      draw();
      return c.captureStream(30);
    };
  });
  await open(page);
  await ribbonTab(page, 'Insert');
  await page.locator('[data-command="insert.screenshot"]').first().click();
  const whole = entry(page, 'Window or screen…');
  if (await whole.isVisible().catch(() => false)) await whole.click();
  const frame = page.getByTestId('shape-selection');
  await expect(frame).toHaveCount(1);
  await expect(frame).toHaveAccessibleName(/^Picture/);
});

test('Recommended Charts stays beside the chart buttons', async ({ page }) => {
  await page.setViewportSize({ width: 1493, height: 800 });
  await open(page);
  await ribbonTab(page, 'Insert');
  const big = page.locator('[data-command="insert.chartRecommended"]').first();
  const reach = await big.evaluate((e) => {
    const name = document.createRange();
    name.selectNodeContents(e);
    return name.getBoundingClientRect().right - e.getBoundingClientRect().right;
  });
  expect(reach).toBeLessThanOrEqual(0.5);
});
