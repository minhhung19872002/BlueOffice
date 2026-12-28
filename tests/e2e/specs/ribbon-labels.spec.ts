import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { crc32, inflateRawSync } from 'node:zlib';
import { expect, test, type Locator, type Page } from '../test';
import { docCommand, insertDocTable, openDocMenu, runDocCommand, unfoldGroup } from './docRibbon';

/** For pictures of the page: no blinking caret, no table handles (hidden while a drawing tool is
 * on), no status item that comes in by itself. */
const STILL = `[data-testid="caret"] { visibility: hidden !important; }
[data-testid="table-frame"] { visibility: hidden !important; }
[data-testid="status-accessibility"] { display: none !important; }`;

/** Pick a colour in the drop-down colour box of a dialog. */
async function pickColor(dialog: Locator, id: string, hex: string) {
  await dialog.getByTestId(id).click();
  await dialog.locator(`[data-color="${hex}"]`).click();
}

// Compact groups must not truncate their names as the ribbon replans on resize.
test('ribbon group names fit at desktop widths in all apps and tabs', async ({ page }) => {
  test.setTimeout(120_000);
  for (const width of [720, 900, 1164, 1366]) {
    await page.setViewportSize({ width, height: 782 });
    for (const app of ['doc', 'sheet', 'slide']) {
      await page.goto(`/${app}`);
      if (app === 'doc') await page.getByTestId('new-document').click();
      if (app === 'slide') await page.getByTestId('new-presentation').click();
      const tabs = page.locator('[data-testid=ribbon] [role=tab]');
      await expect(tabs.first()).toBeVisible();
      const names = (await tabs.allTextContents()).map((name) => name.trim()).filter(Boolean);
      for (const name of names) {
        await tabs.filter({ hasText: name }).first().click();
        await expect
          .poll(
            () =>
              page.evaluate(() =>
                [...document.querySelectorAll<HTMLElement>('[data-group] [class*="groupLabel"]')]
                  .filter(
                    (el) =>
                      el.getClientRects().length > 0 &&
                      // Cut off, or over the next group (its corner button would be covered).
                      (el.scrollWidth > el.clientWidth + 1 ||
                        el.getBoundingClientRect().right >
                          el.closest('[data-group]')!.getBoundingClientRect().right + 1),
                  )
                  .map((el) => el.textContent?.trim()),
              ),
            { message: `${app}, ${width}px, ${name}` },
          )
          .toEqual([]);
      }
    }
  }
});

// Layout › Paragraph, as in desktop word processors: indent and spacing boxes for the
// selected paragraphs; the spin keys apply at once, a typed value on Enter.
test('Layout tab indent and spacing boxes format the paragraph', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Hello world');
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  const before = page.getByTestId('layout-spaceBefore');
  await expect(before).toHaveValue('0');
  await before.fill('12');
  await before.press('Enter');
  const left = page.getByTestId('layout-indentLeft');
  await left.focus();
  await left.press('ArrowUp');
  // The values come back from the engine's paragraph state.
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await expect(before).toHaveValue('12');
  await expect(left).toHaveValue('0.1');
  // Undo takes the indent back.
  await page.keyboard.press('Control+z');
  await expect(left).toHaveValue('0');
});

// Design › Colors / Fonts / Effects apply one part of a theme, as word processors offer;
// each is one undoable change of the document.
test('Design tab theme colours, fonts and effects', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const undo = page.locator('[data-command="edit.undo"]').first();
  await expect(undo).toHaveAttribute('aria-disabled', 'true');
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  await page.getByTestId('design.fonts-menu').click();
  await page.locator('[data-theme-part="sunset"]').click();
  // Undo sits on the Home tab.
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(undo).toHaveAttribute('aria-disabled', 'false');
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  await page.getByTestId('design.colors-menu').click();
  await expect(page.locator('[role="menu"] [data-theme-part]')).not.toHaveCount(0);
  await page.locator('[role="menu"] [data-theme-part]').nth(1).click();
  await page.getByTestId('design.effects-menu').click();
  await page.locator('[data-effects-id="soft"]').click();
  await expect(page.locator('[role="menu"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('Design tab style set tiles show a miniature page and apply the set', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  await page.getByTestId('design.styleSets-menu').click();
  const tiles = page.locator('[data-style-set]');
  await expect(tiles).toHaveCount(6);
  await expect(tiles.first()).toContainText('Title');
  await expect(tiles.first()).toHaveAttribute('title', /pt after/);
  await page.locator('[data-style-set="double"]').click();
  await expect(page.locator('[role="menu"]')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(page.locator('[data-command="edit.undo"]').first()).toHaveAttribute(
    'aria-disabled',
    'false',
  );
});

// Home › Paragraph carries Sort, Show/Hide ¶, Shading and Borders, as word processors do.
test('Home paragraph sort, shading and borders change the document', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Pear');
  await page.keyboard.press('Enter');
  await page.keyboard.insertText('Apple');
  await page.keyboard.press('Control+a');
  await page.locator('[data-command="format.sort"]').first().click();
  await page.getByTestId('sort-text-ok').click();
  await expect(page.getByTestId('sort-text-dialog')).toHaveCount(0);
  await page.getByTestId('paragraph-shading').click();
  await page.locator('[data-color]:not([data-color="auto"])').first().click();
  await page.getByTestId('paragraph-borders').click();
  await expect(page.locator('[data-border]')).toHaveCount(16);
  await page.locator('[data-border="outside"]').click();
  await expect(page.locator('[role="menu"]')).toHaveCount(0);
  const marks = page.locator('[data-command="view.formattingMarks"]').first();
  await marks.click();
  await expect(marks).toHaveAttribute('aria-pressed', 'true');
  // The sorted text, read back through the focused reader.
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const text = page.getByTestId('reader-text').locator('p');
  await expect(text.first()).toHaveText('Apple');
  await expect(text.nth(1)).toHaveText('Pear');
  expect(errors).toEqual([]);
});

// Home › Paragraph launcher opens the Paragraph dialog; its values come back from the engine.
test('Paragraph dialog sets indents, spacing and line breaks', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Hello world');
  await page.getByRole('button', { name: 'Paragraph…' }).first().click();
  const dialog = page.getByTestId('paragraph-dialog');
  await expect(dialog).toBeVisible();
  await dialog.getByTestId('para-align').selectOption('center');
  await dialog.getByTestId('para-left').fill('0.5');
  await dialog.getByTestId('para-special').selectOption('hanging');
  await dialog.getByTestId('para-by').fill('0.25');
  await dialog.getByTestId('para-after').fill('18');
  await dialog.getByTestId('para-spacing').selectOption('double');
  await dialog.getByTestId('para-tab-breaks').click();
  await dialog.getByTestId('para-keepNext').check();
  await dialog.getByTestId('paragraph-ok').click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator('[data-command="format.alignCenter"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  // Reopened, the dialog shows the paragraph's new values.
  await page.getByRole('button', { name: 'Paragraph…' }).first().click();
  await expect(dialog.getByTestId('para-left')).toHaveValue('0.5"');
  await expect(dialog.getByTestId('para-special')).toHaveValue('hanging');
  await expect(dialog.getByTestId('para-by')).toHaveValue('0.25"');
  await expect(dialog.getByTestId('para-after')).toHaveValue('18 pt');
  await expect(dialog.getByTestId('para-spacing')).toHaveValue('double');
  await page.keyboard.press('Escape');
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await expect(page.getByTestId('layout-indentLeft')).toHaveValue('0.5');
  expect(errors).toEqual([]);
});

// Layout › Breaks: page and section breaks as word processors list them.
test('Layout breaks menu inserts page and section breaks', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('One');
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.getByTestId('layout.breaks-menu').click();
  await expect(page.locator('[data-break]')).toHaveCount(7);
  await page.locator('[data-break="page"]').click();
  await expect(page.getByTestId('status-page')).toContainText('2');
  await page.getByTestId('layout.breaks-menu').click();
  await page.locator('[data-break="nextPage"]').click();
  await expect(page.getByTestId('status-page')).toContainText('3');
  await page.getByTestId('layout.breaks-menu').click();
  await page.locator('[data-break="textWrapping"]').click();
  await expect(page.locator('[role="menu"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

// Insert › Blank Page: an empty page with the caret on it, undone in one step.
test('Insert blank page adds an empty page in one undo step', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('One');
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await unfoldGroup(page, 'pages');
  await page.locator('[data-command="insert.blankPage"]').first().click();
  await expect(page.getByTestId('status-page')).toHaveText(/2\D+3/);
  await page.keyboard.press('Control+z');
  await expect(page.getByTestId('status-page')).toHaveText(/1\D+1/);
});

// View › Zoom › One Page / Multiple Pages fit whole pages into the window.
test('View one page and multiple pages zoom to whole pages', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Enter');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  const zoom = page.getByTestId('status-zoom');
  await page.locator('[data-command="view.onePage"]').first().click();
  await expect(zoom).not.toHaveText(/100\s*%/);
  const pages = page.locator('canvas');
  const one = await pages.first().boundingBox();
  expect(one!.y + one!.height).toBeLessThanOrEqual(782);
  await page.locator('[data-command="view.multiplePages"]').first().click();
  await expect
    .poll(async () => {
      const [a, b] = [await pages.nth(0).boundingBox(), await pages.nth(1).boundingBox()];
      return a && b ? Math.abs(a.y - b.y) < 2 && b.x > a.x : false;
    })
    .toBe(true);
  await page.locator('[data-command="view.fitWidth"]').first().click();
  await expect
    .poll(async () => {
      const [a, b] = [await pages.nth(0).boundingBox(), await pages.nth(1).boundingBox()];
      return a && b ? b.y > a.y + a.height - 2 : false;
    })
    .toBe(true);
});

// View › Zoom… and the status bar percentage open the Zoom dialog.
test('Zoom dialog sets a percentage and whole pages', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const zoom = page.getByTestId('status-zoom');
  await zoom.click();
  const dialog = page.getByTestId('zoom-dialog');
  await expect(dialog).toBeVisible();
  await dialog.getByTestId('zoom-percent').fill('150');
  await dialog.getByTestId('zoom-ok').click();
  await expect(zoom).toHaveText('150%');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.zoomDialog"]').first().click();
  await dialog.getByTestId('zoom-onePage').check();
  await dialog.getByTestId('zoom-ok').click();
  await expect(dialog).toHaveCount(0);
  await expect(zoom).not.toHaveText('150%');
});

// View › Show › Gridlines: a display-only grid over the pages.
test('View gridlines toggle a grid over the pages', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  const grid = page.locator('[data-command="view.gridlines"]').first();
  const overlay = page.locator('.bo-overlay').first();
  await grid.click();
  await expect(grid).toHaveAttribute('aria-pressed', 'true');
  await expect(overlay).toHaveCSS('background-image', /linear-gradient/);
  await grid.click();
  await expect(overlay).toHaveCSS('background-image', 'none');
});

