import { expect, test, type Page } from '@playwright/test';
import { insertDocTable } from './docRibbon';

// BlueDoc behaves as desktop word processors around shapes, headers and tables.

async function newDocument(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

const tab = (page: Page, name: string) => page.getByRole('tab', { name, exact: true });

/** Client point of page point (`x`, `y`) on the first page. */
async function pagePoint(page: Page, x: number, y: number) {
  const box = (await page.locator('canvas').first().boundingBox())!;
  const k = box.width / 595.3; // A4 page width in points
  return { x: box.x + x * k, y: box.y + y * k, k };
}

async function drag(page: Page, x: number, y: number, dx: number, dy: number) {
  const from = await pagePoint(page, x, y);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + dx * from.k, from.y + dy * from.k, { steps: 6 });
  await page.mouse.up();
}

/** Insert › Shapes › Rectangle (or a text box) dragged at (`x`, `y`), `w` × `h` points. */
async function draw(page: Page, box: [number, number, number, number], textBox = false) {
  await tab(page, 'Insert').click();
  if (textBox) {
    await page.getByTestId('insert.textBox-menu').click();
    await page.locator('[data-textbox="draw"]').click();
  } else {
    await page.getByTestId('shapes-menu').click();
    await page.locator('[data-shape-preset="rect"]').click();
  }
  await drag(page, ...box);
  // The new shape opens its tab.
  await expect(tab(page, 'Shape Format')).toHaveAttribute('aria-selected', 'true');
}

/** The caret blinks, and the edges of the handles are not smoothed the same way every time. */
const pageOnly = (page: Page) =>
  page.addStyleTag({
    content:
      ':is([data-testid="caret"], [data-testid="object-handles"], [data-testid="object-handles"] *) { visibility: hidden !important; }',
  });
/** The upper half of the first page: nothing of the status bar (its autosave time changes). */
async function shot(page: Page) {
  const box = (await page.locator('canvas').first().boundingBox())!;
  return page.screenshot({ clip: { x: box.x, y: box.y, width: box.width, height: 480 } });
}

test('every drawn shape is selected and opens Shape Format', async ({ page }) => {
  await newDocument(page);
  for (const y of [120, 260]) {
    await draw(page, [150, y, 120, 80]);
    await expect(tab(page, 'Shape Format')).toHaveAttribute('aria-selected', 'true');
    const handles = page.getByTestId('object-handles');
    await expect(handles).toHaveCount(1);
    // Eight sizing handles, and the one that turns the shape.
    await expect(handles.locator('> *')).toHaveCount(9);
    await expect(handles.getByTestId('object-knob')).toHaveCount(1);
  }
});

test('typing goes into the selected shape and never replaces it', async ({ page }) => {
  await newDocument(page);
  await pageOnly(page);
  await draw(page, [150, 120, 160, 100]);
  await expect(page.getByTestId('object-handles')).toHaveCount(1);
  const empty = await shot(page);
  await page.keyboard.insertText('Inside');
  await expect.poll(async () => (await shot(page)).equals(empty)).toBe(false);
  // The body text has no letters: they are in the shape.
  await expect(page.getByTestId('doc-a11y-mirror')).not.toContainText('Inside');
  // The first Esc leaves the text, the shape stays selected.
  await page.keyboard.press('Escape');
  await expect(tab(page, 'Shape Format')).toBeVisible();
  await page.keyboard.press('Control+z');
  await expect.poll(async () => (await shot(page)).equals(empty)).toBe(true);
});

test('dragging one picked shape moves them all in one undo step', async ({ page }) => {
  await newDocument(page);
  await pageOnly(page);
  await draw(page, [120, 120, 80, 60]);
  await draw(page, [120, 260, 80, 60]);
  const first = await pagePoint(page, 160, 150);
  await page.keyboard.down('Control');
  await page.mouse.click(first.x, first.y);
  await page.keyboard.up('Control');
  const frames = page.getByTestId('object-frame');
  await expect(frames).toHaveCount(2);
  const tops = () => frames.evaluateAll((f) => f.map((e) => e.getBoundingClientRect().left));
  const before = await tops();
  const start = await shot(page);
  await drag(page, 160, 150, 90, 0);
  const k = first.k;
  await expect
    .poll(async () => (await tops()).map((x, i) => Math.round(x - before[i]!)))
    .toEqual([Math.round(90 * k), Math.round(90 * k)]);
  await page.keyboard.press('Control+z');
  await expect
    .poll(async () => (await tops()).map((x, i) => Math.round(x - before[i]!)))
    .toEqual([0, 0]);
  await expect.poll(async () => (await shot(page)).equals(start)).toBe(true);
});

