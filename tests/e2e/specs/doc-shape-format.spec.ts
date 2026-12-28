import { expect, test, type Page } from '../test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { boxOf, documentXml, drag, draw, newDocument, reopen, save, tab } from './docShapes';

/**
 * Shape Format of BlueDoc from the ribbon to the file: the galleries with their live preview, the
 * handles that size and turn, lines, the Layout dialog, undo, .docx, reopening and PDF.
 */

const undo = (page: Page) => page.keyboard.press('Control+z');

test('styles, WordArt and Transform: preview, apply, undo, save, reopen, PDF', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await newDocument(page);
  await draw(page, 'cloud', [200, 200, 260, 140]);
  await page.keyboard.insertText('BlueOffice');

  const preview = page.getByTestId('drawing-live-preview');
  await page.getByTestId('shape.fill-menu').click();
  await page.locator('[data-part="gradient"]').click();
  await page.locator('[data-choice="gradient:dark:3"]').hover();
  await expect(preview).toBeVisible();
  // Only a look: the preview ends with the pointer, and the document has no new step.
  await page.locator('[data-part="gradient"]').hover();
  await expect(preview).toHaveCount(0);
  await page.locator('[data-choice="gradient:dark:3"]').click();

  await page.getByTestId('shape.wordArt-menu').click();
  await page.locator('[data-choice="wordart:goldBrownLine"]').click();
  await page.getByTestId('shape.textEffects-menu').click();
  await page.locator('[data-choice="text-shadow:offsetBottomRight"]').click();
  await page.getByTestId('shape.textEffects-menu').click();
  await page.locator('[data-part="glow"]').click();
  await page.locator('[data-choice="text-glow:3"]').click();
  await page.getByTestId('shape.textEffects-menu').click();
  await page.locator('[data-part="transform"]').click();
  await page.locator('[data-choice="warp:textWave1"]').hover();
  await expect(preview).toBeVisible();
  await page.locator('[data-choice="warp:textWave1"]').click();
  await expect(preview).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);

  const out = process.env.BO_E2E_OUT;
  if (out) {
    mkdirSync(out, { recursive: true });
    await page.getByTestId('shape.textEffects-menu').click();
    await page.locator('[data-part="transform"]').click();
    await page.locator('[data-choice^="warp:"]').nth(8).hover();
    await expect(preview).toBeVisible();
    await page.screenshot({ path: join(out, 'shape-format.png') });
    await page.keyboard.press('Escape');
  }

  const file = await save(page);
  if (out) writeFileSync(join(out, 'shape-format.docx'), file);
  const xml = documentXml(file);
  for (const part of ['prst="cloud"', '<a:gradFill', 'textWave1', 'w14:glow', 'w14:shadow'])
    expect(xml).toContain(part);

  // Transform is one undo step.
  await undo(page);
  expect(documentXml(await save(page))).not.toContain('textWave1');

  // The file opens again with everything.
  await reopen(page, file);
  await page.keyboard.press('Control+Home');
  await page.keyboard.insertText('x');
  const again = documentXml(await save(page));
  for (const part of ['prst="cloud"', '<a:gradFill', 'textWave1', 'w14:glow'])
    expect(again).toContain(part);

  await page.getByTestId('file-tab').click();
  await page.getByRole('button', { name: 'Export', exact: true }).click();
  const download = page.waitForEvent('download');
  await page.locator('[data-testid="backstage"] [data-command="file.exportPdf"]').click();
  const pdf = readFileSync(await (await download).path());
  if (out) writeFileSync(join(out, 'shape-format.pdf'), pdf);
  expect(pdf.subarray(0, 5).toString()).toBe('%PDF-');
  expect(errors).toEqual([]);
});

test('a style strip choice restyles in one step; Change Shape keeps it', async ({ page }) => {
  await newDocument(page);
  await draw(page, 'rect', [200, 200, 160, 100]);
  const plain = documentXml(await save(page));
  await page.getByTestId('shape-styles').click();
  await page.locator('[data-shape-look="raised-C8641B"]').hover();
  await expect(page.getByTestId('drawing-live-preview')).toBeVisible();
  await page.locator('[data-shape-look="raised-C8641B"]').click();
  await expect.poll(async () => documentXml(await save(page))).toContain('<a:outerShdw');
  await page.getByTestId('shape.change-menu').click();
  await page.locator('[data-shape-preset="star5"]').click();
  await expect.poll(async () => documentXml(await save(page))).toContain('prst="star5"');
  await undo(page);
  await undo(page);
  expect(documentXml(await save(page))).toBe(plain);
});