// View › Page Movement › Side to Side: whole pages in one row, back to vertical.
test('View page movement side to side and vertical', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Enter');
  await page.keyboard.press('Control+Enter');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  const side = page.locator('[data-command="view.pageMovementSide"]').first();
  await side.click();
  await expect(side).toHaveAttribute('aria-pressed', 'true');
  const pages = page.locator('.bo-page');
  await expect
    .poll(async () => {
      const [a, b] = [await pages.nth(0).boundingBox(), await pages.nth(1).boundingBox()];
      return a && b ? Math.abs(a.y - b.y) < 2 && b.x > a.x + a.width - 2 : false;
    })
    .toBe(true);
  await page.locator('[data-command="view.pageMovementVertical"]').first().click();
  await expect
    .poll(async () => {
      const [a, b] = [await pages.nth(0).boundingBox(), await pages.nth(1).boundingBox()];
      return a && b ? b.y > a.y + a.height - 2 : false;
    })
    .toBe(true);
});

// Mailings › Preview Results › First / Last record.
test('Mailings first and last record previews', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  // Without a recipient list there are no merge fields to highlight.
  const highlight = page.locator('[data-command="mailings.highlightFields"]').first();
  await expect(highlight).toHaveAttribute('aria-disabled', 'true');
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="mailings.selectRecipients"]').first().click();
  await (
    await chooser
  ).setFiles({
    name: 'people.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('Name\nAlice\nBob\nCarol\n'),
  });
  await expect(highlight).toHaveAttribute('aria-disabled', 'false');
  await page.getByTestId('merge-field').filter({ hasText: 'Name' }).click();
  const record = page.getByTestId('merge-record');
  await page.locator('[data-command="mailings.lastRecord"]').first().click();
  await expect(record).toHaveValue('3');
  await page.locator('[data-command="mailings.firstRecord"]').first().click();
  await expect(record).toHaveValue('1');
  await record.fill('2');
  await expect(record).toHaveValue('2');
  await page.locator('[data-command="mailings.nextRecord"]').first().click();
  await expect(record).toHaveValue('3');
});

// Insert › Text › Date & Time: the current date as text or as a DATE field.
test('Date and Time dialog inserts the date as text or a field', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.locator('[data-command="insert.dateTime"]').first().click();
  const dialog = page.getByTestId('date-time-dialog');
  const year = String(new Date().getFullYear());
  await expect(dialog.getByTestId('date-time-formats').locator('option').first()).toContainText(
    year,
  );
  await dialog.getByTestId('date-time-formats').selectOption('4'); // yyyy-MM-dd
  await dialog.getByTestId('date-time-ok').click();
  await expect(dialog).toHaveCount(0);
  await page.locator('[data-command="insert.dateTime"]').first().click();
  await dialog.getByTestId('date-time-update').check();
  await dialog.getByTestId('date-time-ok').click();
  // Text and field both read back as the date in the focused reader.
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  await expect(page.getByTestId('reader-text')).toContainText(`${year}-`);
});

// Home › Paragraph › Borders › Borders and Shading: exact borders and fill.
test('Borders and Shading dialog sets paragraph borders and fill', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Boxed text');
  const undo = page.locator('[data-command="edit.undo"]').first();
  const before = await page.locator('canvas').first().screenshot();
  await page.getByTestId('paragraph-borders').click();
  await page.locator('[data-border="dialog"]').click();
  const dialog = page.getByTestId('paragraph-borders-dialog');
  await dialog.getByTestId('pb-setting-shadow').check();
  await dialog.getByTestId('pb-style-double').click();
  await dialog.getByTestId('pb-width').selectOption('12');
  await dialog.getByTestId('pb-edge-left').click();
  await expect(dialog.getByTestId('pb-setting-custom')).toBeChecked();
  await expect(dialog.getByTestId('pb-preview')).toHaveCSS('border-left-color', 'rgba(0, 0, 0, 0)');
  await dialog.getByTestId('pb-tab-shading').click();
  await pickColor(dialog, 'pb-fill', 'FFFF00');
  await dialog.getByTestId('paragraph-borders-ok').click();
  await expect(dialog).toHaveCount(0);
  await expect(undo).toHaveAttribute('aria-disabled', 'false');
  // The page is drawn again with the border and fill.
  await expect
    .poll(async () => (await page.locator('canvas').first().screenshot()).equals(before))
    .toBe(false);
  expect(errors).toEqual([]);
});

// Borders and Shading shows what the paragraph has; changing only the fill keeps no box.
test('Borders and Shading starts from the paragraph and sends only what changed', async ({
  page,
}) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Plain');
  const open = async () => {
    await page.getByTestId('paragraph-borders').click();
    await page.locator('[data-border="dialog"]').click();
    return page.getByTestId('paragraph-borders-dialog');
  };
  let dialog = await open();
  // No border yet: None.
  await expect(dialog.getByTestId('pb-setting-none')).toBeChecked();
  await dialog.getByTestId('pb-tab-shading').click();
  await pickColor(dialog, 'pb-fill', 'FFFF00');
  await dialog.getByTestId('paragraph-borders-ok').click();
  dialog = await open();
  await expect(dialog.getByTestId('pb-setting-none')).toBeChecked();
  await dialog.getByTestId('pb-tab-shading').click();
  await expect(dialog.getByTestId('pb-fill')).toHaveAttribute('data-value', 'FFFF00');
  // A double box is shown as such next time.
  await dialog.getByTestId('pb-tab-borders').click();
  await dialog.getByTestId('pb-setting-box').check();
  await dialog.getByTestId('pb-style-double').click();
  await dialog.getByTestId('paragraph-borders-ok').click();
  dialog = await open();
  await expect(dialog.getByTestId('pb-setting-box')).toBeChecked();
  await expect(dialog.getByTestId('pb-style')).toHaveAttribute('data-value', 'double');
});

// Home › Font › Underline ▾: underline styles.
test('Underline styles menu applies a double underline and removes it', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Underlined');
  await page.keyboard.press('Control+a');
  const underline = page.locator('[data-command="format.underline"]').first();
  await expect(underline).toHaveAttribute('aria-pressed', 'false');
  await page.getByTestId('underline-styles').first().click();
  await expect(page.locator('[data-underline]')).toHaveCount(10);
  await page.locator('[data-underline="double"]').click();
  await expect(underline).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('underline-styles').first().click();
  await page.locator('[data-underline="none"]').click();
  await expect(underline).toHaveAttribute('aria-pressed', 'false');
});

// Home › Font › Text Effects and Typography: presets and single effects redraw the text.
test('Text effects menu applies a preset and clears it', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Shiny words');
  await page.keyboard.press('Control+a');
  const canvas = page.locator('canvas').first();
  const plain = await canvas.screenshot();
  await page.getByTestId('text-effects').click();
  await page.locator('[data-choice="look-blueGoldGlow"]').click();
  await expect.poll(async () => (await canvas.screenshot()).equals(plain)).toBe(false);
  await page.getByTestId('text-effects').click();
  await page.locator('[data-part="ligatures"]').click();
  await page.locator('[data-choice="ligatures-all"]').click();
  await page.getByTestId('text-effects').click();
  await page.locator('[data-choice="clear-all"]').click();
  await expect(page.locator('[role="menu"]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

// References › Table of Contents › Add Text: a level applies the heading style.
test('Add text puts the paragraph in the table of contents', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Chapter one');
  await page.getByRole('tab', { name: 'References', exact: true }).click();
  await page.getByTestId('references.addText-menu').click();
  await expect(page.locator('[data-command^="references.addText."]')).toHaveCount(4);
  await page.locator('[data-command="references.addText.1"]').click();
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(page.locator('[data-style-id="Heading1"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});

// Design › Document Formatting › Style set: Title / Heading looks per set, one undo step.
test('Design style set restyles headings', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.insertText('Chapter');
  const size = page.getByTestId('font-size');
  // Heading 1 of a new document: 16 pt.
  await expect(size).toHaveValue('16');
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  await page.getByTestId('document-style-sets').click();
  await expect(page.locator('[role="menu"] [data-document-style-set]')).toHaveCount(7);
  // Capitals: Heading 1 at 14 pt.
  await page.locator('[role="menu"] [data-document-style-set="capital"]').click();
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(size).toHaveValue('14');
  // One undo step takes the set back.
  await page.locator('[data-command="edit.undo"]').first().click();
  await expect(size).toHaveValue('16');
});

// Help tab: the command search box and the keyboard shortcuts.
test('Help tab opens the command search and the shortcuts', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Help', exact: true }).click();
  await page.locator('[data-command="help.search"]').first().click();
  await expect(page.getByTestId('command-search-input')).toBeFocused();
  await page.keyboard.press('Escape');
  await page.getByRole('tab', { name: 'Help', exact: true }).click();
  await page.locator('[data-command="options.shortcuts"]').first().click();
  await expect(page.getByTestId('shortcuts-dialog')).toBeVisible();
});

// Mailings › Greeting Line / Address Block: merge fields composed from the source's columns.
test('Mailings greeting line and address block insert merge fields', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="mailings.selectRecipients"]').first().click();
  await (
    await chooser
  ).setFiles({
    name: 'people.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('FirstName,LastName,Address,City\nAlice,Ng,1 Main St,Hue\n'),
  });
  await page.locator('[data-command="mailings.greetingLine"]').first().click();
  const dialog = page.getByTestId('merge-block-dialog');
  await expect(dialog.getByTestId('merge-block-preview')).toHaveText('Dear «FirstName»,');
  await dialog.getByTestId('merge-block-ok').click();
  await expect(dialog).toHaveCount(0);
  await page.locator('[data-command="mailings.addressBlock"]').first().click();
  await expect(dialog.getByTestId('merge-block-preview')).toHaveText(
    '«FirstName» «LastName»\n«Address»\n«City»',
  );
  await dialog.getByTestId('merge-block-ok').click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(page.locator('[data-command="edit.undo"]').first()).toHaveAttribute(
    'aria-disabled',
    'false',
  );
});

// Mailings › Find Recipient: previews the next record whose values match.
test('Mailings find recipient previews the matching record', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="mailings.selectRecipients"]').first().click();
  await (
    await chooser
  ).setFiles({
    name: 'people.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('Name,City\nAlice,Hue\nBob,Hanoi\nCarol,Hanoi\n'),
  });
  await page.locator('[data-command="mailings.preview"]').first().click();
  await page.locator('[data-command="mailings.findRecipient"]').first().click();
  const dialog = page.getByTestId('find-recipient-dialog');
  await dialog.getByTestId('find-recipient-text').fill('hanoi');
  await dialog.getByTestId('find-recipient-next').click();
  await expect(page.getByTestId('merge-record')).toHaveValue('2');
  await dialog.getByTestId('find-recipient-next').click();
  await expect(page.getByTestId('merge-record')).toHaveValue('3');
  await dialog.getByTestId('find-recipient-text').fill('nobody');
  await dialog.getByTestId('find-recipient-next').click();
  await expect(dialog.getByTestId('find-recipient-missing')).toBeVisible();
});