test('Select Objects picks what a dragged frame holds until Esc', async ({ page }) => {
  await newDocument(page);
  await pageOnly(page);
  await draw(page, [120, 120, 80, 60]);
  await draw(page, [120, 260, 80, 60]);
  await tab(page, 'Home').click();
  await page.getByTestId('edit.selectMenu-menu').click();
  await page.locator('[data-command="edit.selectObjects"]').click();
  const frames = page.getByTestId('object-frame');
  // A frame that holds only a part of a shape does not take it.
  await drag(page, 90, 90, 140, 200);
  await expect(page.getByTestId('object-handles')).toHaveCount(1);
  await expect(frames).toHaveCount(0);
  await drag(page, 320, 350, -240, -250);
  await expect(frames).toHaveCount(2);
  // A drag from one of them moves both.
  const left = () => frames.first().evaluate((e) => Math.round(e.getBoundingClientRect().left));
  const from = await left();
  await drag(page, 160, 150, 60, 0);
  await expect.poll(left).toBeGreaterThan(from + 20);
  // A press beside them lets them go; after Esc the pointer selects text again.
  const beside = await pagePoint(page, 420, 300);
  await page.mouse.click(beside.x, beside.y);
  await expect(frames).toHaveCount(0);
  await expect(page.getByTestId('object-handles')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.keyboard.insertText('Text');
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Text');
});

test('Ctrl+drag selects several pieces of text that change together', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('onetwothree');
  await page.keyboard.press('Enter');
  await page.keyboard.insertText('fourfivesix');
  const caret = (await page.getByTestId('caret').boundingBox())!;
  const [y1, y2] = [caret.y - caret.height / 2, caret.y + caret.height / 2];
  // From the end of each line to the left over its last letters.
  const swipe = async (y: number) => {
    await page.mouse.move(caret.x + 2, y);
    await page.mouse.down();
    await page.mouse.move(caret.x - 8, y, { steps: 4 });
    await page.mouse.move(caret.x - 22, y, { steps: 4 });
    await page.mouse.up();
  };
  const text = page.getByTestId('doc-a11y-mirror');
  await swipe(y1);
  await page.keyboard.down('Control');
  await swipe(y2);
  await page.keyboard.up('Control');
  // Delete takes both pieces; one undo brings both back.
  await page.keyboard.press('Delete');
  await expect(text).not.toContainText(/onetwothree/i);
  await expect(text).not.toContainText('fourfivesix');
  await expect(text).toContainText(/onetwo/i);
  await expect(text).toContainText('fourfiv');
  await page.keyboard.press('Control+z');
  await expect(text).toContainText(/onetwothree/i);
  await expect(text).toContainText('fourfivesix');
  // All text formatted alike, from the Select menu.
  await page.mouse.click(caret.x - 30, y1);
  await page.getByTestId('edit.selectMenu-menu').click();
  await page.locator('[data-command="edit.selectSimilar"]').click();
  await page.keyboard.press('Delete');
  await expect(text).not.toContainText(/one/i);
  await expect(text).not.toContainText('four');
});

test('Ctrl+Home scrolls to the top of the first page', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.press('Control+Enter');
  await expect.poll(async () => (await pagePoint(page, 0, 0)).y).toBeLessThan(0);
  await page.keyboard.press('Control+Home');
  const ribbon = (await page.getByTestId('ribbon').boundingBox())!;
  await expect
    .poll(async () => (await pagePoint(page, 0, 0)).y)
    .toBeGreaterThan(ribbon.y + ribbon.height);
});

test('a header is edited on the page with the document text faded or hidden', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Body text');
  const at = await pagePoint(page, 200, 25);
  await page.mouse.dblclick(at.x, at.y);
  const tag = page.getByTestId('hf-kind');
  await expect(tag).toHaveText('Header');
  await expect(page.getByTestId('hf-bar')).toHaveCount(0);
  const frame = page.getByTestId('hf-frame');
  await expect(frame).toHaveAttribute('data-text', 'faded');
  await tab(page, 'Header & Footer').click();
  await page.locator('[data-command="hf.showText"]').first().click();
  await expect(frame).toHaveAttribute('data-text', 'hidden');
  await page.locator('[data-command="hf.showText"]').first().click();
  await expect(frame).toHaveAttribute('data-text', 'faded');
  // An alignment tab puts the next text at the right margin whatever the tab stops are.
  await page.locator('[data-command="insert.alignTab"]').first().click();
  await page.getByTestId('align-tab-Right').check();
  await page.getByTestId('align-tab-ok').click();
  await page.keyboard.insertText('Right');
  const k = at.k;
  await expect
    .poll(async () => {
      const caret = (await page.getByTestId('caret').boundingBox())!;
      const right = await pagePoint(page, 595.3 - 42.5, 0);
      return Math.abs(caret.x - right.x) / k;
    })
    .toBeLessThan(2);
});

