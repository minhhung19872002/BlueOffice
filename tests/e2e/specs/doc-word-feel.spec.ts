import { expect, test, type Page } from '@playwright/test';
import { docCommand } from './docRibbon';

// BlueDoc behaves as desktop word processors around shapes, headers, tables and recovery.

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
    await page.getByTestId('textbox-menu').click();
    await page.locator('[data-textbox="draw"]').click();
  } else {
    await page.getByTestId('shapes-menu').click();
    await page.locator('[data-shape-preset="rect"]').click();
  }
  await drag(page, ...box);
}

const noCaret = (page: Page) =>
  page.addStyleTag({ content: '[data-testid="caret"] { visibility: hidden !important; }' });
const shot = (page: Page) =>
  page
    .locator('canvas')
    .first()
    .screenshot({ mask: [page.getByTestId('status-bar')] });

test('every drawn shape is selected and opens Shape Format', async ({ page }) => {
  await newDocument(page);
  for (const y of [120, 260]) {
    await draw(page, [150, y, 120, 80]);
    await expect(tab(page, 'Shape Format')).toHaveAttribute('aria-selected', 'true');
    const handles = page.getByTestId('object-handles');
    await expect(handles).toHaveCount(1);
    await expect(handles.locator('> *')).toHaveCount(8);
  }
});

test('typing goes into the selected shape and never replaces it', async ({ page }) => {
  await newDocument(page);
  await noCaret(page);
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
  await noCaret(page);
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

test('a restored document opens beside a changed one, AutoRecovered until it is saved', async ({
  page,
  context,
}) => {
  test.setTimeout(120_000);
  // An earlier session that ended without saving.
  await newDocument(page);
  await page.keyboard.insertText('Draft kept by autosave');
  await expect(page.getByTestId('status-info')).toHaveText(/^Autosaved/, { timeout: 30_000 });
  await page.reload();
  await expect(page.getByTestId('recovery')).toHaveCount(1, { timeout: 30_000 });
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Typed in the new document');
  await expect(page.getByTestId('status-info')).toHaveText(/^Autosaved/, { timeout: 30_000 });

  const opened = context.waitForEvent('page');
  await page.getByTestId('recovery').getByText('Restore', { exact: true }).click();
  const other = await opened;
  await expect(other.getByTestId('save-state')).toHaveText('AutoRecovered', { timeout: 60_000 });
  await expect(other.getByTestId('doc-a11y-mirror')).toContainText('Draft kept by autosave');
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Typed in the new document');
  const download = other.waitForEvent('download');
  await other.keyboard.press('Control+s');
  await download;
  await expect(other.getByTestId('save-state')).toHaveText('Saved');
  // The text typed beside it is still kept: it is offered when this window ends too.
  await page.bringToFront();
  await page.reload();
  await expect(page.getByTestId('recovery')).toHaveCount(1, { timeout: 30_000 });
  await page.getByTestId('recovery').getByText('Restore', { exact: true }).click();
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Typed in the new document');
  await expect(page.getByTestId('save-state')).toHaveText('AutoRecovered');
  expect(context.pages()).toHaveLength(2);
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
  await (await docCommand(page, 'insert.table')).click();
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
  await noCaret(page);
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