// Home › Paragraph › Sort: the Sort Text dialog sorts numbers, descending.
test('Sort Text dialog sorts paragraphs by number, descending', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  for (const n of ['9', '100', '25']) {
    await page.keyboard.insertText(n);
    await page.keyboard.press('Enter');
  }
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Control+a');
  await page.locator('[data-command="format.sort"]').first().click();
  const dialog = page.getByTestId('sort-text-dialog');
  await dialog.getByTestId('sort-text-type').selectOption('number');
  await dialog.getByTestId('sort-text-descending').check();
  await dialog.getByTestId('sort-text-ok').click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const text = page.getByTestId('reader-text').locator('p');
  await expect(text).toHaveText(['100', '25', '9']);
});

// Home › Editing › Go To (Ctrl+G): page by number, headings by Next / Previous.
test('Go To moves the caret to a page and between headings', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.insertText('First');
  await page.keyboard.press('Enter');
  await page.keyboard.insertText('Body');
  await page.keyboard.press('Control+Enter');
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.insertText('Second');
  await page.keyboard.press('Control+Home');
  const dialog = page.getByTestId('go-to-dialog');
  // Page 2 by number, then the heading before the caret.
  await page.keyboard.press('Control+g');
  await dialog.getByTestId('go-to-input').fill('2');
  await dialog.getByTestId('go-to-next').click();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await page.keyboard.insertText('X');
  await page.keyboard.press('Control+g');
  await dialog.getByTestId('go-to-kind').selectOption('heading');
  await dialog.getByTestId('go-to-previous').click();
  await dialog.getByTestId('go-to-input').fill('9');
  await dialog.getByTestId('go-to-next').click();
  await expect(dialog.getByTestId('go-to-missing')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await page.keyboard.insertText('Y');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const text = page.getByTestId('reader-text');
  await expect(text).toContainText('YFirst');
  await expect(text).toContainText('XSecond');
});

// References › Footnotes › Next Footnote: the caret goes to the next note reference.
test('Next footnote moves the caret to the reference mark', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('One');
  await page.keyboard.press('Control+Alt+f');
  await page.keyboard.insertText('Note');
  // Back to the body text, then to its start.
  await page.mouse.move(683, 400);
  await page.mouse.wheel(0, -5000);
  await expect
    .poll(async () => (await page.locator('canvas').first().boundingBox())?.y ?? 0)
    .toBeGreaterThan(200);
  const box = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + 100);
  await page.keyboard.press('Control+Home');
  await page.getByRole('tab', { name: 'References', exact: true }).click();
  await page.getByTestId('references.nextFootnote-menu').click();
  await page.locator('[data-command="references.note.nextFootnote"]').click();
  await page.keyboard.insertText('Z');
  // No footnote before the first one.
  await page.getByTestId('references.nextFootnote-menu').click();
  await page.locator('[data-command="references.note.previousFootnote"]').click();
  await expect(page.getByTestId('status-info')).toHaveText('No more notes that way.');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  await expect(page.getByTestId('reader-text')).toContainText('OneZ');
});

// Home › Font › Underline ▾ › Underline Color: colours the line, underlining plain text.
test('Underline color underlines the selection in a colour', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Coloured line');
  await page.keyboard.press('Control+a');
  await page.getByTestId('underline-styles').click();
  await page.getByTestId('underline-color-palette').locator('[data-color="FF0000"]').click();
  await expect(page.locator('[data-command="format.underline"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});

// File › Save a Copy: a new file named "… - Copy"; the open document keeps its name.
test('Save a copy downloads a copy and keeps the document', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Draft');
  await page.getByTestId('file-tab').click();
  const download = page.waitForEvent('download');
  await page.locator('[data-section="saveCopy"]').click();
  expect((await download).suggestedFilename()).toBe('New document - Copy.docx');
  await expect(page.getByTestId('status-info')).toHaveText(/^Copy saved as /);
  // Still the unsaved original.
  await expect(page.getByText('Not saved')).toBeVisible();
});

// The Paragraph dialog shows what the paragraph has: Heading 1 keeps with next, level 1.
test('Paragraph dialog shows the heading outline level and keep with next', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.insertText('Title');
  await page.locator('[data-command="format.paragraphDialog"]').first().click();
  const dialog = page.getByTestId('paragraph-dialog');
  await expect(dialog.getByTestId('para-outline')).toHaveValue('1');
  await dialog.getByTestId('para-tab-breaks').click();
  await expect(dialog.getByTestId('para-keepNext')).toBeChecked();
  await expect(dialog.getByTestId('para-pageBreakBefore')).not.toBeChecked();
  // Mirror indents names the indents inside / outside.
  await dialog.getByTestId('para-tab-indents').click();
  await dialog.getByTestId('para-mirrorIndents').check();
  await expect(dialog.getByText('Inside:', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  // Body text: no outline level.
  await page.keyboard.press('Enter');
  await page.locator('[data-command="format.paragraphDialog"]').first().click();
  await expect(dialog.getByTestId('para-outline')).toHaveValue('10');
});

// Paragraph › Tabs…: set a right tab with a dot leader; it is there when reopened.
test('Tabs dialog sets a tab stop on the paragraph', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Chapter');
  await page.locator('[data-command="format.paragraphDialog"]').first().click();
  await page.getByTestId('paragraph-tabs').click();
  const dialog = page.getByTestId('tabs-dialog');
  await dialog.getByTestId('tabs-position').fill('2');
  await dialog.getByTestId('tabs-align').selectOption('right');
  await dialog.getByTestId('tabs-leader').selectOption('dot');
  await dialog.getByTestId('tabs-set').click();
  await expect(dialog.locator('[data-tab-pos="2880"]')).toHaveText(/Right/);
  await dialog.getByTestId('tabs-ok').click();
  await expect(dialog).toHaveCount(0);
  await page.locator('[data-command="format.paragraphDialog"]').first().click();
  await page.getByTestId('paragraph-tabs').click();
  await expect(dialog.locator('[data-tab-pos="2880"]')).toBeVisible();
  // Clear all removes it.
  await dialog.getByTestId('tabs-clear-all').click();
  await dialog.getByTestId('tabs-position').fill('');
  await dialog.getByTestId('tabs-ok').click();
  await page.locator('[data-command="format.paragraphDialog"]').first().click();
  await page.getByTestId('paragraph-tabs').click();
  await expect(dialog.locator('[data-tab-pos]')).toHaveCount(0);
});

// File › Share › Send a copy / Send as PDF: the share sheet, else a saved file to attach.
test('Send a copy shares the document, or saves it to attach', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem('blueoffice.language', 'en-US');
    const w = window as unknown as { shared: string[] };
    w.shared = [];
    Object.defineProperty(navigator, 'canShare', { value: () => true, configurable: true });
    Object.defineProperty(navigator, 'share', {
      configurable: true,
      value: async (data: { files: File[] }) => {
        w.shared.push(...data.files.map((f) => `${f.name} ${f.type} ${f.size > 0}`));
      },
    });
  });
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Report');
  await page.getByTestId('file-tab').click();
  await page.locator('[data-section="share"]').click();
  await page.locator('[data-command="file.sendPdf"]').click();
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { shared: string[] }).shared))
    .toEqual(['New document.pdf application/pdf true']);
  // Without a share sheet the file is saved to be attached.
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'canShare', { value: undefined, configurable: true });
  });
  await page.getByTestId('file-tab').click();
  await page.locator('[data-section="share"]').click();
  const download = page.waitForEvent('download');
  await page.locator('[data-command="file.sendCopy"]').click();
  expect((await download).suggestedFilename()).toBe('New document.docx');
  await expect(page.getByTestId('status-info')).toHaveText(/attach it to the new email/);
});

// Table Design: quick table styles and their style options restyle the table.
test('Table styles and style options restyle the table', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  await page.keyboard.insertText('A');
  await page.getByRole('tab', { name: 'Table Design', exact: true }).click();
  const canvas = page.locator('canvas').first();
  // The caret is hidden (not masked): a mask would move with it.
  await page.addStyleTag({ content: STILL });
  const shot = () => canvas.screenshot();
  const before = await shot();
  await page.getByTestId('table-styles').click();
  await expect(page.locator('[data-table-look]')).toHaveCount(64);
  await expect(page.locator('[data-table-look]').first()).toHaveAttribute(
    'data-table-look',
    'grid',
  );
  await page.locator('[data-table-look="gridBlue"]').click();
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  const blue = await shot();
  // Banded rows off: the table is drawn again.
  await page.locator('[data-look-option="bandedRows"]').uncheck();
  await expect.poll(async () => (await shot()).equals(blue)).toBe(false);
});

