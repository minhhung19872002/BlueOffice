// The menu of an object over the cells: its link, macro and the default look; the letters, the
// ways to paste and the search field of the menus of cells.
import { expect, test, type Page } from '../test';
import { fileURLToPath } from 'node:url';

const file = fileURLToPath(new URL('../../corpus/sheet/drawing-objects-1.xlsx', import.meta.url));
const frame = (page: Page) => page.getByTestId('shape-selection');
const menuItem = (page: Page, id: string) => page.locator(`[data-menu-command="${id}"]`);

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
});

test('an object gets a link and a macro; a click follows the link', async ({ page }) => {
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(file);
  const canvas = (await page.getByTestId('sheet-canvas').boundingBox())!;
  // The picture over B2:C6.
  const at = [canvas.x + (130 * 96) / 72, canvas.y + (60 * 96) / 72] as const;
  await expect
    .poll(async () => {
      await page.mouse.click(...at);
      return frame(page).count();
    })
    .toBe(1);
  await page.keyboard.press('Control+k');
  const dialog = page.getByTestId('sheet-link');
  await expect(dialog.getByTestId('sheet-link-text')).toHaveCount(0);
  await dialog.getByTestId('sheet-link-kind').selectOption('place');
  await dialog.getByTestId('sheet-link-cell').fill('F9');
  await dialog.getByTestId('sheet-link-ok').click();
  await expect(dialog).toHaveCount(0);

  await page.keyboard.press('Escape');
  await expect(frame(page)).toHaveCount(0);
  await page.mouse.click(...at);
  await expect(page.getByLabel('Name box')).toHaveValue('F9');
  await expect(frame(page)).toHaveCount(0);

  // The right button selects it.
  await page.mouse.click(...at, { button: 'right' });
  await expect(frame(page)).toHaveCount(1);
  await expect(menuItem(page, 'shape.openLink')).toBeVisible();
  await menuItem(page, 'shape.assignMacro').click();
  const macro = page.getByTestId('sheet-assign-macro');
  await macro.getByTestId('sheet-assign-macro-name').fill('Report');
  await macro.getByTestId('sheet-assign-macro-ok').click();
  await expect(macro).toHaveCount(0);
  await page.mouse.click(...at, { button: 'right' });
  await menuItem(page, 'shape.assignMacro').click();
  await expect(macro.getByTestId('sheet-assign-macro-name')).toHaveValue('Report');
  await page.keyboard.press('Escape');

  await page.mouse.click(...at, { button: 'right' });
  await menuItem(page, 'shape.removeLink').click();
  await page.keyboard.press('Escape');
  await expect(frame(page)).toHaveCount(0);
  await page.mouse.click(...at);
  await expect(frame(page)).toHaveCount(1);
});

test('the menu of cells: ways to paste, letters and search', async ({ page }) => {
  const canvas = (await page.getByTestId('sheet-canvas').boundingBox())!;
  const at = [canvas.x + 80, canvas.y + 60] as const;
  await page.mouse.click(...at);
  await page.keyboard.type('=1+2');
  await page.keyboard.press('Enter');
  await page.mouse.click(...at);
  await page.mouse.click(...at, { button: 'right' });
  await expect(menuItem(page, 'edit.paste')).toHaveCount(1);
  await expect(menuItem(page, 'edit.pasteValues')).toHaveCount(0);
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+c');
  await page.keyboard.press('ArrowRight');
  await page.mouse.click(canvas.x + 150, canvas.y + 60, { button: 'right' });
  await expect(menuItem(page, 'edit.pasteValues')).toBeVisible();
  await page.keyboard.press('v');
  await expect(page.getByTestId('context-menu-cell')).toHaveCount(0);
  await expect.poll(() => page.getByLabel('Formula bar').inputValue()).toBe('3');
});
