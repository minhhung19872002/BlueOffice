import { expect, test, type Page } from '@playwright/test';

// A person making a deck: what a press of the mouse or a key does on the way, measured on the
// program the project owner compares with. The mouse and the keyboard only; what came out is read
// from the slide itself.

async function newDeck(page: Page) {
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 1 / 1');
  await expect(page.getByTestId('placeholder-prompt')).toHaveCount(2);
}

/** Clicks at a fraction of the slide. */
async function clickAt(page: Page, fx: number, fy: number) {
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.click(o.x + o.width * fx, o.y + o.height * fy);
}

const editor = (page: Page) => page.getByTestId('slide-text-editor');

test('one click puts the caret into a placeholder, the next into another one', async ({ page }) => {
  await newDeck(page);
  await clickAt(page, 0.5, 0.42);
  await expect(editor(page)).toBeVisible();
  await page.keyboard.type('Quarterly review');
  // The handles stay while the text is edited.
  await expect(page.getByTestId('handle-se')).toHaveCount(1);
  await clickAt(page, 0.5, 0.6);
  await page.keyboard.type('Sub line');
  // Each text went where it was typed: no prompt is left.
  await expect(page.getByTestId('placeholder-prompt')).toHaveCount(0);
  // Beside the text of an unfilled title nothing is hit.
  await clickAt(page, 0.02, 0.95);
  await expect(editor(page)).toHaveCount(0);
  await expect(page.getByTestId('selection-box')).toHaveCount(0);
});

test('typing with nothing selected goes into the first empty placeholder', async ({ page }) => {
  await newDeck(page);
  await clickAt(page, 0.02, 0.95);
  await page.keyboard.type('Quarterly review');
  await expect(editor(page)).toBeVisible();
  await expect(page.getByTestId('placeholder-prompt')).toHaveCount(1);
});

test('a new slide and the show start from inside a text', async ({ page }) => {
  await newDeck(page);
  await clickAt(page, 0.5, 0.42);
  await page.keyboard.type('One');
  await page.keyboard.press('Control+m');
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 2 / 2');
  await expect(editor(page)).toHaveCount(0);
  // The title of the new slide takes what is typed next.
  await page.keyboard.type('Two');
  await expect(editor(page)).toBeVisible();
  await page.keyboard.press('F5');
  await expect(editor(page)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('slide-status')).toBeVisible();
});

test('a new table has the caret in its first cell, Tab goes to the next', async ({ page }) => {
  await newDeck(page);
  await page.getByRole('tab', { name: 'Chèn', exact: true }).click();
  await page.locator('[data-command="insert.table"]').first().click();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(editor(page)).toBeVisible();
  await page.keyboard.type('Name');
  await page.keyboard.press('Tab');
  await page.keyboard.type('Value');
  await expect(editor(page)).toBeVisible();
  // Neither of them went into the title or the subtitle.
  await expect(page.getByTestId('placeholder-prompt')).toHaveCount(2);
});

test('the Transitions tab does not open a pane', async ({ page }) => {
  await newDeck(page);
  await page.getByRole('tab', { name: 'Chuyển trang', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Mờ dần', exact: true })).toBeVisible();
  await expect(page.getByTestId('anim-pane')).toHaveCount(0);
});
