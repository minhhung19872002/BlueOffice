import { expect, test, type Page } from '../test';
import { readFileSync } from 'node:fs';
import { documentXml, draw, newDocument, save, tab } from './docShapes';

/** The right-click menus of BlueDoc: what a shape and a field offer beside the ribbon. */

const cmd = (page: Page, id: string) => page.locator(`[data-menu-command="${id}"]`);

async function shapeMenu(page: Page, x: number, y: number) {
  const c = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.click(c.x + x, c.y + y, { button: 'right' });
  await expect(page.getByTestId('context-menu-shape')).toBeVisible();
}

test('Format Shape: the pane follows the shape and writes what is set', async ({ page }) => {
  await newDocument(page);
  await draw(page, 'rect', [200, 200, 160, 80]);
  await shapeMenu(page, 280, 201);
  await cmd(page, 'shape.formatPane').click();
  const pane = page.getByTestId('format-shape-pane');
  await expect(pane.getByTestId('shape-fill-kind-solid')).toBeChecked();
  const width = pane.getByTestId('shape-line-width');
  await width.fill('6');
  await width.press('Enter');
  await pane.getByTestId('shape-fill-kind-gradient').click();
  await expect(pane.getByTestId('shape-gradient-kind')).toHaveValue('linear');
  await pane.getByTestId('format-shape-tab-effects').click();
  await pane.getByTestId('shape-glow').click();
  await expect(pane.getByTestId('shape-glow')).toBeChecked();
  await expect(pane.getByTestId('shape-glow-size')).toHaveValue('8 pt');
  const xml = documentXml(await save(page));
  for (const part of ['w="76200"', '<a:gradFill', '<a:glow rad="101600"'])
    expect(xml).toContain(part);
});

test('Set as Default Shape, a link on a shape, Save as Picture', async ({ page }) => {
  await newDocument(page);
  await draw(page, 'rect', [200, 200, 160, 80]);
  await shapeMenu(page, 280, 201);
  await cmd(page, 'shape.formatPane').click();
  const kind = page.getByTestId('shape-fill-kind-none');
  await kind.click();
  await expect(kind).toBeChecked();

  await shapeMenu(page, 280, 201);
  await cmd(page, 'shape.setDefault').click();
  await shapeMenu(page, 280, 201);
  await expect(cmd(page, 'insert.removeLink')).toHaveCount(0);
  await cmd(page, 'insert.link').click();
  await expect(page.getByTestId('doc-link-display')).toBeDisabled();
  await page.getByTestId('doc-link-address').fill('https://example.com/');
  await page.getByTestId('doc-link-address').press('Enter');
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await shapeMenu(page, 280, 201);
  await expect(cmd(page, 'insert.removeLink')).toBeVisible();
  const download = page.waitForEvent('download');
  await cmd(page, 'shape.savePicture').click();
  const file = readFileSync(await (await download).path());
  expect(file.length).toBeGreaterThan(100);

  // The next shape has the look that was set.
  await draw(page, 'ellipse', [200, 400, 160, 80]);
  await expect(kind).toBeChecked();
  expect(documentXml(await save(page))).toContain('<a:hlinkClick');
});

test('Edit Field opens the field at the caret and changes its code', async ({ page }) => {
  await newDocument(page);
  await tab(page, 'Insert').click();
  await page.getByTestId('building-blocks').click();
  await page.locator('[data-command="insert.field"]').click();
  await page.getByTestId('field-kind').selectOption('=');
  await page.getByTestId('field-args').fill('21*2');
  await page.getByTestId('field-ok').click();
  await expect(page.getByTestId('field-dialog')).toHaveCount(0);
  await page.keyboard.press('Shift+F10');
  await cmd(page, 'fields.edit').click();
  await expect(page.getByTestId('field-kind')).toHaveValue('=');
  await expect(page.getByTestId('field-args')).toHaveValue('21*2');
  await page.getByTestId('field-format').selectOption('CardText');
  await page.getByTestId('field-ok').click();
  await expect(page.getByTestId('field-dialog')).toHaveCount(0);
  await expect
    .poll(async () => documentXml(await save(page)))
    .toMatch(/21\*2 \\\* CardText[\s\S]*bốn mươi hai/);
});