// Table Design › Borders: the pen (style, weight, colour) draws the chosen border preset.
test('Table border pen draws the border presets', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  await page.keyboard.insertText('A');
  await page.getByRole('tab', { name: 'Table Design', exact: true }).click();
  // Lines drawn in their style and weight, the one in use on the button.
  await page.getByTestId('table-pen-style').click();
  await expect(page.getByTestId('table-pen-style-panel').locator('svg')).toHaveCount(7);
  await page.getByRole('menuitemradio', { name: 'Double', exact: true }).click();
  await expect(page.getByTestId('table-pen-style')).toHaveAccessibleName('Line style: Double');
  await page.getByTestId('table-pen-size').click();
  await page.getByTestId('table-pen-size-panel').locator('[data-choice="12"]').click();
  await page.getByTestId('table-pen-color').click();
  await page.getByTestId('table-pen-color-panel').locator('[data-color="C00000"]').click();
  const canvas = page.locator('canvas').first();
  // The caret is hidden (not masked): a mask would move with it.
  await page.addStyleTag({ content: STILL });
  const shot = () => canvas.screenshot();
  const before = await shot();
  await page.getByTestId('table.bordersMenu-menu').click();
  await expect(page.locator('[role="dialog"] [data-command^="table.borders."]')).toHaveCount(12);
  await page.locator('[data-command="table.borders.outside"]').click();
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  await page.screenshot({ path: 'test-results/table-pen.png' });
});

// Insert › Screenshot: a frame of the picked surface goes in as a picture.
test('Screenshot inserts a picture of the picked screen', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem('blueoffice.language', 'en-US');
    // The share picker answers with a red 320 × 200 surface.
    navigator.mediaDevices.getDisplayMedia = async () => {
      const c = document.createElement('canvas');
      c.width = 320;
      c.height = 200;
      const ctx = c.getContext('2d')!;
      const paint = () => {
        ctx.fillStyle = '#c00000';
        ctx.fillRect(0, 0, 320, 200);
        requestAnimationFrame(paint);
      };
      paint();
      return c.captureStream(30);
    };
  });
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const canvas = page.locator('canvas').first();
  // The caret is hidden (not masked): a mask would move with it.
  await page.addStyleTag({ content: STILL });
  const shot = () => canvas.screenshot();
  const before = await shot();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await runDocCommand(page, 'insert.screenshot');
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  // Screen Clipping: drag over a part; the dialog closes with the part inserted.
  const after = await shot();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await runDocCommand(page, 'insert.screenClipping');
  const area = page.getByTestId('screen-clip-area');
  await expect(area.locator('img')).toBeVisible();
  const box = (await area.boundingBox())!;
  await page.mouse.move(box.x + 10, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 4 });
  await page.mouse.up();
  await expect(page.getByTestId('screen-clip-rect')).toBeVisible();
  await page.getByTestId('screen-clip-insert').click();
  await expect(page.getByTestId('screen-clip-dialog')).toHaveCount(0);
  await expect.poll(async () => (await shot()).equals(after)).toBe(false);
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(page.locator('[data-command="edit.undo"]').first()).toHaveAttribute(
    'aria-disabled',
    'false',
  );
});

// Home ends with Editing: Find ▾, Replace, Select ▾; proofing and speech are on Review.
test('Find and Select open the menus of word processors', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Helo world');
  const last = page.locator('[role="tabpanel"][data-state="active"] > [data-group]').last();
  await expect(last).toHaveAttribute('data-group', 'editing');
  const menu = async (id: string, command: string) => {
    await page.getByTestId(`${id}-menu`).click();
    await page.getByTestId(`${id}-menu-panel`).locator(`[data-command="${command}"]`).click();
  };
  // Find: the results in the navigation pane.
  await page.locator('[data-command="edit.find"]').click();
  await expect(page.getByTestId('nav-search')).toBeFocused();
  await page.keyboard.insertText('world');
  await expect(page.getByTestId('nav-result')).toHaveCount(1);
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Delete');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('nav-search')).toBeHidden();
  await page.keyboard.press('Control+f');
  await expect(page.getByTestId('nav-search')).toBeFocused();
  await menu('edit.find', 'edit.advancedFind');
  await page.getByTestId('find-more').click();
  await expect(page.getByTestId('find-wildcards')).toBeVisible();
  await page.getByTestId('find-query').press('Escape');
  await menu('edit.find', 'edit.goTo');
  await expect(page.getByRole('dialog', { name: 'Go To' })).toBeVisible();
  await page.keyboard.press('Escape');
  await menu('edit.selectMenu', 'layout.selectionPane');
  await expect(page.getByTestId('doc-selection-pane')).toBeVisible();
  await menu('edit.selectMenu', 'edit.selectAll');
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('doc-a11y-mirror')).not.toContainText('Helo');
});

// Insert › Object › Text from File: a text file's content at the caret.
test('Text from file inserts the file content', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Start ');
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await (await docCommand(page, 'insert.textFromFile')).click();
  await (
    await chooser
  ).setFiles({
    name: 'notes.html',
    mimeType: 'text/html',
    buffer: Buffer.from('<p>From <b>file</b></p><script>alert(1)</script>'),
  });
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const text = page.getByTestId('reader-text');
  await expect(text).toContainText('From file');
  await expect(text).not.toContainText('alert');
});

// References › Captions › Update Table and Index › Update Index refresh the fields.
test('Update table of figures and update index refresh the fields', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'References', exact: true }).click();
  const button = (id: string) => page.locator(`[data-command="${id}"]`).first();
  // Nothing to update, no notes to show: grey, as in word processors.
  for (const id of ['references.updateFigures', 'references.updateIndex', 'references.notes']) {
    await expect(button(id)).toHaveAttribute('aria-disabled', 'true');
  }
  await runDocCommand(page, 'references.insertIndex');
  await page.getByTestId('index-ok').click();
  // The caret stays in the new index, or one step before its end.
  await page.keyboard.press('ArrowLeft');
  await expect(button('references.updateIndex')).toHaveAttribute('aria-disabled', 'false');
  await expect(button('references.updateFigures')).toHaveAttribute('aria-disabled', 'true');
  await button('references.updateIndex').click();
  await expect(page.getByTestId('status-info')).toHaveText(/updated/i);
});

// File › Options › Display: view toggles as checkboxes that follow the ribbon state.
test('Options display toggles follow the view commands', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByTestId('file-tab').click();
  await page.locator('[data-testid="backstage"] [data-section="options"]').click();
  const marks = page.locator(
    '[data-testid="backstage-display"] [data-option="view.formattingMarks"]',
  );
  await expect(marks).not.toBeChecked();
  await marks.check();
  await expect(marks).toBeChecked();
  await page.getByTestId('backstage-back').click();
  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await expect(page.locator('[data-command="view.formattingMarks"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});

// Mailings › Match Fields: the chosen columns make up the address block.
test('Mailings match fields changes the address block', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="mailings.selectRecipients"]').first().click();
  await (
    await chooser
  ).setFiles({
    name: 'people.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('Ten,Ho,DiaChi\nAn,Nguyen,1 Le Loi\n'),
  });
  await page.locator('[data-command="mailings.matchFields"]').first().click();
  const match = page.getByTestId('match-fields-dialog');
  await match.locator('[data-match-part="first"]').selectOption('Ten');
  await match.locator('[data-match-part="last"]').selectOption('Ho');
  await match.locator('[data-match-part="address1"]').selectOption('DiaChi');
  await match.getByTestId('match-fields-ok').click();
  await expect(match).toHaveCount(0);
  await page.locator('[data-command="mailings.addressBlock"]').first().click();
  const dialog = page.getByTestId('merge-block-dialog');
  await expect(dialog.getByTestId('merge-block-preview')).toHaveText('«Ten» «Ho»\n«DiaChi»');
});

// Mailings › Step-by-step merge wizard: a pane walking through the merge.
test('Mail merge wizard walks through the steps', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  await runDocCommand(page, 'mailings.wizard');
  const wizard = page.getByTestId('merge-wizard');
  await expect(wizard).toHaveAttribute('data-step', 'type');
  await wizard.getByTestId('merge-wizard-next').click();
  await expect(wizard).toHaveAttribute('data-step', 'recipients');
  await expect(wizard.getByTestId('merge-wizard-next')).toBeDisabled();
  const chooser = page.waitForEvent('filechooser');
  await wizard.locator('[data-wizard-command="mailings.selectRecipients"]').click();
  await (
    await chooser
  ).setFiles({
    name: 'people.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('FirstName,City\nAlice,Hue\nBinh,Hanoi\n'),
  });
  await expect(wizard.getByTestId('merge-wizard-status')).toContainText('2 recipients');
  await wizard.getByTestId('merge-wizard-next').click();
  await expect(wizard).toHaveAttribute('data-step', 'write');
  await wizard.locator('[data-wizard-command="mailings.greetingLine"]').click();
  await page.getByTestId('merge-block-ok').click();
  await wizard.getByTestId('merge-wizard-next').click();
  await expect(wizard).toHaveAttribute('data-step', 'preview');
  await expect(wizard.getByTestId('merge-wizard-status')).toHaveText('Recipient 1 of 2');
  await wizard.locator('[data-wizard-command="mailings.nextRecord"]').click();
  await expect(wizard.getByTestId('merge-wizard-status')).toHaveText('Recipient 2 of 2');
  await wizard.getByTestId('merge-wizard-next').click();
  await expect(wizard).toHaveAttribute('data-step', 'complete');
  await expect(wizard.locator('[data-wizard-command="mailings.finishDocument"]')).toBeEnabled();
});

// File › Info › Recover unsaved documents: the autosaved copy opens as a new document.
test('Recover unsaved documents opens the autosaved copy', async ({ page, context }) => {
  test.setTimeout(90_000);
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const recover = async () => {
    await page.getByTestId('file-tab').click();
    await page.locator('[data-testid="backstage"] [data-section="info"]').click();
    await page.getByTestId('info-manage').click();
    await page.locator('[data-testid="backstage"] [data-command="file.recoverUnsaved"]').click();
  };
  await recover();
  await expect(page.getByTestId('status-info')).toHaveText('No unsaved documents to recover.');
  await page.keyboard.insertText('Draft kept by autosave');
  // Autosave runs every 15 s.
  await expect(page.getByTestId('status-info')).toHaveText(/^Autosaved/, { timeout: 30_000 });
  // The open document is changed: the copy gets a window of its own.
  const opened = context.waitForEvent('page');
  await recover();
  const other = await opened;
  await expect(other.getByTestId('doc-name')).toContainText('Recovered', { timeout: 60_000 });
  await expect(page.getByTestId('doc-name')).not.toContainText('Recovered');
});

