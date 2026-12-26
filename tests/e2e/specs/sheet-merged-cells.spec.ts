import { expect, test, type Page } from '@playwright/test';

// Merged cells and the active cell, by keyboard only once the cells are merged. A covered
// cell must never become the active one: what is typed there would be saved and seen
// nowhere. The cells the keys lead to were read off the reference spreadsheet.

const nameBox = (page: Page) => page.getByLabel('Hộp tên');
const bar = (page: Page) => page.getByLabel('Thanh công thức');
const editor = (page: Page) => page.getByLabel('Ô đang nhập');

async function goTo(page: Page, ref: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
  await expect(editor(page)).toBeFocused();
}

/** Presses the keys one by one; the Name Box must show the cell given for each. */
async function walk(page: Page, steps: [key: string, at: string][]) {
  for (const [key, at] of steps) {
    await page.keyboard.press(key);
    await expect(nameBox(page), key).toHaveValue(at);
  }
}

/** A17:C18 merged with a text in it. */
async function mergedSheet(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await goTo(page, 'A17');
  await page.keyboard.type('top');
  await page.keyboard.press('Enter');
  await goTo(page, 'A17:C18');
  await page.locator('[data-command="format.mergeCenter"]').first().click();
  await expect(page.locator('[data-command="format.mergeCenter"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  return errors;
}

test('keys land on a merged cell and leave it on the far side', async ({ page }) => {
  const errors = await mergedSheet(page);
  await goTo(page, 'B16');
  await walk(page, [
    ['ArrowDown', 'A17'],
    ['ArrowDown', 'B19'],
    ['ArrowUp', 'A17'],
    ['ArrowUp', 'B16'],
    ['Enter', 'A17'],
    ['Enter', 'B19'],
    ['Shift+Enter', 'A17'],
    ['Shift+Enter', 'B16'],
  ]);
  await goTo(page, 'E18');
  await walk(page, [
    ['Shift+Tab', 'D18'],
    ['Shift+Tab', 'A17'],
    ['ArrowRight', 'D18'],
    ['Home', 'A17'],
  ]);
  await goTo(page, 'A10');
  await walk(page, [['Control+ArrowDown', 'A17']]);
  await goTo(page, 'F18');
  await walk(page, [['Control+ArrowLeft', 'A17']]);
  // The Name Box, too.
  await goTo(page, 'C18');
  await expect(nameBox(page)).toHaveValue('A17');
  await expect(bar(page)).toHaveValue('top');
  // Placed there, not moved there: on from the top-left cell.
  await walk(page, [['ArrowDown', 'A19']]);
  expect(errors).toEqual([]);
});

test('typing on a merged cell reached from above replaces what it shows', async ({ page }) => {
  const errors = await mergedSheet(page);
  await goTo(page, 'B16');
  await page.keyboard.press('Enter');
  await expect(bar(page)).toHaveValue('top');
  await page.keyboard.type('TWICE');
  await page.keyboard.press('Enter');
  // On in the column the user came down.
  await expect(nameBox(page)).toHaveValue('B19');
  await page.keyboard.press('ArrowUp');
  await expect(nameBox(page)).toHaveValue('A17');
  await expect(bar(page)).toHaveValue('TWICE');
  // Nothing was left under it.
  await page.keyboard.press('Control+z');
  await expect(bar(page)).toHaveValue('top');
  await page.keyboard.press('Control+y');
  await expect(bar(page)).toHaveValue('TWICE');
  await page.locator('[data-command="format.mergeCenter"]').first().click();
  await goTo(page, 'B17');
  await expect(bar(page)).toHaveValue('');
  expect(errors).toEqual([]);
});

test('a selection takes merged cells in whole, Ctrl+Enter fills each once', async ({ page }) => {
  const errors = await mergedSheet(page);
  await goTo(page, 'B16');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'A16:C18');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'A16:C19');
  // Ctrl+Enter: every cell that shows gets the text, none that is covered.
  await page.keyboard.type('x');
  await page.keyboard.press('Control+Enter');
  await goTo(page, 'A17');
  await page.locator('[data-command="format.mergeCenter"]').first().click();
  for (const [ref, text] of [
    ['A17', 'x'],
    ['B17', ''],
    ['C18', ''],
    ['C19', 'x'],
  ] as const) {
    await goTo(page, ref);
    await expect(bar(page), ref).toHaveValue(text);
  }
  expect(errors).toEqual([]);
});