test('the mouse turns and sizes a shape; lines follow the drag with arrow heads', async ({
  page,
}) => {
  await newDocument(page);
  await draw(page, 'rect', [200, 220, 160, 80]);
  const knob = page.getByTestId('object-knob');
  await expect(knob).toBeVisible();
  const at = await boxOf(knob);
  const c = (await page.locator('canvas').first().boundingBox())!;
  // From above the shape to its right side: a quarter turn.
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2);
  await page.mouse.down();
  await page.mouse.move(c.x + 420, c.y + 200, { steps: 4 });
  await page.mouse.move(c.x + 440, c.y + 260, { steps: 4 });
  await page.mouse.up();
  await expect.poll(async () => documentXml(await save(page))).toContain('rot="5400000"');
  // Its right edge is now the lower one: dragged down, the shape gets wider, not higher.
  const size = async () => {
    const m = /<wp:extent cx="(\d+)" cy="(\d+)"/.exec(documentXml(await save(page)))!;
    return [Number(m[1]), Number(m[2])];
  };
  const [w, h] = await size();
  await drag(page, 280, 340, 0, 60);
  await expect.poll(async () => (await size())[0]).toBeGreaterThan(w! * 1.2);
  expect((await size())[1]).toBe(h);
  await undo(page);
  await undo(page);
  expect(documentXml(await save(page))).not.toContain('rot="5400000"');

  // Drawn from right to left: the arrow points left.
  await draw(page, 'lineArrow', [400, 450, -150, 60]);
  const xml = documentXml(await save(page));
  expect(xml).toContain('prst="straightConnector1"');
  expect(xml).toMatch(/<a:xfrm[^>]*flipH="1"/);
  expect(xml).toContain('<a:tailEnd type="triangle"');
  await undo(page);
  expect(documentXml(await save(page))).not.toContain('straightConnector1');
});

test('shapes are grouped, turned back into shapes, and laid out by the dialog', async ({
  page,
}) => {
  await newDocument(page);
  await draw(page, 'rect', [150, 200, 100, 60]);
  await draw(page, 'heart', [320, 200, 80, 80]);
  const c = (await page.locator('canvas').first().boundingBox())!;
  await page.keyboard.down('Control');
  await page.mouse.click(c.x + 200, c.y + 230);
  await page.keyboard.up('Control');
  await page.getByTestId('arrange.groupMenu-menu').click();
  await page.locator('[data-command="arrange.group"]').last().click();
  await expect.poll(async () => documentXml(await save(page))).toContain('<wpg:wgp');
  await page.getByTestId('arrange.groupMenu-menu').click();
  await page.locator('[data-command="arrange.ungroup"]').last().click();
  await expect.poll(async () => documentXml(await save(page))).not.toContain('<wpg:wgp');

  await page.mouse.click(c.x + 200, c.y + 230);
  await tab(page, 'Shape Format').click();
  await page.getByTestId('picture.wrapMenu-menu').click();
  await page.locator('[data-command="picture.wrapOptions"]').click();
  await page.getByTestId('layout-wrap-tight').click();
  await page.getByTestId('layout-side-largest').click();
  await page.getByTestId('layout-tab-position').click();
  await page.getByTestId('layout-x-aligned').click();
  await page.getByTestId('layout-x-align').selectOption('center');
  await page.getByTestId('layout-x-from').selectOption('page');
  await page.getByTestId('layout-locked').click();
  await page.getByTestId('layout-tab-size').click();
  await page.getByTestId('drawing-rotation').fill('30');
  const out = process.env.BO_E2E_OUT;
  if (out) await page.screenshot({ path: join(out, 'layout-dialog.png') });
  await page.getByTestId('picture-position-ok').click();
  await expect.poll(async () => documentXml(await save(page))).toContain('<wp:wrapTight');
  const file = await save(page);
  if (out) writeFileSync(join(out, 'layout.docx'), file);
  const xml = documentXml(file);
  expect(xml).toContain('wrapText="largest"');
  expect(xml).toMatch(
    /<wp:positionH relativeFrom="page"><wp:align>center<\/wp:align><\/wp:positionH>/,
  );
  expect(xml).toContain('locked="1"');
  expect(xml).toContain('rot="1800000"');
  // One undo step for the whole dialog.
  await undo(page);
  const back = documentXml(await save(page));
  expect(back).not.toContain('<wp:wrapTight');
  expect(back).not.toContain('rot="1800000"');
});