// File › Options › Save: AutoRecover off stops the autosave.
test('Options save turns autosave off', async ({ page }) => {
  test.setTimeout(90_000);
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByTestId('file-tab').click();
  await page.locator('[data-testid="backstage"] [data-section="options"]').click();
  const on = page.getByTestId('backstage-autosave');
  await expect(on).toBeChecked();
  await page.getByTestId('backstage-autosave-minutes').fill('3');
  await on.uncheck();
  await expect(page.getByTestId('backstage-autosave-minutes')).toBeDisabled();
  await page.getByTestId('backstage-back').click();
  await page.keyboard.insertText('Not autosaved');
  await page.waitForTimeout(17_000);
  await expect(page.getByTestId('status-info').filter({ hasText: /^Autosaved/ })).toHaveCount(0);
  expect(await page.evaluate(() => localStorage.getItem('bluedoc.autosave.pref'))).toBe(
    '{"on":false,"minutes":3}',
  );
});

// Insert › Table › Quick Tables and Home › Borders › Horizontal Line.
test('Quick tables and horizontal line insert content', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const canvas = page.locator('canvas').first();
  // The caret is hidden (not masked): a mask would move with it.
  await page.addStyleTag({ content: STILL });
  const shot = () => canvas.screenshot();
  const before = await shot();
  await page.getByTestId('paragraph-borders').click();
  await page.locator('[data-border="horizontalLine"]').click();
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.table-menu').click();
  await page.getByTestId('quick-tables').click();
  await page.locator('[data-quick-table="list"]').click();
  // The table tools appear with the caret in the new table.
  await expect(page.getByRole('tab', { name: 'Table Design', exact: true })).toBeVisible();
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  await expect(page.getByTestId('reader-text')).toContainText('Magazines');
});

// Every tab: no control shows an untranslated i18n key.
test('No ribbon control shows a raw translation key', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1920, height: 1000 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const tabs = page.getByRole('tablist').first().getByRole('tab');
  const count = await tabs.count();
  for (let i = 0; i < count; i++) {
    await tabs.nth(i).click();
    const raw = await page
      .getByRole('tabpanel')
      .locator('button, [role="button"], label, span')
      .evaluateAll((els) =>
        els
          .map((e) => (e.getAttribute('aria-label') ?? '') + ' ' + (e.textContent ?? ''))
          .filter((x) => /\b(commands|ribbon|backstage)\.[a-zA-Z]+\.[a-zA-Z]/.test(x)),
      );
    expect(raw, await tabs.nth(i).innerText()).toEqual([]);
  }
});

// Finish & Merge › Send email messages without a mail service: .eml drafts in a zip.
test('Merge to e-mail saves drafts when no mail service is set up', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Hello ');
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="mailings.selectRecipients"]').first().click();
  await (
    await chooser
  ).setFiles({
    name: 'people.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from('Name,Email\nAn,an@example.com\nBinh,binh@example.com\n'),
  });
  await runDocCommand(page, 'mailings.finishEmail');
  const dialog = page.getByTestId('merge-finish');
  await expect(dialog).toContainText('.eml');
  await dialog.getByTestId('merge-mail-to').selectOption('Email');
  await dialog.getByTestId('merge-mail-subject').fill('Thư mời');
  const download = page.waitForEvent('download');
  await dialog.getByTestId('merge-finish-ok').click();
  const file = await download;
  expect(file.suggestedFilename()).toMatch(/emails\.zip$/);
  // Stored entries: the .eml text is readable in the zip as is.
  const zip = (await import('node:fs')).readFileSync((await file.path())!).toString('latin1');
  expect(zip).toContain('001-an@example.com.eml');
  expect(zip).toContain('To: binh@example.com');
  expect(zip).toContain('Subject: =?UTF-8?B?');
  await expect(dialog.getByTestId('merge-done')).toHaveText('2 messages saved as drafts');
});

// Help › Show training: lessons whose steps run their commands.
test('Show training lessons run their commands', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Help', exact: true }).click();
  await page.locator('[data-command="help.training"]').first().click();
  const pane = page.getByTestId('training-pane');
  await expect(pane.locator('[data-training-command]')).toHaveCount(4);
  await pane.getByRole('button', { name: 'Long documents' }).click();
  await pane.locator('[data-training-command="edit.goTo"]').click();
  await expect(page.getByTestId('go-to-dialog')).toBeVisible();
});

// Table Design › Border Painter: cells moved into get the pen's borders; Esc stops it.
test('Border painter paints the cells it reaches', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  await page.getByRole('tab', { name: 'Table Design', exact: true }).click();
  // A thick red pen shows where it paints.
  await page.getByTestId('table-pen-size').click();
  await page.getByTestId('table-pen-size-panel').locator('[data-choice="12"]').click();
  // The caret is hidden (not masked): a mask would move with it.
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  const painter = page.locator('[data-command="table.borderPainter"]').first();
  // The pen chosen is put to use at once.
  await expect(painter).toHaveAttribute('aria-pressed', 'true');
  const before = await shot();
  await page.keyboard.press('Tab');
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  await page.keyboard.press('Escape');
  await expect(painter).toHaveAttribute('aria-pressed', 'false');
  // Off: moving to the next cell changes nothing on the page.
  await page.waitForTimeout(300);
  const still = await shot();
  await page.keyboard.press('Tab');
  await page.waitForTimeout(500);
  expect((await shot()).equals(still)).toBe(true);

  // A click on a line draws that line only, and the sampler takes the pen of a line clicked.
  // The line is where the text of the next row begins.
  const caret = page.getByTestId('caret');
  const first = (await caret.boundingBox())!;
  await page.keyboard.press('ArrowDown');
  await expect.poll(async () => (await caret.boundingBox())!.y).toBeGreaterThan(first.y);
  const at = { x: first.x + 40, y: (await caret.boundingBox())!.y - 1 };
  await page.getByTestId('table-pen-size').click();
  await page.getByTestId('table-pen-size-panel').locator('[data-choice="24"]').click();
  await page.mouse.click(at.x, at.y);
  await expect.poll(async () => (await shot()).equals(still)).toBe(false);
  await page.getByTestId('table-pen-size').click();
  await page.getByTestId('table-pen-size-panel').locator('[data-choice="4"]').click();
  await page.locator('[data-menu="table.borderStyles"]').first().click();
  await page.getByRole('menuitem', { name: 'Border Sampler' }).click();
  await page.mouse.click(at.x, at.y);
  await expect(page.getByTestId('table-pen-size')).toHaveAccessibleName(/3 pt/);
  await expect(painter).toHaveAttribute('aria-pressed', 'true');
});

// Borders and Shading › Page Border: the section's page borders from the same dialog; the
// paragraph tabs keep their settings when the person comes back to them.
test('Borders and shading has a page border tab', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Page with a border');
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const before = await canvas.screenshot();
  await page.getByTestId('paragraph-borders').click();
  await page.locator('[data-border="dialog"]').click();
  await page.getByTestId('pb-style-double').click();
  await page.getByTestId('pb-tab-page').click();
  const pageDialog = page.getByTestId('page-borders-dialog');
  await expect(pageDialog).toBeVisible();
  await expect(pageDialog.getByRole('heading')).toHaveText('Borders and Shading');
  await pageDialog.getByTestId('pb-tab-borders').click();
  await expect(page.getByTestId('pb-style')).toHaveAttribute('data-value', 'double');
  await page.getByTestId('pb-tab-page').click();
  await pageDialog.getByTestId('borders-setting-box').check();
  await pageDialog.getByTestId('page-borders-ok').click();
  await expect(pageDialog).toHaveCount(0);
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false);
});

// Design › Set as Default: new blank documents start with the chosen design.
test('Design set as default applies to new documents', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  await page.getByTestId('document-style-sets').click();
  await page.locator('[role="menu"] [data-document-style-set="capital"]').click();
  await page.locator('[data-command="design.setDefault"]').first().click();
  await expect(page.getByTestId('status-info')).toHaveText(
    'New blank documents will use this theme and style set',
  );
  await page.reload();
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.insertText('Chapter');
  // Capitals: Heading 1 at 14 pt (16 pt in the built-in design).
  await expect(page.getByTestId('font-size')).toHaveValue('14');
});

// Design › Set as Default keeps theme fonts picked on their own (Design › Fonts).
test('Design set as default keeps the picked theme fonts', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  await page.getByTestId('design.fonts-menu').click();
  await page.locator('[data-theme-part="sunset"]').click();
  await page.locator('[data-command="design.setDefault"]').first().click();
  await expect(page.getByTestId('status-info')).toHaveText(
    'New blank documents will use this theme and style set',
  );
  await page.reload();
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  // The new document's theme (saved as a .thmx) has the picked fonts.
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  const download = page.waitForEvent('download');
  await runDocCommand(page, 'design.saveThemeFile');
  const file = await (await download).path();
  const theme = zipText(readFileSync(file), /theme\d*\.xml$/);
  expect(theme).toContain('<a:majorFont><a:latin typeface="Arial"');
});

// Mailings › Check for Errors: merge fields the recipient list has no column for.
test('Mailings check for errors lists fields missing from the list', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Mailings', exact: true }).click();
  const pick = async (name: string, csv: string) => {
    const chooser = page.waitForEvent('filechooser');
    await page.locator('[data-command="mailings.selectRecipients"]').first().click();
    await (await chooser).setFiles({ name, mimeType: 'text/csv', buffer: Buffer.from(csv) });
  };
  await pick('people.csv', 'FirstName,City\nAlice,Hue\n');
  await page.locator('[data-command="mailings.greetingLine"]').first().click();
  const block = page.getByTestId('merge-block-dialog');
  await block.getByTestId('merge-block-ok').click();
  await expect(block).toHaveCount(0);
  const check = page.getByTestId('merge-check-dialog');
  await page.locator('[data-command="mailings.checkErrors"]').first().click();
  await expect(check.getByTestId('merge-check-result')).toContainText(
    'No mail merge errors have been found',
  );
  await check.getByRole('button', { name: 'OK' }).click();
  await expect(check).toHaveCount(0);
  // Another list without FirstName: the greeting's field would merge empty.
  await pick('others.csv', 'Name,City\nBob,Hanoi\n');
  await page.locator('[data-command="mailings.checkErrors"]').first().click();
  await expect(check.getByTestId('merge-check-missing')).toHaveText('«FirstName»');
  await check.getByRole('button', { name: 'Match fields' }).click();
  await expect(page.getByTestId('match-fields-dialog')).toBeVisible();
});

