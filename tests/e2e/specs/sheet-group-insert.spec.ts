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

test('an equation over the cells is inserted, drawn and changed', async ({ page }) => {
  const errors = await open(page);
  await go(page, 'C3');
  await ribbonTab(page, 'Insert');
  await page.locator('[data-command="insert.equation"]').first().click();
  const dialog = page.getByTestId('equation-dialog');
  await dialog.getByTestId('equation-input').fill('a/b=c^2');
  await dialog.getByTestId('equation-ok').click();
  const frame = page.getByTestId('shape-selection');
  await expect(frame).toHaveCount(1);
  const was = (await frame.boundingBox())!;

  await page.mouse.dblclick(was.x + was.width / 2, was.y + was.height / 2);
  await expect(dialog.getByTestId('equation-input')).toHaveValue('a/b=c^2');
  await dialog.getByTestId('equation-input').fill('x+y+z+w+u+v');
  await dialog.getByTestId('equation-ok').click();
  await expect
    .poll(async () => (await frame.boundingBox())?.height ?? 0)
    .toBeLessThan(was.height - 4);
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
