import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// tests/corpus/sheet/drawing-objects-1.xlsx: a picture (kept in proportion), an unfilled
// rectangle, a free form, a line, a hidden shape and a group with a picture.
const file = join(
  dirname(fileURLToPath(import.meta.url)),
  '../../corpus/sheet/drawing-objects-1.xlsx',
);

async function openFile(page: Page, path: string) {
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(path);
}

const frame = (page: Page) => page.getByTestId('shape-selection');
const boxOf = async (page: Page) => (await frame(page).boundingBox())!;
/** Left side of the frame; `NaN` while a new object is not selected yet. */
const xOf = async (page: Page) => (await frame(page).boundingBox())?.x ?? NaN;

/** Screen point of a place on the grid given in points of the sheet (heads included). */
async function at(page: Page, x: number, y: number): Promise<[number, number]> {
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  return [c.x + (x * 96) / 72, c.y + (y * 96) / 72];
}

const near = (a: number, b: number) => expect(Math.abs(a - b)).toBeLessThan(1.6);

test('pictures and shapes of a file: select, move, size, order and delete', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await openFile(page, file);
  await expect(page.getByLabel('Name box')).toHaveValue('A1');
  // The picture is over B2:C6.
  const [px, py] = await at(page, 130, 60);
  await expect
    .poll(async () => {
      await page.mouse.click(px, py);
      return frame(page).count();
    })
    .toBe(1);
  await expect(frame(page)).toHaveAccessibleName('Logo & co');
  const was = await boxOf(page);

  // Dragged to the point, not to a cell.
  await page.mouse.move(px, py);
  await page.mouse.down();
  await page.mouse.move(px + 20, py + 5);
  await page.mouse.move(px + 37, py + 11);
  await page.mouse.up();
  await expect.poll(async () => Math.round((await xOf(page)) - was.x)).toBe(37);
  let now = await boxOf(page);
  near(now.y, was.y + 11);
  near(now.width, was.width);

  // A corner keeps the picture's proportions.
  const corner = page.locator('[data-handle="1,1"]');
  const c = (await corner.boundingBox())!;
  await page.mouse.move(c.x + 5, c.y + 5);
  await page.mouse.down();
  await page.mouse.move(c.x + 25, c.y + 8);
  await page.mouse.move(c.x + 45, c.y + 8);
  await page.mouse.up();
  await expect.poll(async () => (await boxOf(page)).width - now.width).toBeGreaterThan(38);
  const sized = await boxOf(page);
  near(sized.width / sized.height, now.width / now.height);
  await page.keyboard.press('Control+z');
  await expect.poll(async () => Math.round((await boxOf(page)).width - now.width)).toBe(0);

  // Arrow keys move it; Escape gives them back to the cells.
  now = await boxOf(page);
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => Math.round((await xOf(page)) - now.x)).toBe(1);

  // Order and deletion from the ribbon and the keyboard.
  await page.locator('[role="tab"][data-tab="page"]').click();
  await expect(page.locator('[data-command="arrange.forward"]').first()).toBeEnabled();
  await page.locator('[data-command="arrange.forward"]').first().click();
  await expect(frame(page)).toHaveAccessibleName('Logo & co');
  await page.keyboard.press('Delete');
  await expect(frame(page)).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await page.mouse.click(px + 40, py + 15);
  await expect(frame(page)).toHaveAccessibleName('Logo & co');
  await page.keyboard.press('Escape');
  await expect(frame(page)).toHaveCount(0);
  await expect(page.locator('[data-command="arrange.forward"]').first()).toBeDisabled();

  // The right button selects and shows the menu of an object.
  await page.mouse.click(px + 40, py + 15, { button: 'right' });
  await expect(frame(page)).toHaveCount(1);
  const menu = page.getByRole('menu');
  await expect(menu).toBeVisible();
  // Group and Order are menus of their own.
  await expect(menu.getByRole('menuitem')).toHaveCount(10);
  await page.keyboard.press('Escape');

  // Saved and opened again: the picture is where it was put.
  const placed = await boxOf(page);
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = test.info().outputPath('saved.xlsx');
  await (await download).saveAs(saved);
  await page.reload();
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await openFile(page, saved);
  await expect
    .poll(async () => {
      await page.mouse.click(px + 40, py + 15);
      return frame(page).count();
    })
    .toBe(1);
  const back = await boxOf(page);
  near(back.x, placed.x);
  near(back.y, placed.y);
  near(back.width, placed.width);
  expect(errors).toEqual([]);
});

