import { expect, test, type Page } from '@playwright/test';

// BlueSheet: a drag past the edge scrolls the grid, the Name Box counts the cells being
// selected, a typed number widens its column, sheets are copied / hidden / shown again, and
// F11 puts a chart on a sheet of its own.

async function openSheet(page: Page) {
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'A1');
}

const nameBox = (page: Page) => page.getByLabel('Hộp tên');
const tabs = (page: Page) => page.getByTestId(/^sheet-tab-\d+$/);

async function put(page: Page, ref: string, v: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
  await page.keyboard.type(v);
  await page.keyboard.press('Enter');
}

test('a drag resting below the grid goes on selecting rows; the Name Box counts them', async ({
  page,
}) => {
  await openSheet(page);
  const box = (await page.getByTestId('sheet-canvas').boundingBox())!;
  // B2, then two columns and two rows further.
  await page.mouse.move(box.x + 40 + 64 + 20, box.y + 20 + 20 + 10);
  await page.mouse.down();
  await page.mouse.move(box.x + 40 + 64 * 2 + 20, box.y + 20 + 20 * 3 + 10, { steps: 4 });
  await expect(nameBox(page)).toHaveValue('3R x 2C');
  await page.mouse.move(box.x + 40 + 64 * 2 + 20, box.y + box.height + 12, { steps: 4 });
  const last = async () => {
    const sel = await page.getByTestId('sheet-overlay').getAttribute('data-sel');
    return Number(/\d+$/.exec(sel ?? '')?.[0] ?? 0);
  };
  const first = await last();
  // The pointer does not move any more.
  await expect.poll(last, { timeout: 15_000 }).toBeGreaterThan(first + 10);
  await page.mouse.up();
  await expect(nameBox(page)).toHaveValue('B2');
  const stopped = await last();
  await page.waitForTimeout(400);
  expect(await last()).toBe(stopped);
});

test('sheets are copied, hidden and shown again from the tab menu', async ({ page }) => {
  await openSheet(page);
  await put(page, 'A1', '42');
  const name = (await tabs(page).first().innerText()).trim();
  const menu = async (command: string) => {
    await tabs(page).first().click({ button: 'right' });
    await page
      .getByTestId('context-menu-sheetTab')
      .locator(`[data-menu-command="${command}"]`)
      .click();
  };
  await menu('sheet.moveCopy');
  await page.getByTestId('sheet-move-copy').check();
  await page.getByTestId('sheet-move-ok').click();
  await expect(tabs(page)).toHaveText([`${name} (2)`, name]);
  await expect(page.getByTestId('sheet-tab-0')).toHaveAttribute('aria-selected', 'true');
  await menu('sheet.hide');
  await expect(tabs(page)).toHaveText([name]);
  await menu('sheet.unhide');
  await page.getByTestId('sheet-unhide-ok').click();
  await expect(tabs(page)).toHaveText([`${name} (2)`, name]);
});

test('F11 puts a chart of the selection on a sheet of its own, undone in one step', async ({
  page,
}) => {
  await openSheet(page);
  await put(page, 'A1', '1');
  await put(page, 'A2', '2');
  await nameBox(page).click();
  await nameBox(page).fill('A1:A2');
  await nameBox(page).press('Enter');
  await page.keyboard.press('F11');
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByTestId('sheet-tab-0')).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Control+z');
  await expect(tabs(page)).toHaveCount(1);
});

test('a typed number that does not fit widens its column', async ({ page }) => {
  await openSheet(page);
  await put(page, 'A1', '1');
  const width = async () => {
    await nameBox(page).click();
    await nameBox(page).fill('A1');
    await nameBox(page).press('Enter');
    const h = page.getByTestId('fill-handle').locator('..');
    return (await h.boundingBox())!.width;
  };
  const before = await width();
  await put(page, 'A1', '12345678901');
  await expect.poll(width).toBeGreaterThan(before + 5);
});
