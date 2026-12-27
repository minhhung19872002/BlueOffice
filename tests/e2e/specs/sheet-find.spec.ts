import { expect, test, type Page } from '@playwright/test';

// Find and Replace beside the sheet: the sheet goes on working while the dialog is open, the
// search goes on from the active cell, and it can be repeated without the dialog.

const nameBox = (page: Page) => page.getByLabel('Hộp tên');
const editor = (page: Page) => page.getByLabel('Ô đang nhập');

async function goTo(page: Page, ref: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
  await expect(editor(page)).toBeFocused();
}

async function open(page: Page) {
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  for (const [ref, text] of [
    ['B2', 'pear'],
    ['C4', 'pear tree'],
    ['B6', 'peach'],
    ['A8', 'pear'],
  ] as const) {
    await goTo(page, ref);
    await page.keyboard.type(text);
    await page.keyboard.press('Enter');
  }
  await goTo(page, 'A1');
}

test('the sheet goes on working while Find is open', async ({ page }) => {
  await open(page);
  await page.keyboard.press('Control+f');
  const query = page.getByTestId('find-query');
  await expect(query).toBeFocused();
  await query.fill('pear');
  await query.press('Enter');
  await expect(nameBox(page)).toHaveValue('B2');
  await expect(query).toBeFocused();
  // Type in a cell with the dialog open; the search enters it and goes on from there.
  await goTo(page, 'B5');
  await page.keyboard.type('new pear');
  await page.getByTestId('find-next').click();
  await expect(nameBox(page)).toHaveValue('A8');
  await page.getByTestId('find-previous').click();
  await expect(nameBox(page)).toHaveValue('B5');
  await expect(page.getByLabel('Thanh công thức')).toHaveValue('new pear');
  // Ctrl+H from the sheet shows the other page of the same dialog.
  await goTo(page, 'A1');
  await page.keyboard.press('Control+h');
  await expect(query).toBeFocused();
  await expect(query).toHaveValue('pear');
  await page.getByTestId('find-replacement').fill('plum');
  await page.getByTestId('replace-one').click();
  await expect(nameBox(page)).toHaveValue('B2');
  await page.getByTestId('replace-one').click();
  await expect(nameBox(page)).toHaveValue('C4');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('find-dialog')).toBeHidden();
  await goTo(page, 'B2');
  await expect(page.getByLabel('Thanh công thức')).toHaveValue('plum');
});

test('Shift+F4 repeats the search without the dialog', async ({ page }) => {
  await open(page);
  // Nothing looked for yet: the dialog asks.
  await page.keyboard.press('Shift+F4');
  await page.getByTestId('find-query').fill('pear');
  await page.getByTestId('find-close').click();
  await expect(editor(page)).toBeFocused();
  for (const at of ['B2', 'C4', 'A8', 'B2']) {
    await page.keyboard.press('Shift+F4');
    await expect(nameBox(page)).toHaveValue(at);
  }
  await page.keyboard.press('Control+Shift+F4');
  await expect(nameBox(page)).toHaveValue('A8');
});

test('several selected cells are searched alone and stay selected', async ({ page }) => {
  await open(page);
  await goTo(page, 'A1:B6');
  await page.keyboard.press('Control+f');
  await page.getByTestId('find-query').fill('pea');
  for (const at of ['B2', 'B6', 'B2']) {
    await page.getByTestId('find-next').click();
    await expect(nameBox(page)).toHaveValue(at);
  }
  await page.getByTestId('find-close').click();
  // The selection is still there: Tab goes on inside it.
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(nameBox(page)).toHaveValue('A3');
});
