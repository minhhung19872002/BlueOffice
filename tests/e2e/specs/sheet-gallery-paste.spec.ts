import { expect, test, type Page } from '@playwright/test';

// Live preview of the galleries, copied cells pasted as a (linked) picture, and conditional
// formats that go with copied cells: seen on the pixels of the grid.

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
const editor = (page: Page) => page.getByLabel('Ô đang nhập');

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Hộp tên');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
  await expect(editor(page)).toBeFocused();
}

async function open(page: Page) {
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
}

/** Share of pure red in the grid's picture between the columns at `from` and `to` (0–1), in ‰. */
const red = (page: Page, from = 0, to = 1) =>
  page.evaluate(
    ([a, b]) => {
      const c = document.querySelector<HTMLCanvasElement>('[data-testid="sheet-canvas"]')!;
      const x = Math.floor(c.width * a!);
      const w = Math.max(1, Math.floor(c.width * b!) - x);
      const { data } = c.getContext('2d')!.getImageData(x, 0, w, c.height);
      let n = 0;
      for (let i = 0; i < data.length; i += 4)
        if (data[i]! > 240 && data[i + 1]! < 20 && data[i + 2]! < 20) n += 1;
      return Math.round((n * 1e6) / (w * c.height));
    },
    [from, to],
  );

async function fillRed(page: Page) {
  await cmd(page, 'format.fillColor').click();
  await page.getByTestId('color-palette').locator('[data-color="FF0000"]').click();
  await expect(editor(page)).toBeFocused();
}

async function fromMenu(page: Page, menu: string, id: string) {
  await page.getByTestId(`${menu}-menu`).click();
  await page.getByTestId(`${menu}-menu-panel`).locator(`[data-command="${id}"]`).click();
}

test('a colour is shown in the cells while the pointer is on it', async ({ page }) => {
  await open(page);
  await goTo(page, 'A1:B3');
  expect(await red(page)).toBe(0);
  await cmd(page, 'format.fillColor').click();
  await page.getByTestId('color-palette').locator('[data-color="FF0000"]').hover();
  await expect.poll(() => red(page)).toBeGreaterThan(500);
  // Escape: the cells as they were, and nothing to undo.
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('color-palette')).toBeHidden();
  await expect.poll(() => red(page)).toBe(0);
  await fillRed(page);
  await expect.poll(() => red(page)).toBeGreaterThan(500);
  await page.keyboard.press('Control+z');
  await expect.poll(() => red(page)).toBe(0);
});

test('a linked picture shows its cells as they are now', async ({ page }) => {
  await open(page);
  await goTo(page, 'A1:A2');
  await page.keyboard.press('Control+c');
  await goTo(page, 'H3');
  await fromMenu(page, 'edit.paste', 'edit.pasteLinkedPicture');
  // The right half of the grid has no cell with a colour, only the picture.
  await goTo(page, 'A1:A2');
  await fillRed(page);
  await expect.poll(() => red(page, 0.25, 1)).toBeGreaterThan(300);
  await page.keyboard.press('Control+z');
  await expect.poll(() => red(page, 0.25, 1)).toBe(0);
});

test('a picture of cells stays as they were', async ({ page }) => {
  await open(page);
  await goTo(page, 'A1:A2');
  await fillRed(page);
  await page.keyboard.press('Control+c');
  await goTo(page, 'H3');
  await fromMenu(page, 'edit.paste', 'edit.pastePicture');
  await expect.poll(() => red(page, 0.25, 1)).toBeGreaterThan(300);
  await goTo(page, 'A1:A2');
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  // Both steps back: no picture, no colour.
  await expect.poll(() => red(page)).toBe(0);
});

test('Insert Function opens with the functions used last', async ({ page }) => {
  await open(page);
  await page.keyboard.press('Shift+F3');
  const list = page.getByTestId('insert-function-list');
  await expect(page.getByTestId('insert-function-category')).toHaveValue('recent');
  await expect(list.locator('option').first()).toHaveText('SUM');
  await list.selectOption('MAX');
  await expect(page.getByTestId('insert-function-about')).toContainText('MAX(');
  await page.getByTestId('insert-function-ok').click();
  await expect(page.getByTestId('function-arguments')).toBeVisible();
});
