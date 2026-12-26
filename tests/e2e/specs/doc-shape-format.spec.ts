import { expect, test, type Page } from '@playwright/test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { inflateRawSync } from 'node:zlib';

/**
 * Shape Format of BlueDoc from the ribbon to the file: the galleries with their live preview, the
 * handles that size and turn, lines, the Layout dialog, undo, .docx, reopening and PDF.
 */

/** `word/document.xml` of a .docx. */
function documentXml(buf: Buffer): string {
  let eocd = buf.length - 22;
  while (eocd >= 0 && buf.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  let at = buf.readUInt32LE(eocd + 16);
  for (let i = 0; i < buf.readUInt16LE(eocd + 10); i++) {
    const nameLen = buf.readUInt16LE(at + 28);
    if (buf.toString('utf8', at + 46, at + 46 + nameLen) === 'word/document.xml') {
      const local = buf.readUInt32LE(at + 42);
      const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
      const data = buf.subarray(start, start + buf.readUInt32LE(at + 20));
      return (buf.readUInt16LE(at + 10) === 8 ? inflateRawSync(data) : data).toString('utf8');
    }
    at += 46 + nameLen + buf.readUInt16LE(at + 30) + buf.readUInt16LE(at + 32);
  }
  throw new Error('no document.xml');
}

async function save(page: Page): Promise<Buffer> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return readFileSync(await (await download).path());
}

const tab = (page: Page, name: string) =>
  page.getByTestId('ribbon').getByRole('tab', { name, exact: true });

async function newDocument(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

/** A drag from (`x`, `y`) by (`dx`, `dy`) on the first page, CSS px. */
async function drag(page: Page, x: number, y: number, dx: number, dy: number) {
  const box = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.move(box.x + x, box.y + y);
  await page.mouse.down();
  await page.mouse.move(box.x + x + dx, box.y + y + dy, { steps: 5 });
  await page.mouse.up();
}

async function draw(page: Page, id: string, box: [number, number, number, number]) {
  await tab(page, 'Insert').click();
  await page.getByTestId('shapes-menu').click();
  await page.locator(`[data-shape-preset="${id}"]`).click();
  await drag(page, ...box);
  await expect(tab(page, 'Shape Format')).toHaveAttribute('aria-selected', 'true');
}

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
  await page.goto('/doc');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open a file' }).click();
  await (
    await chooser
  ).setFiles({
    name: 'shape-format.docx',
    mimeType: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    buffer: file,
  });
  await expect(page.getByTestId('caret')).toBeVisible();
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
  const at = (await knob.boundingBox())!;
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