// Insert › Text from File with a .docx (made by another word processor): its text comes in.
test('Text from file inserts a docx', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await (await docCommand(page, 'insert.textFromFile')).click();
  await (
    await chooser
  ).setFiles(
    join(
      dirname(fileURLToPath(import.meta.url)),
      '../../corpus/external/doc/ext-styles-01-headings.docx',
    ),
  );
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const text = page.getByTestId('reader-text');
  await expect(text).toContainText('Báo cáo quý');
  await expect(text).toContainText('Đề mục cấp 3');
  await expect(text).toContainText('Trích dẫn nổi bật của báo cáo.');
});

/** Text of the first zip entry whose name matches (stored or deflated). */
function zipText(zip: Buffer, name: RegExp): string {
  for (let i = zip.indexOf(LOCAL_HEADER); i >= 0; i = zip.indexOf(LOCAL_HEADER, i + 4)) {
    const method = zip.readUInt16LE(i + 8);
    const size = zip.readUInt32LE(i + 18);
    const nameLen = zip.readUInt16LE(i + 26);
    const extra = zip.readUInt16LE(i + 28);
    const entry = zip.subarray(i + 30, i + 30 + nameLen).toString();
    if (!name.test(entry)) continue;
    const data = zip.subarray(i + 30 + nameLen + extra, i + 30 + nameLen + extra + size);
    return (method === 8 ? inflateRawSync(data) : data).toString('utf8');
  }
  return '';
}

const LOCAL_HEADER = Buffer.from([0x50, 0x4b, 3, 4]);

/** A zip of stored (uncompressed) entries: enough for a small OpenDocument package. */
function storedZip(entries: [string, string][]): Buffer {
  const locals: Buffer[] = [];
  const central: Buffer[] = [];
  let offset = 0;
  for (const [name, text] of entries) {
    const data = Buffer.from(text, 'utf8');
    const fname = Buffer.from(name, 'utf8');
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(fname.length, 26);
    const dir = Buffer.alloc(46);
    dir.writeUInt32LE(0x02014b50, 0);
    dir.writeUInt16LE(20, 4);
    dir.writeUInt16LE(20, 6);
    dir.writeUInt32LE(crc, 16);
    dir.writeUInt32LE(data.length, 20);
    dir.writeUInt32LE(data.length, 24);
    dir.writeUInt16LE(fname.length, 28);
    dir.writeUInt32LE(offset, 42);
    locals.push(local, fname, data);
    central.push(dir, fname);
    offset += 30 + fname.length + data.length;
  }
  const dirSize = central.reduce((n, b) => n + b.length, 0);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(dirSize, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, ...central, end]);
}

// Insert › Text from File with an .odt (OpenDocument text): its headings and paragraphs come in.
test('Text from file inserts an odt', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  const content = `<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3">
  <office:body><office:text>
    <text:h text:outline-level="1">Kế hoạch quý</text:h>
    <text:p>Đoạn mở đầu của tệp ODF.</text:p>
  </office:text></office:body>
</office:document-content>`;
  const odt = storedZip([
    ['mimetype', 'application/vnd.oasis.opendocument.text'],
    ['content.xml', content],
  ]);
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await (await docCommand(page, 'insert.textFromFile')).click();
  await (
    await chooser
  ).setFiles({
    name: 'plan.odt',
    mimeType: 'application/vnd.oasis.opendocument.text',
    buffer: odt,
  });
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const text = page.getByTestId('reader-text');
  await expect(text).toContainText('Kế hoạch quý');
  await expect(text).toContainText('Đoạn mở đầu của tệp ODF.');
});

// File › Options › Proofing / Advanced: spelling as you type and field codes as checkboxes.
test('Options proofing and advanced toggles change the document view', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByTestId('file-tab').click();
  await page.locator('[data-testid="backstage"] [data-section="options"]').click();
  const spelling = page.locator(
    '[data-testid="backstage-proofing"] [data-option="review.spelling"]',
  );
  await expect(spelling).toBeChecked();
  await spelling.uncheck();
  await expect(spelling).not.toBeChecked();
  const codes = page.locator(
    '[data-testid="backstage-advanced"] [data-option="fields.toggleCodes"]',
  );
  await expect(codes).not.toBeChecked();
  await codes.check();
  await expect(codes).toBeChecked();
  await page.getByTestId('backstage-back').click();
  await page.getByRole('tab', { name: 'Review', exact: true }).click();
  await expect(await docCommand(page, 'review.spelling')).toHaveAttribute('aria-pressed', 'false');
});

// File › Options › Trust Center: how active and external content is handled.
test('Options shows the trust center', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByTestId('file-tab').click();
  await page.locator('[data-testid="backstage"] [data-section="options"]').click();
  const trust = page.getByTestId('backstage-trust');
  await expect(trust.getByRole('heading', { name: 'Trust Center' })).toBeVisible();
  await expect(trust).toContainText('never run');
});

// Insert › Online Video: a poster picture linked to the video address.
test('Online video inserts a poster and a link to the video', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.locator('[data-command="insert.onlineVideo"]').first().click();
  const dialog = page.getByTestId('online-video-dialog');
  const insert = dialog.getByTestId('online-video-insert');
  await dialog.getByTestId('online-video-address').fill('javascript:alert(1)');
  await expect(insert).toBeDisabled();
  await dialog.getByTestId('online-video-address').fill('https://video.example.com/watch/42');
  await dialog.getByTestId('online-video-name').fill('Quarterly review');
  await insert.click();
  await expect(dialog).toHaveCount(0);
  // Under the poster, a line linking to the video: Edit Link shows its address.
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  await expect(page.getByTestId('reader-text')).toContainText('▶ Quarterly review');
  await page.keyboard.press('Escape');
  await page.locator('canvas').first().focus();
  await page.keyboard.press('Shift+Home');
  await page.keyboard.press('Control+K');
  await expect(page.getByTestId('doc-link-address')).toHaveValue(
    'https://video.example.com/watch/42',
  );
});

// Layout / Picture tools › Arrange: wrap, rotate, align and order the selected picture.
test('Arrange menus wrap, rotate and align the picture', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Text before the picture. '.repeat(12));
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('insert.image-menu').click();
  await page.locator('[data-command="insert.image"]').click();
  await (
    await chooser
  ).setFiles(
    join(dirname(fileURLToPath(import.meta.url)), '../../../assets/templates/doc/bao-cao.png'),
  );
  await expect(page.getByRole('tab', { name: 'Picture Format', exact: true })).toBeVisible();
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  const changes = async (group: string, menu: string, entry: string) => {
    const before = await shot();
    await openDocMenu(page, menu, group);
    await page.locator(`[data-command="${entry}"]:visible`).last().click();
    await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  };
  // Picture tools tab carries the Arrange group too.
  await page.getByRole('tab', { name: 'Picture Format', exact: true }).click();
  await changes('pictureArrange', 'picture.wrapMenu', 'picture.wrap.square');
  await changes('pictureArrange', 'picture.alignMenu', 'picture.align.right');
  await changes('pictureArrange', 'picture.rotateMenu', 'picture.rotate.right');
  // The same commands on the Layout tab.
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await changes('arrange', 'picture.wrapMenu', 'picture.wrap.behind');
});

// Remove table of contents, delete all comments.
test('Remove TOC and delete all comments', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.insertText('Chapter one');
  // Table of contents in, then out.
  await page.getByRole('tab', { name: 'References', exact: true }).click();
  await page.keyboard.press('Control+Home');
  await openDocMenu(page, 'references.insertToc', 'toc');
  await page.locator('[data-toc-design="dotted"]').click();
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  const reader = page.getByTestId('reader-text');
  await expect(reader).toContainText(/Chapter one[\s\S]*Chapter one/);
  await page.keyboard.press('Escape');
  await page.getByRole('tab', { name: 'References', exact: true }).click();
  await runDocCommand(page, 'references.removeToc');
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await page.locator('[data-command="view.focusedReader"]').first().click();
  await expect(reader).not.toContainText(/Chapter one[\s\S]*Chapter one/);
  await page.keyboard.press('Escape');
  await page.getByRole('tab', { name: 'References', exact: true }).click();
  await runDocCommand(page, 'references.removeToc');
  await expect(page.getByTestId('status-info')).toHaveText('The document has no table of contents');
  // Two comments, then none.
  await page.getByRole('tab', { name: 'Review', exact: true }).click();
  for (const text of ['First', 'Second']) {
    await page.locator('canvas').first().focus();
    await page.keyboard.press('Control+a');
    await runDocCommand(page, 'review.newComment');
    await page.getByTestId('comment-input').fill(text);
    await page.getByTestId('comment-add').click();
  }
  await expect(page.getByTestId('comment')).toHaveCount(2);
  await runDocCommand(page, 'review.deleteAllComments');
  await expect(page.getByTestId('comment')).toHaveCount(0);
  // Nothing left to delete: the button is off, and so is its menu.
  await expect(await docCommand(page, 'review.deleteComment')).toHaveAttribute(
    'aria-disabled',
    'true',
  );
});