test('table gridlines, eraser and the borders dialog', async ({ page }) => {
  await newDocument(page);
  await tab(page, 'Insert').click();
  await insertDocTable(page);
  // The eraser on an outer line takes that one line away: with the gridlines on, exactly
  // one shows in its place.
  await tab(page, 'Table Layout').click();
  await page.locator('[data-command="table.gridlines"]').first().click();
  const drawn = page.locator('[data-grid]').first();
  const cell = (await page.getByTestId('caret').boundingBox())!;
  await page.locator('[data-command="table.eraser"]').first().click();
  await page.mouse.click(cell.x - 5.4 * (96 / 72), cell.y + cell.height / 2);
  await expect(drawn).toHaveAttribute('data-grid', '1');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+z');
  await expect(drawn).toHaveAttribute('data-grid', '0');
  await page.locator('[data-command="table.gridlines"]').first().click();
  await tab(page, 'Table Design').click();
  // Corner button of the Borders group.
  await page.locator('[data-launcher][data-command="table.bordersDialog"]').click();
  await page.getByTestId('pb-setting-none').check();
  await page.getByTestId('paragraph-borders-ok').click();
  const sheet = page.locator('[data-grid]').first();
  await tab(page, 'Table Layout').click();
  await expect(sheet).toHaveAttribute('data-grid', '0');
  await page.locator('[data-command="table.gridlines"]').first().click();
  await expect.poll(async () => Number(await sheet.getAttribute('data-grid'))).toBeGreaterThan(8);
  const lines = Number(await sheet.getAttribute('data-grid'));
  // The automatic row shows the height it has.
  await expect(page.getByTestId('layout-rowHeight')).not.toHaveValue('0');
  // The eraser takes away the line between two cells.
  await page.locator('[data-command="table.eraser"]').first().click();
  const grid = (await page.locator('.bo-page-guides path').first().boundingBox())!;
  const x = grid.x + grid.width / 3;
  const y = grid.y + grid.height / 6;
  await page.mouse.click(x, y);
  await expect.poll(async () => Number(await sheet.getAttribute('data-grid'))).toBeLessThan(lines);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-command="table.eraser"]').first()).toHaveAttribute(
    'aria-pressed',
    'false',
  );
  await page.keyboard.press('Control+z');
  await expect(sheet).toHaveAttribute('data-grid', String(lines));
});

test('Create Link lets text continue in an empty text box', async ({ page }) => {
  await newDocument(page);
  await pageOnly(page);
  await draw(page, [120, 130, 110, 40], true);
  await draw(page, [320, 130, 110, 60], true);
  const one = await pagePoint(page, 150, 150);
  await page.mouse.click(one.x, one.y);
  await page.keyboard.insertText('word '.repeat(30));
  await tab(page, 'Shape Format').click();
  const before = await shot(page);
  const link = page.locator('[data-command="shape.createLink"]').first();
  await expect(link).toHaveText(/Create Link/);
  await link.click();
  const two = await pagePoint(page, 370, 160);
  await page.mouse.click(two.x, two.y);
  await expect(link).toHaveText(/Break Link/);
  await expect.poll(async () => (await shot(page)).equals(before)).toBe(false);
  await link.click();
  await expect(link).toHaveText(/Create Link/);
});

test('Home: Cut and Copy need a selection, the colour buttons repeat the last colour', async ({
  page,
}) => {
  await newDocument(page);
  await page.keyboard.insertText('One two');
  const cut = page.locator('[data-command="edit.cut"]').first();
  const copy = page.locator('[data-command="edit.copy"]').first();
  await expect(cut).toHaveAttribute('aria-disabled', 'true');
  await expect(copy).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Control+Shift+ArrowLeft');
  await expect(cut).toHaveAttribute('aria-disabled', 'false');
  // The button itself applies its colour (yellow at first), without opening the palette.
  await page.getByTestId('highlight-color-apply').click();
  await expect(page.getByTestId('highlight-color-panel')).toHaveCount(0);
  await page.getByTestId('highlight-color').click();
  await expect(
    page.getByTestId('highlight-color-panel').locator('[data-color="FFFF00"]'),
  ).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('highlight-color-panel').locator('[data-color="00FF00"]').click();
  // Another word gets the colour picked last.
  await page.keyboard.press('Home');
  await page.keyboard.press('Control+Shift+ArrowRight');
  await page.getByTestId('highlight-color-apply').click();
  await page.getByTestId('highlight-color').click();
  await expect(
    page.getByTestId('highlight-color-panel').locator('[data-color="00FF00"]'),
  ).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  // The size list shows every size and applies the one clicked.
  await page.getByTestId('font-size-list').click();
  await page.getByTestId('font-size-list-panel').locator('[data-size="20"]').click();
  await expect(page.getByTestId('font-size')).toHaveValue('20');
});