test('manual hyphenation asks word by word; a list style is defined from the list menu', async ({
  page,
}) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('international representation of understanding '.repeat(12));
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.getByTestId('layout.hyphenationMenu-menu').click();
  await page.locator('[data-command="layout.manualHyphen"]').last().click();
  const dialog = page.getByTestId('manual-hyphen-dialog');
  await expect(dialog.getByTestId('manual-hyphen-word')).toBeVisible();
  await dialog.getByTestId('manual-hyphen-yes').click();
  // Through the whole document.
  await expect(async () => {
    const no = dialog.getByTestId('manual-hyphen-no');
    if (await no.isVisible()) await no.click();
    await expect(dialog.getByRole('status')).toBeVisible({ timeout: 300 });
  }).toPass();
  await dialog.getByTestId('manual-hyphen-close').click();

  await page.getByRole('tab', { name: 'Home', exact: true }).click();
  await page.getByTestId('multilevel-list').click();
  await page.locator('[data-command="format.newListStyle"]').click();
  await expect(page.getByRole('dialog')).toContainText(/list style/i);
});

test('right click on a tracked change, a comment, whole rows and a closed header', async ({
  page,
}) => {
  await newDocument(page);
  await page.keyboard.press('Control+Shift+E');
  await page.keyboard.insertText('added');
  await page.keyboard.press('Shift+F10');
  const change = page.getByTestId('context-menu-revision');
  await expect(change).toBeVisible();
  await expect(cmd(page, 'review.reject')).toBeVisible();
  await cmd(page, 'review.accept').click();
  await page.keyboard.press('Shift+F10');
  await expect(page.getByTestId('context-menu-text')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+Shift+E');

  // A comment is answered and changed from the menu of its text.
  await page.keyboard.press('Shift+Home');
  await page.keyboard.press('Control+Alt+M');
  await page.getByTestId('comment-input').fill('first');
  await page.getByTestId('comment-add').click();
  await page
    .locator('.bo-page')
    .first()
    .click({ position: { x: 300, y: 300 } });
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Shift+F10');
  await cmd(page, 'review.replyComment').click();
  const thread = page.getByTestId('balloon-thread');
  await thread.getByTestId('comment-reply-input').fill('answer');
  await thread.getByTestId('comment-reply-input').press('Control+Enter');
  await expect(thread.getByTestId('comment-reply')).toContainText('answer');
  await thread.getByTestId('comment-edit').click();
  await expect(thread.getByTestId('comment-edit-input')).toHaveValue('first');
  await thread.getByTestId('comment-edit-input').fill('second');
  await thread.getByTestId('comment-edit-input').press('Control+Enter');
  await expect(thread.getByTestId('comment-text').first()).toHaveText('second');
  await page.keyboard.press('Escape');

  // The head of the page: one command, which opens the header.
  const top = (await page.locator('.bo-page').first().boundingBox())!;
  await page.mouse.click(top.x + top.width / 2, top.y + 30, { button: 'right' });
  await expect(page.getByTestId('context-menu-header').getByRole('menuitem')).toHaveCount(1);
  await cmd(page, 'hf.edit').click();
  await page.keyboard.insertText('head');
  await page.keyboard.press('Shift+F10');
  await expect(page.getByTestId('context-menu-text')).toBeVisible();
});

test('Layout: menus with pictures and measures, Columns and Hyphenation', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('One');
  await page.getByRole('tab', { name: 'Layout', exact: true }).click();
  await page.getByTestId('layout.marginsMenu-menu').click();
  const wide = page.locator('[data-command="layout.margins.wide"]').last();
  await expect(wide).toContainText('Left: 2"');
  await expect(wide.locator('svg')).toBeVisible();
  await expect(page.locator('[data-command="layout.margins.last"]')).toHaveCount(0);
  await wide.click();
  await page.getByTestId('layout.marginsMenu-menu').click();
  await expect(wide).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Escape');
  await page.getByTestId('layout.columnsMenu-menu').click();
  await page.locator('[data-command="layout.columns"]').last().click();
  const dialog = page.getByTestId('columns-dialog');
  await expect(dialog.getByTestId('columns-width-0')).toBeVisible();
  // The preview stands beside the table, clear of the presets.
  const right = (await dialog.getByTestId('columns-preset-right').boundingBox())!;
  const preview = (await dialog.getByTestId('columns-preview').boundingBox())!;
  expect(preview.y).toBeGreaterThan(right.y + right.height);
  await dialog.getByTestId('columns-preset-left').check();
  await dialog.getByTestId('columns-ok').click();
  await page.getByTestId('layout.columnsMenu-menu').click();
  await expect(page.locator('[data-command="layout.columns.left"]').last()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await page.keyboard.press('Escape');
  await page.getByTestId('layout.hyphenationMenu-menu').click();
  await page.locator('[data-command="layout.hyphenation.auto"]').last().click();
  await page.getByTestId('layout.hyphenationMenu-menu').click();
  await expect(page.locator('[data-command="layout.hyphenation.auto"]').last()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});