// AutoFormat Now (Ctrl+Alt+K, AutoCorrect dialog): the AutoFormat rules over the document.
test('AutoFormat now applies smart quotes to pasted text', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await (await docCommand(page, 'insert.textFromFile')).click();
  await (
    await chooser
  ).setFiles({
    name: 'notes.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('He said "hello" to me.'),
  });
  const reader = page.getByTestId('reader-text');
  const readerText = async () => {
    await page.getByRole('tab', { name: 'View', exact: true }).click();
    await page.locator('[data-command="view.focusedReader"]').first().click();
    const text = await reader.textContent();
    await page.keyboard.press('Escape');
    await expect(reader).toHaveCount(0);
    return text ?? '';
  };
  expect(await readerText()).toContain('"hello"');
  await page.locator('canvas').first().focus();
  await page.keyboard.press('Control+Alt+K');
  await expect.poll(readerText).toContain('“hello”');
});

// Font dialog › Set As Default: the selection's size becomes the document default.
test('Font set as default changes the document default size', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Body text');
  await page.keyboard.press('Control+a');
  const size = page.getByTestId('font-size');
  // The ribbon follows the document a little later: the box is empty until then.
  await expect(size).not.toHaveValue('');
  const before = await size.inputValue();
  await size.fill('20');
  await size.press('Enter');
  await expect(size).toHaveValue('20');
  await page.locator('canvas').first().focus();
  // Clearing the character formatting falls back to the default size.
  await page.keyboard.press('Control+Space');
  await expect(size).toHaveValue(before);
  await page.keyboard.press('Control+z');
  await expect(size).toHaveValue('20');
  await page.keyboard.press('Control+d');
  await page.getByTestId('font-effects-set-default').click();
  await expect(page.getByTestId('status-info')).toHaveText(
    'The font and size are now the defaults of this document',
  );
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Control+Space');
  await expect(size).toHaveValue('20');
});

// Block (column) selection: Ctrl+Shift+F8 + arrows, or Alt+drag; Delete removes the block.
test('Block selection from the keyboard and with Alt+drag', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  const caret = page.getByTestId('caret');
  await expect(caret).toBeVisible();
  // The start of the text.
  const home = (await caret.boundingBox())!;
  const lines = async () => {
    await page.getByRole('tab', { name: 'View', exact: true }).click();
    await page.locator('[data-command="view.focusedReader"]').first().click();
    const text = (await page.getByTestId('reader-text').innerText()).trim();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('reader-text')).toHaveCount(0);
    await page.locator('canvas').first().focus();
    return text.split(/\n+/).map((l) => l.trim());
  };
  const type = async () => {
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Delete');
    for (const [i, l] of ['123456', '234567', '345678'].entries()) {
      if (i) await page.keyboard.press('Enter');
      await page.keyboard.insertText(l);
    }
    await page.keyboard.press('Control+Home');
    await page.keyboard.press('ArrowRight');
  };
  // Keyboard: from after the first digit, two characters right and two lines down.
  await type();
  await page.keyboard.press('Control+Shift+F8');
  for (const k of ['ArrowRight', 'ArrowRight', 'ArrowDown', 'ArrowDown'])
    await page.keyboard.press(k);
  await page.keyboard.press('Delete');
  expect(await lines()).toEqual(['1456', '2567', '3678']);
  // Mouse: Alt+drag over the same rectangle.
  await type();
  // Keys are applied one after the other, after `press` returns: with all the text there, the
  // caret is one digit into the first line; later two lines down and two digits further.
  const box = async () => (await caret.boundingBox())!;
  await expect
    .poll(() => page.getByTestId('doc-a11y-mirror').locator('[data-p]').allTextContents())
    .toEqual(['123456', '234567', '345678']);
  await expect
    .poll(async () => {
      const b = await box();
      return Math.abs(b.y - home.y) < 1 && b.x > home.x + 2;
    })
    .toBe(true);
  const from = await box();
  const digit = from.x - home.x;
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect.poll(async () => (await box()).x).toBeGreaterThan(from.x + 1.5 * digit);
  const to = await box();
  expect(to.y).toBeGreaterThan(from.y + from.height);
  await page.keyboard.down('Alt');
  await page.mouse.move(from.x + 1, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x + 1, to.y + to.height / 2, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await page.keyboard.press('Delete');
  expect(await lines()).toEqual(['1456', '2567', '3678']);
});

// Drag-and-drop of selected text: press in the selection, release elsewhere (one undo step).
test('Dragging the selection moves the text', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  const caret = page.getByTestId('caret');
  await expect(caret).toBeVisible();
  await page.keyboard.insertText('one two three');
  const text = async () => {
    await page.getByRole('tab', { name: 'View', exact: true }).click();
    await page.locator('[data-command="view.focusedReader"]').first().click();
    const t = (await page.getByTestId('reader-text').innerText()).trim();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('reader-text')).toHaveCount(0);
    await page.locator('canvas').first().focus();
    return t;
  };
  const end = (await caret.boundingBox())!;
  await page.keyboard.press('Home');
  await expect.poll(async () => (await caret.boundingBox())!.x).toBeLessThan(end.x - 20);
  const start = (await caret.boundingBox())!;
  await page.keyboard.press('Control+Shift+ArrowRight');
  await expect(page.getByTestId('status-words')).toHaveText(/^1\D+3/);
  const y = start.y + start.height / 2;
  await page.mouse.move(start.x + 6, y);
  await page.mouse.down();
  await page.mouse.move(end.x + 1, y, { steps: 6 });
  await page.mouse.up();
  // Spaces adjusted as in smart cut and paste.
  await expect.poll(text).toBe('two three one');
  await page.keyboard.press('Control+z');
  await expect.poll(text).toBe('one two three');
});

/** Screen point of (`x`, `y`) points on the first page (read now: the view may scroll). */
async function pagePoint(page: Page, x: number, y: number) {
  const box = (await page.locator('canvas').first().boundingBox())!;
  const k = box.width / 595.3; // A4 page width in points
  return { x: box.x + x * k, y: box.y + y * k, k };
}

/** Mouse drag from (`x`, `y`) page points by (`dx`, `dy`) points. */
async function pageDrag(page: Page, x: number, y: number, dx: number, dy: number) {
  const from = await pagePoint(page, x, y);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + dx * from.k, from.y + dy * from.k, { steps: 6 });
  await page.mouse.up();
}

// Insert › Shapes and Text Box: after picking one, a click on the page draws it at the
// default size and a drag gives its frame (Esc cancels); typing fills the text box.
test('Shapes and text box are drawn on the page', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Before the shapes.');
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  const insertTab = page.getByRole('tab', { name: 'Insert', exact: true });
  await insertTab.click();
  const p00 = await pagePoint(page, 300, 300);
  await page.mouse.click(p00.x, p00.y);
  await page.waitForTimeout(400);
  let before = await shot();
  // Esc after picking: nothing is drawn.
  await page.getByTestId('shapes-menu').click();
  await expect(page.locator('[data-shape-preset]')).toHaveCount(156);
  await page.locator('[data-shape-preset="star5"]').click();
  await page.keyboard.press('Escape');
  const p0 = await pagePoint(page, 300, 300);
  await page.mouse.click(p0.x, p0.y);
  await page.waitForTimeout(400);
  expect((await shot()).equals(before)).toBe(true);
  await insertTab.click();
  await page.getByTestId('shapes-menu').click();
  await page.locator('[data-shape-preset="star5"]').click();
  const p1 = await pagePoint(page, 300, 200);
  await page.mouse.click(p1.x, p1.y);
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  // A text box drawn by dragging takes the typed text.
  await insertTab.click();
  await page.getByTestId('insert.textBox-menu').click();
  await page.locator('[data-textbox="draw"]').click();
  before = await shot();
  await pageDrag(page, 100, 320, 220, 60);
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  // (The reading view shows the body text only: the typed text shows on the page.)
  await page.waitForTimeout(300);
  before = await shot();
  await page.keyboard.insertText('Inside the box');
  await expect.poll(async () => (await shot()).equals(before)).toBe(false);
});

// Shape Format: fill, outline weight and change shape of the shape just drawn.
test('Shape format fills, outlines and changes the shape', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('shapes-menu').click();
  await page.locator('[data-shape-preset="rect"]').click();
  const at = await pagePoint(page, 150, 150);
  await page.mouse.click(at.x, at.y);
  const tab = page.getByRole('tab', { name: 'Shape Format', exact: true });
  await expect(tab).toBeVisible();
  await tab.click();
  const changes = async (act: () => Promise<void>) => {
    const before = await shot();
    await act();
    await expect.poll(async () => (await shot()).equals(before)).toBe(false);
  };
  await changes(async () => {
    await page.getByTestId('shape.fill-menu').click();
    await page.locator('[data-color="C00000"]').first().click();
  });
  await changes(async () => {
    await page.getByTestId('shape.outline-menu').click();
    await page.locator('[data-part="weight"]').click();
    await page.locator('[data-choice="weight:6"]').click();
  });
  await changes(async () => {
    await page.getByTestId('shape.change-menu').click();
    await page.locator('[data-shape-preset="ellipse"]').click();
  });
  // A style, its two parts one undo step.
  await changes(() => page.locator('[data-testid^="shape-styles-strip-"]').nth(1).click());
  await changes(() => page.keyboard.press('Control+z'));
  // Position, order and size act on a shape too.
  await changes(async () => {
    await openDocMenu(page, 'picture.positionMenu', 'shapeArrange');
    await page.locator('[data-place="br"]').click();
  });
});

// A shape drawn by dragging moves when its body is dragged and resizes from its
// bottom-right corner.
test('Dragging a shape moves and resizes it', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('shapes-menu').click();
  await page.locator('[data-shape-preset="rect"]').click();
  const empty = await shot();
  // Drawn as 96 × 72 pt at (100, 80) pt on the page.
  await pageDrag(page, 100, 80, 96, 72);
  await expect.poll(async () => (await shot()).equals(empty)).toBe(false);
  await page.waitForTimeout(500);
  const start = await shot();
  await pageDrag(page, 100 + 48, 80 + 36, 120, 60);
  await expect.poll(async () => (await shot()).equals(start)).toBe(false);
  await page.waitForTimeout(500);
  const moved = await shot();
  // Now at (220, 140): its bottom-right corner is at (316, 212).
  await pageDrag(page, 316, 212, 60, 40);
  await expect.poll(async () => (await shot()).equals(moved)).toBe(false);
  await page.keyboard.press('Control+z');
  await expect.poll(async () => (await shot()).equals(moved)).toBe(true);
});

