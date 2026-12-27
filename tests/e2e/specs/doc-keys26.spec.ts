import { expect, test, type Page } from '@playwright/test';

// Character formats, column break, a screen up / down and enclosed characters of BlueDoc, by
// their keys and menus on the running web app.

const mirror = (page: Page) => page.getByTestId('doc-a11y-mirror');

async function newDocument(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

const caretBox = async (page: Page) => (await page.getByTestId('caret').boundingBox())!;

test('Ctrl+Shift+A / K / D: all caps, small caps, double underline', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Letters');
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Control+Shift+K');
  await page.keyboard.press('Control+Shift+A');
  await page.keyboard.press('Control+Shift+D');
  // All caps takes the place of small caps, as in the Font dialog.
  await page.keyboard.press('Control+d');
  await expect(page.getByTestId('font-all-caps')).toBeChecked();
  await expect(page.getByTestId('font-small-caps')).not.toBeChecked();
  await expect(page.getByTestId('font-underline')).toHaveValue('double');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+Shift+D');
  await page.keyboard.press('Control+Shift+A');
  await page.keyboard.press('Control+d');
  await expect(page.getByTestId('font-all-caps')).not.toBeChecked();
  await expect(page.getByTestId('font-underline')).toHaveValue('');
});

test('Ctrl+Shift+Enter and Layout › Breaks › Column break the column', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('One');
  // One column: the break goes to the next page.
  await page.keyboard.press('Control+Shift+Enter');
  await expect(page.getByTestId('status-page')).toContainText('2');
  await page.keyboard.press('Control+z');
  await expect(page.getByTestId('status-page')).not.toContainText('2');
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.getByTestId('layout.breaks-menu').click();
  await page.locator('[data-break="column"]').click();
  await expect(page.getByTestId('status-page')).toContainText('2');
});

test('PageDown and PageUp move by one screen, not by a printed page', async ({ page }) => {
  await newDocument(page);
  for (let i = 0; i < 120; i++) {
    if (i) await page.keyboard.press('Enter');
    await page.keyboard.insertText(`Line ${i + 1}`);
  }
  // All of it is there (the window followed the typing down) before the caret goes back up.
  await expect(mirror(page)).toContainText('Line 120');
  await page.keyboard.press('Control+Home');
  const scroller = page.locator('.bo-doc-scroller');
  const top = () => scroller.evaluate((e) => e.scrollTop);
  await expect.poll(top).toBe(0);
  const height = await scroller.evaluate((e) => e.clientHeight);
  await expect.poll(async () => (await caretBox(page)).y).toBeLessThan(400);
  const start = await caretBox(page);
  for (const n of [1, 2, 3]) {
    await page.keyboard.press('PageDown');
    // A screen less the caret's line each time, the caret at about the same height on it.
    await expect.poll(top).toBeGreaterThan(n * (height - 40));
    expect(await top()).toBeLessThan(n * height);
    const c = await caretBox(page);
    expect(Math.abs(c.y - start.y)).toBeLessThan(110);
    expect(c.x).toBeCloseTo(start.x, 0);
  }
  await page.keyboard.press('PageUp');
  await page.keyboard.press('PageUp');
  await page.keyboard.press('PageUp');
  await page.keyboard.press('PageUp');
  await expect.poll(top).toBe(0);
  // At the ends: the start of the text, and its end.
  await page.keyboard.insertText('|');
  await expect(mirror(page).locator('[data-p]').first()).toHaveText('|Line 1');
  await page.keyboard.press('Shift+PageDown');
  await expect(page.locator('.bo-sel').first()).toBeAttached();
});

test('Enclose characters: a ring around the selected number, changed and undone', async ({
  page,
}) => {
  await newDocument(page);
  await page.keyboard.insertText('10 items');
  const open = async () => {
    await page.keyboard.press('Control+Home');
    await page.keyboard.press('Shift+ArrowRight');
  };
  const search = async () => {
    await page.keyboard.press('Alt+q');
    await page.getByTestId('command-search-input').fill('Enclose characters');
    await expect(page.locator('[data-command-result="format.encloseChars"]')).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('enclose-dialog')).toBeVisible();
  };
  await open();
  await page.keyboard.press('Shift+ArrowRight');
  await search();
  await expect(page.getByTestId('enclose-text')).toHaveValue('10');
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/enclose-1.png` });
  await page.getByTestId('enclose-ok').click();
  await expect(mirror(page).locator('[data-p]').first()).not.toContainText('10 items');
  await open();
  await search();
  await expect(page.getByTestId('enclose-style')).toHaveValue('shrink');
  await page.getByTestId('enclose-style').selectOption('enlarge');
  await page.getByTestId('enclose-shape').selectOption('square');
  await page.getByTestId('enclose-ok').click();
  await expect(page.getByTestId('enclose-dialog')).toHaveCount(0);
  if (process.env.SHOTS) {
    await page.keyboard.press('End');
    await page.waitForTimeout(500);
    await page.screenshot({ path: `${process.env.SHOTS}/enclose-2.png` });
  }
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await expect(mirror(page).locator('[data-p]').first()).toHaveText('10 items');
});
