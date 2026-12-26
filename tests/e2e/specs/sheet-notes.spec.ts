// Notes of cells: the red corner, the box under the pointer or always, writing in place, moving,
// deleting, undo, the menus and the file, as in the desktop spreadsheet.
import { expect, test, type Page } from '@playwright/test';

test.use({ viewport: { width: 1600, height: 900 } });

const nameBox = (page: Page) => page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/);
const mark = (page: Page, cell: string) =>
  page.locator(`[data-testid="note-mark"][data-cell="${cell}"]`);
const box = (page: Page, cell: string) =>
  page.locator(`[data-testid="note-box"][data-cell="${cell}"]`);

async function goTo(page: Page, ref: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
}

test('a note is written, shown, moved, undone, deleted and saved', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  // The browser hands its file dialogs to the test only while somebody listens, and is told so
  // without waiting: a key right after the first listener can open a dialog nobody hears of.
  page.on('filechooser', () => undefined);
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  const canvas = page.getByTestId('sheet-canvas');
  await expect(canvas).toHaveAttribute('data-rendered', /\d+/);

  // Shift+F2 opens the box beside the cell; Esc ends.
  await goTo(page, 'B5');
  await page.keyboard.press('Shift+F2');
  const text = page.getByTestId('note-editor').locator('textarea');
  await expect(text).toBeFocused();
  await page.keyboard.type('Check this number');
  await page.keyboard.press('Escape');
  await expect(mark(page, 'B5')).toBeVisible();
  await expect(page.getByTestId('note-editor')).toHaveCount(0);
  await expect(box(page, 'B5')).toHaveCount(0);

  // Under the pointer, and gone after it.
  const m = (await mark(page, 'B5').boundingBox())!;
  await page.mouse.move(m.x - 20, m.y + 8);
  await expect(box(page, 'B5')).toContainText('Check this number');
  await page.mouse.move(m.x + 500, m.y + 300);
  await expect(box(page, 'B5')).toHaveCount(0);

  // The menu of the cell: always shown.
  await page.mouse.click(m.x - 20, m.y + 8, { button: 'right' });
  await page.getByRole('menuitemcheckbox', { name: /Show\/Hide Note/ }).click();
  await expect(box(page, 'B5')).toBeVisible();
  // Really on the screen: nothing lies over the box, nothing cuts it off.
  await expect
    .poll(() =>
      box(page, 'B5').evaluate((e) => {
        const r = e.getBoundingClientRect();
        return e.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
      }),
    )
    .toBe(true);

  // Moved by dragging its edge, sized by a handle, both undone.
  const was = (await box(page, 'B5').boundingBox())!;
  await box(page, 'B5').click();
  await expect(text).toBeFocused();
  const edge = page.getByTestId('note-edge');
  await expect(edge).toBeVisible();
  await page.mouse.move(was.x + 20, was.y - 3);
  await page.mouse.down();
  await page.mouse.move(was.x + 80, was.y + 57, { steps: 4 });
  await page.mouse.up();
  await expect
    .poll(async () => Math.round((await page.getByTestId('note-editor').boundingBox())!.x - was.x))
    .toBe(60);
  const at = (await page.locator('[data-handle="1:1"]').boundingBox())!;
  await page.mouse.move(at.x + 4, at.y + 4);
  await page.mouse.down();
  await page.mouse.move(at.x + 44, at.y + 24, { steps: 4 });
  await page.mouse.up();
  await expect
    .poll(async () =>
      Math.round((await page.getByTestId('note-editor').boundingBox())!.width - was.width),
    )
    .toBe(40);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await expect
    .poll(async () => Math.round((await box(page, 'B5').boundingBox())!.x - was.x))
    .toBe(0);

  // Next Note goes over the sheet and round again.
  await goTo(page, 'D2');
  await page.keyboard.press('Shift+F2');
  await page.keyboard.type('Second');
  await page.keyboard.press('Escape');
  await page.locator('[role="tab"][data-tab="review"]').click();
  for (const cell of ['B5', 'D2']) {
    await page.locator('[data-testid="review.newNote-menu"]').click();
    await page.getByRole('button', { name: /^Next Note/ }).click();
    await expect(nameBox(page)).toHaveValue(cell);
  }

  // The file keeps them.
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = test.info().outputPath('notes.xlsx');
  await (await download).saveAs(saved);
  await page.reload();
  await expect(canvas).toHaveAttribute('data-rendered', /\d+/);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(saved);
  await expect(box(page, 'B5')).toContainText('Check this number');
  await expect(mark(page, 'D2')).toBeVisible();

  // Deleted with the menu of the cell.
  const d = (await mark(page, 'D2').boundingBox())!;
  await page.mouse.click(d.x - 20, d.y + 8, { button: 'right' });
  await page.getByRole('menuitem', { name: /^Delete Note/ }).click();
  await expect(mark(page, 'D2')).toHaveCount(0);
  await expect(mark(page, 'B5')).toBeVisible();
  expect(errors).toEqual([]);
});