// Insert › WordArt: styled text in a box without fill or outline, one undo step; typing
// replaces the selected placeholder.
test('WordArt inserts styled text that typing replaces', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  const empty = await shot();
  const insert = async () => {
    await page.getByRole('tab', { name: 'Insert', exact: true }).click();
    await page.getByTestId('wordart-menu').click();
    await expect(page.locator('[data-wordart]')).toHaveCount(15);
    await page.locator('[data-wordart="glowGold"]').click();
    await expect.poll(async () => (await shot()).equals(empty)).toBe(false);
  };
  await insert();
  // Out of the box (Esc): one undo takes the whole WordArt away (nothing left to undo).
  await page.keyboard.press('Escape');
  const qat = page.getByRole('toolbar', { name: 'Quick access' });
  await expect(qat.getByRole('button', { name: 'Undo', exact: true })).toBeEnabled();
  await page.keyboard.press('Control+z');
  await expect(qat.getByRole('button', { name: 'Undo', exact: true })).toBeDisabled();
  await expect(qat.getByRole('button', { name: 'Redo', exact: true })).toBeEnabled();
  await insert();
  await page.waitForTimeout(300);
  const placeholder = await shot();
  await page.keyboard.insertText('Big');
  await expect.poll(async () => (await shot()).equals(placeholder)).toBe(false);
});

// Insert › Text Box › built-in boxes: placeholder text selected for typing, one undo step.
test('Built-in text boxes insert with placeholder text', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.addStyleTag({ content: STILL });
  const canvas = page.locator('canvas').first();
  const shot = () => canvas.screenshot();
  const empty = await shot();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.textBox-menu').click();
  await expect(page.locator('[data-textbox]')).toHaveCount(5);
  await page.locator('[data-textbox="banner"]').click();
  await expect.poll(async () => (await shot()).equals(empty)).toBe(false);
  await page.waitForTimeout(300);
  const placeholder = await shot();
  await page.keyboard.insertText('Spring sale');
  await expect.poll(async () => (await shot()).equals(placeholder)).toBe(false);
  // One undo step for the whole box (Esc leaves its text first).
  await page.keyboard.press('Escape');
  const qat = page.getByRole('toolbar', { name: 'Quick access' });
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await expect(qat.getByRole('button', { name: 'Undo', exact: true })).toBeDisabled();
});

// Insert › Table › Draw Table: a box drawn on the page makes a one-cell table, a vertical
// line in it splits the cell; the pencil stays on until Esc; each stroke is one undo step.
test('Draw table makes a table and splits its cell', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1366, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.addStyleTag({ content: STILL });
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await (await docCommand(page, 'table.draw')).click();
  // A 216 × 40 pt box from the start of the text area (85, 72) pt.
  await pageDrag(page, 86, 74, 216, 40);
  await expect(page.getByRole('tab', { name: 'Table Design', exact: true })).toBeVisible();
  const canvas = page.locator('canvas').first();
  // The status bar lies over the canvas: masked so only the page is compared.
  const mask = [page.getByTestId('status-bar')];
  const shot = () => canvas.screenshot({ mask });
  const oneCell = await shot();
  // A vertical line in the middle of the cell: two columns.
  await pageDrag(page, 190, 78, 0, 30);
  await expect.poll(async () => (await shot()).equals(oneCell)).toBe(false);
  await page.keyboard.press('Escape');
  const qat = page.getByRole('toolbar', { name: 'Quick access' });
  await page.keyboard.press('Control+z');
  await expect.poll(async () => (await shot()).equals(oneCell)).toBe(true);
  await page.keyboard.press('Control+z');
  await expect(qat.getByRole('button', { name: 'Undo', exact: true })).toBeDisabled();
});

// Rows of a ribbon menu are as low as in desktop menus, not as tall as a large button, and never
// under the 24 px target size (WCAG 2.5.8).
test('ribbon menu rows are one line high', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.locator('[data-testid="ribbon"] [role="tab"][data-tab="review"]').click();
  await openDocMenu(page, 'review.compareMenu', 'compare');
  const row = page
    .getByTestId('review.compareMenu-menu-panel')
    .locator('[data-command="review.combine"]');
  const height = (await row.boundingBox())?.height ?? 0;
  expect(height).toBeGreaterThanOrEqual(24);
  expect(height).toBeLessThanOrEqual(34);
});

// Shape Format › Arrange › Group: the objects picked with Ctrl+click in the Selection pane.
test('Shapes picked in the Selection pane are grouped and ungrouped', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  for (const [shape, x] of [
    ['rect', 120],
    ['ellipse', 300],
  ] as const) {
    await page.getByRole('tab', { name: 'Insert', exact: true }).click();
    await page.getByTestId('shapes-menu').click();
    await page.locator(`[data-shape-preset="${shape}"]`).click();
    const at = await pagePoint(page, x, 150);
    await page.mouse.click(at.x, at.y);
    // The first shape opens its tab; for the next one the tab is already there.
    if (shape === 'rect')
      await expect(page.getByRole('tab', { name: 'Shape Format', exact: true })).toHaveAttribute(
        'aria-selected',
        'true',
      );
  }
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await runDocCommand(page, 'layout.selectionPane');
  const items = page.getByTestId('selection-item');
  await expect(items).toHaveCount(2);
  await items.nth(0).click();
  const group = page.locator('[role="tabpanel"][data-state="active"]');
  await page.getByRole('tab', { name: 'Shape Format', exact: true }).click();
  await expect(group.getByTestId('arrange.groupMenu-menu')).toHaveAttribute(
    'aria-disabled',
    'true',
  );
  await items.nth(1).click({ modifiers: ['Control'] });
  await openDocMenu(page, 'arrange.groupMenu', 'shapeArrange');
  await page.locator('[data-command="arrange.group"]').click();
  await expect(items).toHaveCount(1);
  await expect(items).toContainText('Group');
  await openDocMenu(page, 'arrange.groupMenu', 'shapeArrange');
  await page.locator('[data-command="arrange.ungroup"]').click();
  await expect(items).toHaveCount(2);
});

// Table Layout: size, alignment and margins of the cells, and selecting a row to delete it.
test('Table Layout sets the row height and the alignment', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await insertDocTable(page);
  await page.keyboard.insertText('A');
  await page.getByRole('tab', { name: 'Table Layout', exact: true }).click();
  const height = page.getByTestId('layout-rowHeight');
  // The measured height of the automatic row arrives a moment later.
  await expect(height).not.toHaveValue('0');
  await height.fill('1');
  await height.press('Enter');
  await expect(height).toHaveValue('1');
  const middle = page.locator('[data-cell-align="CenterCenter"]');
  await middle.click();
  await expect(middle).toHaveAttribute('aria-pressed', 'true');
  await page.getByTestId('table.cellMargins-menu').click();
  const left = page.getByTestId('layout-left');
  await left.fill('0.3');
  await left.press('Enter');
  await expect(left).toHaveValue('0.3');
});

// Header & Footer: to the other story and back, the options, the distance from the edge.
test('Header & Footer tab moves between stories and sets options', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Control+Enter');
  // The new page scrolled into view: back to the top of the first one.
  await expect.poll(async () => (await pagePoint(page, 200, 20)).y).toBeLessThan(150);
  await page.keyboard.press('Control+Home');
  // The caret shows; the margin above it is one more scroll away.
  await page.mouse.move(700, 500);
  await page.mouse.wheel(0, -3000);
  await expect.poll(async () => (await pagePoint(page, 200, 20)).y).toBeGreaterThan(215);
  const at = await pagePoint(page, 200, 20);
  await page.mouse.dblclick(at.x, at.y);
  await page.getByRole('tab', { name: 'Header & Footer', exact: true }).click();
  const kind = page.getByTestId('hf-kind');
  await expect(kind).toContainText('Header');
  await page.locator('[data-command="hf.toFooter"]').click();
  await expect(kind).toContainText('Footer');
  await page.locator('[data-command="hf.toHeader"]').click();
  await expect(kind).toContainText('Header');
  await page.locator('[data-command="hf.differentFirst"]').click();
  await expect(kind).toHaveText('First Page Header');
  await page.locator('[data-command="hf.next"]').click();
  await expect(kind).toHaveText('Header');
  await page.locator('[data-command="hf.previous"]').click();
  await expect(kind).toHaveText('First Page Header');
  const top = page.getByTestId('layout-headerTop');
  await top.fill('0.8');
  await top.press('Enter');
  await expect(top).toHaveValue('0.8');
  await page.locator('[data-command="hf.close"]').click();
  await expect(page.getByTestId('hf-kind')).toHaveCount(0);
});

// Ctrl+click on the page picks a second object; pictures group with shapes.
test('Ctrl+click on the page picks a shape and a picture, and they are grouped', async ({
  page,
}) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('insert.image-menu').click();
  await page.locator('[data-command="insert.image"]').click();
  await (
    await chooser
  ).setFiles({
    name: 'dot.svg',
    mimeType: 'image/svg+xml',
    buffer: Buffer.from(
      '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="#c00"/></svg>',
    ),
  });
  await page.getByRole('tab', { name: 'Picture Format', exact: true }).click();
  await openDocMenu(page, 'picture.positionMenu', 'pictureArrange');
  await page.locator('[data-place="tl"]').click();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('shapes-menu').click();
  await page.locator('[data-shape-preset="rect"]').click();
  const shape = await pagePoint(page, 300, 300);
  await page.mouse.click(shape.x, shape.y);
  await expect(page.getByRole('tab', { name: 'Shape Format', exact: true })).toBeVisible();
  const picture = await pagePoint(page, 110, 100);
  await page.keyboard.down('Control');
  await page.mouse.click(picture.x, picture.y);
  await page.keyboard.up('Control');
  await expect(page.getByTestId('object-frame')).toHaveCount(2);
  await page.getByRole('tab', { name: 'Shape Format', exact: true }).click();
  await openDocMenu(page, 'arrange.groupMenu', 'shapeArrange');
  await page.locator('[data-command="arrange.group"]').click();
  await expect(page.getByTestId('object-frame')).toHaveCount(0);
  await openDocMenu(page, 'arrange.groupMenu', 'shapeArrange');
  await expect(page.locator('[data-command="arrange.ungroup"]')).toHaveAttribute(
    'aria-disabled',
    'false',
  );
});