test('a selected object takes copy, paste, Ctrl+D, Ctrl+drag and the text typed', async ({
  page,
  context,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await openFile(page, file);
  const name = page.getByLabel('Name box');
  await expect(name).toHaveValue('A1');
  const [px, py] = await at(page, 130, 60);
  await expect
    .poll(async () => {
      await page.mouse.click(px, py);
      return frame(page).count();
    })
    .toBe(1);
  // The Name Box has the object's name; a picture takes no text and neither does the cell.
  await expect(name).toHaveValue('Logo & co');
  await page.keyboard.type('lost');
  await expect(page.getByLabel('Formula bar', { exact: true })).toHaveValue('');
  const was = await boxOf(page);

  // Ctrl+D: 12 pt further, selected.
  await page.keyboard.press('Control+d');
  await expect.poll(async () => Math.round((await xOf(page)) - was.x)).toBe(16);
  near((await boxOf(page)).y, was.y + 16);
  // Copy and paste: the next free place beside the one copied.
  await page.keyboard.press('Control+c');
  await page.keyboard.press('Control+v');
  await expect.poll(async () => Math.round((await xOf(page)) - was.x)).toBe(32);
  // At the active cell when none is selected.
  await page.keyboard.press('Control+x');
  await expect(frame(page)).toHaveCount(0);
  // A1 still has what the file has.
  await expect(name).toHaveValue('A1');
  await expect(page.getByLabel('Formula bar', { exact: true })).toHaveValue('1');
  await page.keyboard.press('Control+v');
  await expect(frame(page)).toHaveCount(1);
  expect((await boxOf(page)).x).toBeLessThan(was.x - 20);
  // Ctrl+drag leaves the object and selects its copy where it is dropped.
  const from = await boxOf(page);
  const [cx, cy] = [from.x + from.width / 2, from.y + from.height / 2];
  await page.mouse.move(cx, cy);
  await page.keyboard.down('Control');
  await page.mouse.down();
  await page.mouse.move(cx + 200, cy + 100);
  await page.mouse.move(cx + 300, cy + 160);
  await page.mouse.up();
  await page.keyboard.up('Control');
  await expect.poll(async () => Math.round((await xOf(page)) - from.x)).toBe(300);
  await page.keyboard.press('Delete');
  await page.mouse.click(cx, cy);
  await expect(frame(page)).toHaveCount(1);
  await page.keyboard.press('Delete');
  await expect(frame(page)).toHaveCount(0);

  // The free form (E1:G5 of the file) takes the text typed.
  const { x, y } = await page.evaluate(() => {
    const c = document.querySelector('[data-testid="sheet-canvas"]') as HTMLCanvasElement;
    const ctx = c.getContext('2d')!;
    const d = ctx.getImageData(0, 0, c.width, c.height).data;
    let [x0, x1, y0, y1] = [1e9, 0, 1e9, 0];
    for (let i = 0; i < d.length; i += 4)
      if (d[i] === 0 && d[i + 1] === 176 && d[i + 2] === 80) {
        const [px1, py1] = [(i / 4) % c.width, Math.floor(i / 4 / c.width)];
        [x0, x1, y0, y1] = [
          Math.min(x0, px1),
          Math.max(x1, px1),
          Math.min(y0, py1),
          Math.max(y1, py1),
        ];
      }
    const r = c.getBoundingClientRect();
    const k = r.width / c.width;
    return { x: r.x + (x0 + (x1 - x0) * 0.75) * k, y: r.y + (y0 + (y1 - y0) * 0.4) * k };
  });
  await page.mouse.click(x, y);
  await expect(name).toHaveValue('Free');
  const text = page.getByTestId('shape-text');
  await expect(text).toBeFocused();
  await page.keyboard.type('Một');
  await page.keyboard.press('Enter');
  await page.keyboard.type('hai');
  await expect(text).toHaveValue('Một\nhai');
  await page.keyboard.press('Escape');
  // Still selected; more text is added to it.
  await expect(name).toHaveValue('Free');
  await page.keyboard.type('!');
  await expect(text).toHaveValue('Một\nhai!');
  await page.keyboard.press('Escape');
  // Keys pressed together with the click wait for the text of the shape.
  await page.keyboard.press('Escape');
  await expect(frame(page)).toHaveCount(0);
  await page.mouse.click(x, y);
  await page.keyboard.type('?');
  await expect(text).toHaveValue('Một\nhai!?');
  await page.keyboard.press('Backspace');
  await expect(text).toHaveValue('Một\nhai!');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = test.info().outputPath('text.xlsx');
  await (await download).saveAs(saved);
  await page.keyboard.press('Escape');
  await expect(frame(page)).toHaveCount(0);
  await expect(page.getByLabel('Formula bar', { exact: true })).toHaveValue('1');
  await page.reload();
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await openFile(page, saved);
  await expect
    .poll(async () => {
      await page.mouse.click(x, y);
      return name.inputValue();
    })
    .toBe('Free');
  await expect(text).toHaveValue('Một\nhai!');
  expect(errors).toEqual([]);
});

test('several objects: selected, aligned, grouped, turned, named and hidden', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await openFile(page, file);
  await expect(page.getByLabel('Name box')).toHaveValue('A1');
  await page.locator('[role="tab"][data-tab="page"]').click();
  const menu = async (id: string, command: string) => {
    await page.getByRole('button', { name: id, exact: true }).first().click();
    await page.locator(`[data-command="${command}"]`).last().click();
  };
  await page.locator('[data-command="arrange.selectionPane"]').first().click();
  const pane = page.getByTestId('sheet-selection-pane');
  const item = (name: string) =>
    pane.getByTestId('selection-item').filter({ hasText: new RegExp(`^${name}$`) });
  await expect(pane.getByTestId('selection-item')).toHaveText([
    'Group',
    'Unseen',
    'Line',
    'Free',
    'Frame',
    'Logo & co',
  ]);
  await item('Logo & co').click();
  await item('Frame').click({ modifiers: ['Control'] });
  await expect(frame(page)).toHaveCount(2);
  // On the grid: Ctrl+click takes one away and adds it again.
  const [px, py] = await at(page, 130, 60);
  for (const n of [1, 2]) {
    await page.keyboard.down('Control');
    await page.mouse.click(px, py);
    await page.keyboard.up('Control');
    await expect(frame(page)).toHaveCount(n);
  }
  await menu('Align', 'arrange.align.left');
  await expect
    .poll(async () => {
      const [a, b] = await Promise.all([0, 1].map((i) => frame(page).nth(i).boundingBox()));
      return Math.abs(a!.x - b!.x);
    })
    .toBeLessThan(0.6);
  await menu('Group', 'arrange.group');
  await expect(frame(page)).toHaveCount(1);
  await expect(page.getByLabel('Name box')).toHaveValue(/^Group \d+$/);
  await menu('Group', 'arrange.ungroup');
  await expect(frame(page)).toHaveCount(2);

  // Turned by the menu and by the handle over the box.
  await item('Logo & co').click();
  await expect(frame(page)).toHaveCount(1);
  await menu('Rotate', 'arrange.rotate.right');
  await expect(frame(page)).toHaveCSS('transform', /matrix\(0, 1, -1, 0/);
  await page.keyboard.press('Control+z');
  await expect(frame(page)).toHaveCSS('transform', 'none');
  const b = await boxOf(page);
  const h = (await page.getByTestId('shape-turn').boundingBox())!;
  await page.mouse.move(h.x + h.width / 2, h.y + h.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2 + 60, b.y + b.height / 2 - 20);
  await page.mouse.move(b.x + b.width / 2 + 90, b.y + b.height / 2);
  await page.mouse.up();
  await expect(frame(page)).toHaveCSS('transform', /matrix\(0, 1, -1, 0/);

  // Named and hidden in the pane.
  await item('Logo & co').dblclick();
  await page.getByTestId('selection-name').fill('Seal');
  await page.keyboard.press('Enter');
  await expect(item('Seal')).toHaveCount(1);
  await pane.getByRole('button', { name: 'Hide Seal' }).click();
  await expect(frame(page)).toHaveCount(0);
  await pane.getByRole('button', { name: 'Show Seal' }).click();
  await item('Seal').click();
  await expect(frame(page)).toHaveCount(1);

  // Saved: the turned picture, in a group with the rectangle.
  await item('Frame').click({ modifiers: ['Control'] });
  await menu('Group', 'arrange.group');
  await expect(frame(page)).toHaveCount(1);
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = test.info().outputPath('objects.xlsx');
  await (await download).saveAs(saved);
  await openFile(page, saved);
  await expect(pane.getByTestId('selection-item')).toHaveText([
    /^Group \d+$/,
    'Group',
    'Unseen',
    'Line',
    'Free',
  ]);
  expect(errors).toEqual([]);
});
