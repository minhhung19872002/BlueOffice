import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** The Name Box and Go To take every way to name cells; links lead over sheets; objects by a box. */

const file = join(
  dirname(fileURLToPath(import.meta.url)),
  '../../corpus/sheet/drawing-objects-1.xlsx',
);

const nameBox = (page: Page) => page.getByLabel('Name box');
const canvas = (page: Page) => page.getByTestId('sheet-overlay');
const input = (page: Page) => page.getByLabel('Cell editor');
const tab = (page: Page, name: string) => page.getByRole('tab', { name, exact: true });

async function open(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

async function name(page: Page, text: string) {
  await nameBox(page).click();
  await nameBox(page).fill(text);
  await nameBox(page).press('Enter');
}

/** Types `text` into a cell. */
async function put(page: Page, cell: string, text: string) {
  await name(page, cell);
  await expect(nameBox(page)).toHaveValue(cell);
  await page.keyboard.type(text);
  await page.keyboard.press('Enter');
}

async function addSheet(page: Page) {
  await page.keyboard.press('Shift+F11');
  await expect(tab(page, 'Sheet2')).toHaveAttribute('aria-selected', 'true');
}

test('cells, columns, rows, several ranges, sheets and names', async ({ page }) => {
  const errors = await open(page);
  for (const [text, sel] of [
    ['C:D', 'C1:D1048576'],
    ['3:7', 'A3:XFD7'],
    ['A1,C1:D4', 'C1:D4'],
    ['XFD1048576', 'XFD1048576'],
    ['A5000', 'A5000'],
  ]) {
    await name(page, text!);
    await expect(canvas(page)).toHaveAttribute('data-sel', sel!);
  }
  // Letters typed at once go into the cell gone to, which is on the screen.
  await nameBox(page).fill('B6000');
  await nameBox(page).press('Enter');
  await page.keyboard.type('far');
  await page.keyboard.press('Enter');
  await name(page, 'B6000');
  await expect(page.getByLabel('Formula bar')).toHaveValue('far');

  // A new name stands for the selection, on every sheet.
  await name(page, 'B2:B4');
  await name(page, 'Sales');
  await expect(nameBox(page)).toHaveValue('Sales');
  await addSheet(page);
  await name(page, 'sales');
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'true');
  await expect(canvas(page)).toHaveAttribute('data-sel', 'B2:B4');
  await name(page, 'Sheet2!A:A');
  await expect(tab(page, 'Sheet2')).toHaveAttribute('aria-selected', 'true');
  await expect(canvas(page)).toHaveAttribute('data-sel', 'A1:A1048576');

  // What is no place says so and moves nothing.
  await name(page, 'two words');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(canvas(page)).toHaveAttribute('data-sel', 'A1:A1048576');
  expect(errors).toEqual([]);
});

test('Go To leads there and back', async ({ page }) => {
  const errors = await open(page);
  await addSheet(page);
  await name(page, 'C3');
  await expect(nameBox(page)).toHaveValue('C3');
  await page.keyboard.press('F5');
  await page.getByTestId('goto-ref').fill('nowhere at all');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('goto-error')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByTestId('goto-ref').fill('Sheet1!B2,D4');
  await page.keyboard.press('Enter');
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'true');
  await expect(canvas(page)).toHaveAttribute('data-sel', 'D4');
  await page.keyboard.press('F5');
  await expect(page.getByTestId('goto-ref')).toHaveValue(/Sheet2!\$C\$3/);
  await page.keyboard.press('Enter');
  await expect(tab(page, 'Sheet2')).toHaveAttribute('aria-selected', 'true');
  await expect(nameBox(page)).toHaveValue('C3');
  expect(errors).toEqual([]);
});

test('Ctrl+[ and Ctrl+] follow a formula over sheets', async ({ page }) => {
  const errors = await open(page);
  await addSheet(page);
  await put(page, 'B2', '=Sheet1!C5*2');
  await name(page, 'B2');
  await expect(page.getByLabel('Formula bar')).toHaveValue('=Sheet1!C5*2');
  await page.keyboard.press('Control+[');
  await expect(tab(page, 'Sheet1')).toHaveAttribute('aria-selected', 'true');
  await expect(nameBox(page)).toHaveValue('C5');
  await page.keyboard.press('Control+]');
  await expect(tab(page, 'Sheet2')).toHaveAttribute('aria-selected', 'true');
  await expect(nameBox(page)).toHaveValue('B2');
  // No cell reads B2.
  await page.keyboard.press('Control+]');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(input(page)).toBeFocused();
  expect(errors).toEqual([]);
});

test('Select Objects picks the objects inside a drawn box', async ({ page }) => {
  const errors = await open(page);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(file);
  await expect(nameBox(page)).toHaveValue('A1');
  const command = page.locator('[data-command="edit.selectObjects"]');
  const menu = page.locator('[data-command="edit.findMenu"]').first();
  await menu.click();
  await command.click();
  const frames = page.getByTestId('shape-selection');
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  await page.mouse.move(c.x + 60, c.y + 26);
  await page.mouse.down();
  await page.mouse.move(c.x + 200, c.y + 100);
  await expect(page.getByTestId('object-box')).toBeVisible();
  await page.mouse.move(c.x + c.width - 30, c.y + c.height - 30);
  await page.mouse.up();
  await expect(page.getByTestId('object-box')).toHaveCount(0);
  await expect.poll(() => frames.count()).toBeGreaterThan(2);
  // An empty box takes none; Escape gives the cells back.
  await page.mouse.click(c.x + c.width - 40, c.y + c.height - 40);
  await expect(frames).toHaveCount(0);
  await expect(canvas(page)).toHaveAttribute('data-sel', 'A1');
  await page.keyboard.press('Escape');
  await page.mouse.click(c.x + c.width - 40, c.y + c.height - 40);
  await expect(canvas(page)).not.toHaveAttribute('data-sel', 'A1');
  expect(errors).toEqual([]);
});