test('shapes are aligned to each other, the page and the margins; guides stop a dragged one', async ({
  page,
}) => {
  await newDocument(page);
  await draw(page, 'rect', [150, 200, 100, 60]);
  await draw(page, 'rect', [320, 300, 80, 80]);
  const c = (await page.locator('canvas').first().boundingBox())!;
  const k = c.width / 595.3;
  await page.keyboard.down('Control');
  await page.mouse.click(c.x + 200, c.y + 230);
  await page.keyboard.up('Control');
  const frames = page.getByTestId('object-frame');
  await expect(frames).toHaveCount(2);
  // Read in one go: the frames are drawn anew after each change.
  const lefts = async () =>
    (await frames.evaluateAll((els) => els.map((e) => e.getBoundingClientRect().x)))
      .map((x) => Math.round(x - c.x))
      .sort((a, b) => a - b);
  const align = async (command: string) => {
    await page.getByTestId('picture.alignMenu-menu').click();
    await page.locator(`[data-command="${command}"]`).last().click();
  };
  await page.getByTestId('picture.alignMenu-menu').click();
  // Two objects: each other; equal gaps need a third or the page.
  await expect(
    page.locator('[data-command="picture.distribute.horizontal"]').last(),
  ).toBeDisabled();
  await page.keyboard.press('Escape');
  await align('picture.align.left');
  await expect.poll(lefts).toEqual([150, 150]);
  await align('picture.alignTo.page');
  await align('picture.align.left');
  await expect.poll(lefts).toEqual([0, 0]);
  await undo(page);
  await expect.poll(lefts).toEqual([150, 150]);

  // Both dragged to the margin at once: one frame around them, the guide, and both stop there.
  const both = (1701 / 20) * k;
  await page.mouse.move(c.x + 200, c.y + 240);
  await page.mouse.down();
  await page.mouse.move(c.x + 200 + both - 150 + 3, c.y + 240, { steps: 4 });
  await expect(page.getByTestId('align-guide-x')).toHaveCount(1);
  await page.mouse.up();
  await expect
    .poll(async () => (await lefts()).map((x) => Math.abs(x - both) < 1))
    .toEqual([true, true]);
  await undo(page);
  await expect.poll(lefts).toEqual([150, 150]);

  // One shape dragged near the left margin stops there.
  await page.keyboard.press('Escape');
  await page.mouse.click(c.x + 500, c.y + 700);
  const handles = page.getByTestId('object-handles');
  // Those of the selection before are gone first: the press needs the ones of this shape.
  await expect(handles).toHaveCount(0);
  await page.mouse.click(c.x + 200, c.y + 230);
  await expect(handles).toBeVisible();
  // The left margin of a new document: 1701 twips.
  const margin = (1701 / 20) * k;
  // Away from the click before: a press on the same spot could count as a double click.
  await page.mouse.move(c.x + 220, c.y + 245);
  await page.mouse.down();
  await page.mouse.move(c.x + 220 + margin - 150 + 3, c.y + 265, { steps: 4 });
  await expect(page.getByTestId('align-guide-x')).toHaveCount(1);
  await page.mouse.up();
  await expect
    // No box while the handles are drawn anew: asked again.
    .poll(async () => Math.abs(((await handles.boundingBox())?.x ?? NaN) - c.x - margin))
    .toBeLessThan(1.5);
  await expect(page.getByTestId('align-guide-x')).toHaveCount(0);

  // The click beside the shapes went back to the tab before.
  await tab(page, 'Shape Format').click();
  await align('view.gridSettings');
  const dialog = page.getByTestId('draw-grid-dialog');
  await dialog.getByTestId('draw-grid-show').check();
  await dialog.getByTestId('draw-grid-ok').click();
  await expect(page.locator('.bo-page').first().locator('[style*="linear-gradient"]')).toHaveCount(
    1,
  );
});

test('the right-click menu of a shape orders it and opens its dialogs', async ({ page }) => {
  await newDocument(page);
  await draw(page, 'rect', [200, 200, 160, 80]);
  const c = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.click(c.x + 280, c.y + 201, { button: 'right' });
  const menu = page.getByTestId('context-menu-shape');
  await expect(menu).toBeVisible();
  const cmd = (id: string) => page.locator(`[data-menu-command="${id}"]`);
  await cmd('menu.front').hover();
  await expect(cmd('picture.order.front')).not.toHaveAttribute('aria-disabled', 'true');
  await cmd('menu.wrap').hover();
  await expect(cmd('picture.wrap.square')).toBeVisible();
  // A plain shape is no embedded object.
  await expect(cmd('object.edit')).toHaveCount(0);
  await cmd('picture.altText').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  // Edit Text: the shape without text takes what is typed.
  await page.mouse.click(c.x + 280, c.y + 201, { button: 'right' });
  await cmd('shape.editText').click();
  await expect(menu).toHaveCount(0);
  await page.keyboard.insertText('Inside');
  await expect(page.locator('[data-command="shape.createLink"]').first()).toBeEnabled();
  await expect(page.locator('.bo-caret')).toBeVisible();
});
