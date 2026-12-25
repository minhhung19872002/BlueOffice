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

test('the wheel, the scroll bar and its buttons go through the slides', async ({ page }) => {
  await newDeck(page);
  const status = page.getByTestId('slide-status');
  await page.keyboard.press('Control+m');
  await expect(status).toHaveText('Slide 2 / 2');
  await page.keyboard.press('Control+m');
  await expect(status).toHaveText('Slide 3 / 3');
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.move(o.x + o.width / 2, o.y + o.height / 2);
  await page.mouse.wheel(0, -100);
  await expect(status).toHaveText('Slide 2 / 3');
  // Half a notch of a touch pad does not turn, two of them do.
  await page.mouse.wheel(0, 50);
  await page.mouse.wheel(0, 50);
  await expect(status).toHaveText('Slide 3 / 3');
  await expect(page.getByTestId('slide-next')).toBeDisabled();
  await page.getByTestId('slide-previous').click();
  await expect(status).toHaveText('Slide 2 / 3');
  // The bar stands at the slide shown, and moving it opens another one.
  const bar = page.getByTestId('slide-scrollbar');
  const at = () => bar.evaluate((el) => Math.round(el.scrollTop / el.clientHeight));
  await expect.poll(at).toBe(1);
  await bar.evaluate((el) => {
    el.scrollTop = 0;
  });
  await expect(status).toHaveText('Slide 1 / 3');
  // Ctrl + wheel: the zoom, on the same slide.
  await page.mouse.move(o.x + o.width / 2, o.y + o.height / 2);
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -100);
  await page.keyboard.up('Control');
  await expect(page.getByTestId('slide-stage')).toHaveAttribute('data-zoomed', 'true');
  await expect(status).toHaveText('Slide 1 / 3');
});

test('keys right after two fast clicks on a text go into that text', async ({ page }) => {
  await newDeck(page);
  await clickAt(page, 0.5, 0.42);
  await page.keyboard.type('Quarterly');
  await page.keyboard.press('Control+m');
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 2 / 2');
  await page.getByTestId('thumb-1').click();
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 1 / 2');
  await expect(editor(page)).toHaveCount(0);
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  // No time between the presses, and the keys at once.
  await page.mouse.dblclick(o.x + o.width * 0.5, o.y + o.height * 0.42);
  await page.keyboard.press('End');
  await page.keyboard.type('Yearly');
  await expect(editor(page)).toBeFocused();
  // On the slide clicked: neither End nor the letters reach the slide panel.
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 1 / 2');
  await expect(page.getByTestId('thumb-1')).toHaveAttribute('aria-label', /Yearly/);
});

test('a double-click at any speed selects the word', async ({ page }) => {
  await newDeck(page);
  await clickAt(page, 0.5, 0.42);
  await page.keyboard.type('word0');
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  // The second press lands before, while and after the first one opens the text.
  const holds = [0, 10, 25, 40, 60, 90, 140];
  for (const [i, delay] of holds.entries()) {
    await page.keyboard.press('Escape');
    await page.mouse.click(o.x + 6, o.y + 6);
    await expect(editor(page)).toHaveCount(0);
    await page.mouse.dblclick(o.x + o.width * 0.5, o.y + o.height * 0.42, { delay });
    // As soon as hands can type after it.
    await page.waitForTimeout(150);
    await page.keyboard.type(`word${i + 1}`);
    await expect(editor(page)).toHaveValue(`word${i + 1}`);
  }
});

test('two fast clicks on the edge of a text box open its text', async ({ page }) => {
  await newDeck(page);
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  // The title of the title slide: 120,88.4 720x188 of 960x540.
  await page.mouse.dblclick(o.x + (o.width * 300) / 960, o.y + (o.height * 88.6) / 540);
  await page.keyboard.type('Edge');
  await expect(editor(page)).toBeFocused();
  await expect(page.getByTestId('placeholder-prompt')).toHaveCount(1);
});