test('Insert › Table opens the size grid with the table commands', async ({ page }) => {
  await newDocument(page);
  await tab(page, 'Insert').click();
  await page.getByTestId('insert.table-menu').click();
  const grid = page.getByTestId('table-grid');
  const title = page.getByTestId('table-grid-title');
  await expect(title).toHaveText('Insert Table');
  await grid.locator('[data-cell="4x3"]').hover();
  await expect(title).toHaveText('4x3 Table');
  await expect(grid.locator('[data-on]')).toHaveCount(12);
  // The arrows walk the grid, and past its last row the commands.
  await grid.locator('[data-cell="2x7"]').focus();
  await page.keyboard.press('ArrowDown');
  await expect(title).toHaveText('2x8 Table');
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('[data-command="insert.tableDialog"]')).toBeFocused();
  await grid.locator('[data-cell="4x1"]').click();
  await expect(page.getByTestId('table-grid')).toHaveCount(0);
  // Four cells: the fourth Tab adds a second row.
  await expect(tab(page, 'Table Design')).toBeVisible();
  await page.keyboard.insertText('A');
  for (let i = 0; i < 4; i++) await page.keyboard.press('Tab');
  await page.keyboard.insertText('B');
  await expect(page.getByTestId('status-words')).toHaveText('2 words');
});

test('Ctrl+End scrolls to the end of a document with merged table cells', async ({ page }) => {
  await newDocument(page);
  await tab(page, 'Insert').click();
  await page.getByTestId('insert.table-menu').click();
  await page.getByTestId('table-grid').locator('[data-cell="2x3"]').click();
  await expect(tab(page, 'Table Design')).toBeVisible();
  await page.keyboard.press('Shift+ArrowDown');
  await tab(page, 'Table Layout').click();
  await page.locator('[data-command="table.mergeCells"]').click();
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText(Array.from({ length: 90 }, (_, i) => `Line ${i}`).join('\n'));
  await page.keyboard.press('Control+Home');
  await expect(page.getByTestId('status-page')).toHaveText(/^Page 1 of [2-9]/);
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText(' END');
  const caret = page.getByTestId('caret');
  await expect(caret).toBeInViewport();
  await expect(page.getByTestId('status-page')).toHaveText(/^Page ([2-9]) of \1$/);
});

test('status bar shows the accessibility state and opens the checker', async ({ page }) => {
  await newDocument(page);
  const state = page.getByTestId('status-accessibility');
  await expect(state).toHaveAttribute('data-state', 'good', { timeout: 15_000 });
  // Hard-to-read text (a table without a header row does not count, as in the reference).
  await page.keyboard.insertText('Red words');
  await page.keyboard.press('Control+a');
  // The button's first colour is red: 4.0 : 1 on white.
  await page.getByTestId('text-color-apply').click();
  await expect(state).toHaveAttribute('data-state', 'investigate', { timeout: 15_000 });
  await state.click();
  await expect(page.getByTestId('inspect-panel-accessibility')).toBeVisible();
});

test('status bar names the page of the caret while it is in view', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('one');
  await page.keyboard.press('Control+Enter');
  await page.keyboard.insertText('two');
  const status = page.getByTestId('status-page');
  const caret = page.getByTestId('caret');
  // The new page comes in from below: page 1 is still on top.
  await expect(page.locator('.bo-page[data-page="1"]')).toBeInViewport();
  await expect(caret).toBeInViewport();
  await expect(status).toHaveText('Page 2 of 2');
  // Out of view: the page on top.
  await page.getByTestId('document-view').hover({ position: { x: 300, y: 200 } });
  await page.mouse.wheel(0, -5000);
  await expect(caret).not.toBeInViewport();
  await expect(status).toHaveText('Page 1 of 2');
  await page.keyboard.insertText('!');
  await expect(status).toHaveText('Page 2 of 2');
});
