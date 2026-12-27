import { expect, test, type Page } from '../test';

/** The font boxes show a choice on the cells before it is made; functions of the workbook. */

async function open(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

/** The cells as drawn. */
const drawn = (page: Page) =>
  page.getByTestId('sheet-canvas').evaluate((c) => (c as HTMLCanvasElement).toDataURL());

test('font name and size are shown on the cells while the list is open', async ({ page }) => {
  const errors = await open(page);
  await page.keyboard.type('Preview');
  await page.keyboard.press('Control+Enter');
  await expect(page.getByLabel('Formula bar')).toHaveValue('Preview');
  const size = page.getByTestId('sheet-font-size');
  await expect(size).toHaveValue('11');
  await page.waitForTimeout(300);
  const before = await drawn(page);
  const undo = page.locator('[data-command="qat:edit.undo"]');
  const steps = await undo.isEnabled();

  await page.getByTestId('sheet-font-size-open').click();
  const list = page.getByTestId('sheet-font-size-list');
  await list.getByRole('option', { name: '24', exact: true }).hover();
  await expect.poll(async () => (await drawn(page)) === before).toBe(false);
  await page.keyboard.press('Escape');
  await expect(list).toHaveCount(0);
  await expect.poll(async () => (await drawn(page)) === before).toBe(true);
  await expect(size).toHaveValue('11');
  expect(await undo.isEnabled()).toBe(steps);

  // The arrow keys show the next name; Enter applies it and goes back to the cells.
  const name = page.getByTestId('sheet-font-name');
  await name.click();
  await page.keyboard.press('Alt+ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect.poll(async () => (await drawn(page)) === before).toBe(false);
  const chosen = await name.inputValue();
  await page.keyboard.press('Enter');
  await expect(page.getByLabel('Cell editor')).toBeFocused();
  await expect(name).toHaveValue(chosen);
  await page.keyboard.press('Control+z');
  await expect(name).toHaveValue('Calibri');
  expect(errors).toEqual([]);
});

test('a named LAMBDA is a function of the workbook', async ({ page }) => {
  const errors = await open(page);
  await page.keyboard.press('Control+F3');
  await page.getByTestId('name-manager-new').click();
  await page.getByTestId('name-edit-name').fill('Area');
  await page.getByTestId('name-edit-ref').fill('=LAMBDA(width,height,width*height)');
  await page.getByTestId('name-edit-ok').click();
  await expect(page.getByTestId('name-edit-name')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.keyboard.press('Shift+F3');
  await page.getByTestId('insert-function-category').selectOption('user');
  await expect(page.getByTestId('insert-function-about')).toContainText('Area(width, height)');
  await page.getByTestId('insert-function-ok').click();
  await page.getByTestId('function-arg-0').fill('3');
  await page.getByTestId('function-arg-1').fill('4');
  await expect(page.getByTestId('function-result')).toContainText('12');
  await page.getByTestId('function-arguments-ok').click();
  await expect(page.getByLabel('Formula bar')).toHaveValue(/=AREA\(3,4\)/i);
  expect(errors).toEqual([]);
});
