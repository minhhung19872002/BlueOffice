import { test, expect, type Page } from '../test';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync, inflateRawSync } from 'node:zlib';
import { openPresentation } from './slideRibbon';

// Picture Format, Chart Design and Format of BlueSlide: every group works on the selected
// object, is undone in one step and is saved.

const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');
test.use({ viewport: { width: 1600, height: 900 } });

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]:visible`).first();
const menu = (page: Page, id: string) => page.getByTestId(`${id}-menu`).first().click();

/** A 32 × 24 RGB PNG, blue left and orange right. */
function png(): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    let c = 0xffffffff;
    for (const b of body) {
      c ^= b;
      for (let i = 0; i < 8; i++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
    }
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE((c ^ 0xffffffff) >>> 0);
    return Buffer.concat([len, body, crc]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(32, 0);
  head.writeUInt32BE(24, 4);
  head.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.from([
    0,
    ...Array.from({ length: 32 }, (_, x) => (x < 16 ? [20, 60, 200] : [240, 150, 40])).flat(),
  ]);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', head),
    chunk('IDAT', deflateSync(Buffer.concat(Array.from({ length: 24 }, () => row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** Text of the zip entries whose name matches. */
function parts(zip: Buffer, name: RegExp): string {
  let out = '';
  let eocd = zip.length - 22;
  while (zip.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  let p = zip.readUInt32LE(eocd + 16);
  for (let i = zip.readUInt16LE(eocd + 10); i > 0; i--) {
    const [n, x, c] = [28, 30, 32].map((o) => zip.readUInt16LE(p + o)) as [number, number, number];
    const at = zip.readUInt32LE(p + 42);
    if (name.test(zip.toString('utf8', p + 46, p + 46 + n))) {
      const start = at + 30 + zip.readUInt16LE(at + 26) + zip.readUInt16LE(at + 28);
      const data = zip.subarray(start, start + zip.readUInt32LE(p + 20));
      out += (zip.readUInt16LE(p + 10) === 0 ? data : inflateRawSync(data)).toString('utf8');
    }
    p += 46 + n + x + c;
  }
  return out;
}

async function saved(page: Page): Promise<Buffer> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return readFileSync(await (await download).path());
}

async function start(page: Page): Promise<string[]> {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openPresentation(page, deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await page.keyboard.press('Control+m');
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \/ \d+$/);
  await page.getByRole('tab', { name: 'Chèn' }).click();
  return errors;
}

test('Picture Format: styles, border, effects, artistic effects, rotate, size, alt text; saved', async ({
  page,
}) => {
  const errors = await start(page);
  const file = join(mkdtempSync(join(tmpdir(), 'bo-e2e-obj-')), 'picture.png');
  writeFileSync(file, png());
  const chooser = page.waitForEvent('filechooser');
  await cmd(page, 'insert.picture').click();
  await (await chooser).setFiles(file);
  // The tab comes forward with the new picture.
  await expect(page.getByRole('tab', { name: 'Định dạng ảnh' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await page.getByTestId('picture.quickStyles-menu-strip-0').click();
  await menu(page, 'picture.effects');
  await page.keyboard.press('Escape');
  await menu(page, 'picture.artistic');
  const gallery = page.locator('[data-artistic]');
  await expect(gallery).toHaveCount(23);
  // Each choice shows the picture itself.
  await expect(gallery.locator('img')).toHaveCount(23);
  await page.locator('[data-artistic="PencilSketch"]').click();
  await menu(page, 'arrange.rotateMenu');
  await cmd(page, 'arrange.rotate.right').click();
  await cmd(page, 'format.altText').click();
  await page.getByTestId('alt-text').fill('Hai màu');
  await page.getByTestId('alt-text-save').click();
  await expect(page.getByTestId('alt-text-dialog')).toHaveCount(0);

  const xml = parts(await saved(page), /^ppt\/slides\/slide\d+\.xml$/);
  expect(xml).toContain('descr="Hai màu"');
  expect(xml).toContain('rot="5400000"');
  expect(xml).toContain('artisticPencilSketch');
  // The first quick style: a white frame and a shadow.
  expect(xml).toMatch(/<a:ln w="\d+"/);
  expect(xml).toContain('<a:outerShdw');
  // One undo step each: text, turn, effect, style.
  const undo = page.locator('[data-command="qat:edit.undo"]');
  for (let i = 0; i < 4; i++) await undo.click();
  const back = parts(await saved(page), /^ppt\/slides\/slide\d+\.xml$/);
  expect(back).toContain('<p:pic>');
  for (const s of ['Hai màu', 'rot="5400000"', 'artisticPencilSketch', '<a:outerShdw'])
    expect(back).not.toContain(s);
  expect(errors).toEqual([]);
});

test('Chart Design and Format: row and column switched, type, element, size; saved', async ({
  page,
}) => {
  const errors = await start(page);
  await cmd(page, 'insert.chart').click();
  await page.getByTestId('chart-ok').click();
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Thiết kế biểu đồ' }).click();
  const series = async () =>
    (parts(await saved(page), /^ppt\/charts\/chart\d+\.xml$/).match(/<c:ser>/g) ?? []).length;
  const before = await series();
  // The style of a new chart is the first of the gallery; its cells are switched in the data
  // window, what is typed there going along.
  await expect(page.getByTestId('chart.styles-menu-strip-standard')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(cmd(page, 'chart.switchRowColumn')).toBeDisabled();
  await cmd(page, 'chart.edit').click();
  await page.getByTestId('chart-cell-0-0').fill('77');
  await cmd(page, 'chart.switchRowColumn').click();
  await expect.poll(series).not.toBe(before);
  await expect(page.getByTestId('chart-cell-0-0')).toHaveValue('77');
  await cmd(page, 'chart.switchRowColumn').click();
  await expect.poll(series).toBe(before);
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toHaveCount(0);
  await expect(cmd(page, 'chart.switchRowColumn')).toBeDisabled();
  await cmd(page, 'chart.changeType').click();
  await page.getByTestId('chart-group-line').check();
  await page.getByTestId('chart-ok').click();
  await expect(page.getByTestId('chart-dialog')).toHaveCount(0);

  await page.getByRole('tab', { name: 'Định dạng', exact: true }).click();
  await page.getByTestId('chart-element-box').selectOption('legend');
  await cmd(page, 'chart.format').click();
  await expect(page.getByTestId('chart-format-pane')).toBeVisible();
  await expect(page.getByTestId('cf-legend-pos')).toBeVisible();
  // A chart does not turn.
  await expect(page.getByTestId('arrange.rotateMenu-menu').first()).toBeDisabled();
  expect(parts(await saved(page), /^ppt\/charts\/chart\d+\.xml$/)).toContain('<c:lineChart>');
  expect(errors).toEqual([]);
});

test('Edit Data: a row put between others goes into the sheet of the chart; saved', async ({
  page,
}) => {
  const errors = await start(page);
  await cmd(page, 'insert.chart').click();
  await page.getByTestId('chart-ok').click();
  const last = await page.getByTestId('chart-cat-3').inputValue();
  await page.getByTestId('chart-cat-1').click({ button: 'right' });
  const entries = page.getByTestId('chart-grid-menu').getByRole('menuitem');
  await expect(entries).toHaveCount(6);
  await test.info().attach('slide-edit-data-menu', {
    body: await page.screenshot(),
    contentType: 'image/png',
  });
  await entries.first().click();
  await expect(page.getByTestId('chart-cat-4')).toHaveValue(last);
  await expect(page.getByTestId('chart-cat-1')).toHaveValue('');
  await page.getByTestId('chart-cat-1').fill('Giữa');
  await page.getByTestId('chart-cell-1-0').fill('9');
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toHaveCount(0);
  const xml = parts(await saved(page), /^ppt\/charts\/chart\d+\.xml$/);
  expect(xml).toContain('<c:v>Giữa</c:v>');
  expect(xml).toMatch(/\$A\$2:\$A\$6/);
  expect(errors).toEqual([]);
});

test('scatter and combined charts, recent types, and the chart menu; saved', async ({ page }) => {
  const errors = await start(page);
  const chart = async () => parts(await saved(page), /^ppt\/charts\/chart\d+\.xml$/);
  await cmd(page, 'insert.chart').click();
  await page.getByTestId('chart-group-combo').check();
  await page.getByTestId('chart-combo-axis-2').check();
  await page.getByTestId('chart-ok').click();
  await page.getByTestId('chart-data-ok').click();
  const xml = await chart();
  expect(xml).toContain('<c:barChart>');
  expect(xml).toContain('<c:lineChart>');
  expect(xml.match(/<c:valAx>/g)).toHaveLength(2);

  // Its own menu changes the type; the type used last is on the page of recent charts.
  const box = (await page.getByTestId('selection-box').boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, { button: 'right' });
  await expect(page.locator('[role="menu"]')).toContainText('Lưu thành mẫu');
  await page.locator('[role="menu"]').getByText('Đổi loại biểu đồ').click();
  // The last series on a second axis: that is the combination with a name of its own.
  await expect(page.getByTestId('chart-kind')).toHaveAttribute('data-value', 'comboSecondary');
  await page.getByTestId('chart-group-scatter').check();
  await page.getByTestId('chart-kind-scatterLinesMarker').check();
  await page.getByTestId('chart-ok').click();
  await expect.poll(chart).toContain('<c:scatterChart>');
  // The new chart is selected and its Design tab is in front.
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await cmd(page, 'insert.chart').click();
  await page.getByTestId('chart-group-recent').check();
  await expect(page.getByTestId('chart-kind')).toHaveAttribute('data-value', 'scatterLinesMarker');
  await page.keyboard.press('Escape');
  expect(errors).toEqual([]);
});

test('a picture and a chart from the ribbon go into the empty content placeholder', async ({
  page,
}) => {
  const errors = await start(page);
  const file = join(mkdtempSync(join(tmpdir(), 'bo-e2e-fill-')), 'picture.png');
  writeFileSync(file, png());
  const insert = async () => {
    await page.getByRole('tab', { name: 'Chèn' }).click();
    const chooser = page.waitForEvent('filechooser');
    await cmd(page, 'insert.picture').click();
    await (await chooser).setFiles(file);
  };
  const slides = async () => parts(await saved(page), /^ppt\/slides\/slide\d+\.xml$/);
  const pictures = (xml: string) => xml.match(/<p:pic>[\s\S]*?<\/p:pic>/g) ?? [];
  await insert();
  await expect.poll(async () => pictures(await slides()).length).toBe(1);
  expect(pictures(await slides())[0]).toContain('<p:ph');
  // No box is left: the next one lies free.
  await insert();
  await expect.poll(async () => pictures(await slides()).length).toBe(2);
  expect(pictures(await slides()).filter((p) => p.includes('<p:ph'))).toHaveLength(1);
  // Picture and place are one step.
  const undo = page.locator('[data-command="qat:edit.undo"]');
  await undo.click();
  await undo.click();
  expect(pictures(await slides())).toHaveLength(0);

  await page.getByRole('tab', { name: 'Chèn' }).click();
  await cmd(page, 'insert.chart').click();
  await page.getByTestId('chart-ok').click();
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toHaveCount(0);
  const frame = /<p:graphicFrame>[\s\S]*?<\/p:graphicFrame>/;
  await expect.poll(async () => frame.exec(await slides())?.[0] ?? '').toContain('<p:ph');
  const chart = parts(await saved(page), /^ppt\/charts\/chart\d+\.xml$/);
  expect(chart).toContain('<c:gapWidth val="219"/>');
  expect(chart).toContain('<c:title>');
  expect(errors).toEqual([]);
});

test('Select Data and the Format tab of a chart: range, series, fill, outline, reset; saved', async ({
  page,
}) => {
  const errors = await start(page);
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await cmd(page, 'insert.chart').click();
  await page.getByTestId('chart-ok').click();
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toHaveCount(0);
  const chart = async () => parts(await saved(page), /^ppt\/charts\/chart\d+\.xml$/);
  const series = (xml: string) => xml.match(/<c:ser>/g)?.length ?? 0;
  await expect.poll(async () => series(await chart())).toBe(3);

  await page.getByRole('tab', { name: 'Thiết kế biểu đồ' }).click();
  await cmd(page, 'chart.selectData').click();
  const dialog = page.getByTestId('chart-select-data');
  await expect(dialog.getByTestId('chart-data-range')).toHaveValue('=Sheet1!$A$1:$D$5');
  await expect(dialog.getByTestId('chart-data-labels').locator('li')).toHaveCount(4);
  // The list shows the names in the cells, not the references.
  await expect(dialog.getByTestId('chart-data-series').locator('option').first()).toHaveText(
    /^[^=]/,
  );
  await dialog.getByTestId('chart-data-range').fill('=Sheet1!$A$1:$C$4');
  await dialog.getByTestId('chart-data-range').press('Enter');
  await expect(dialog.getByTestId('chart-data-series').locator('option')).toHaveCount(2);
  await dialog.getByTestId('chart-data-ok').click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(async () => series(await chart())).toBe(2);
  // Rows as series; the workbook still has the third column.
  await cmd(page, 'chart.edit').click();
  await cmd(page, 'chart.switchRowColumn').click();
  await expect.poll(async () => series(await chart())).toBe(3);
  await cmd(page, 'chart.refreshData').click();
  await page.getByTestId('chart-data-ok').click();

  await page.getByRole('tab', { name: 'Định dạng', exact: true }).click();
  const before = await chart();
  await page.getByTestId('chart-element-box').selectOption('series.1');
  await page.getByTestId('chart-shape-styles-strip-line:accent3').click();
  await page.getByTestId('chart-shape-styles').click();
  await page.locator('[data-look="fill:accent6"]').click();
  await expect.poll(async () => /<c:ser>[\s\S]*accent6/.test(await chart())).toBe(true);
  await cmd(page, 'chart.reset').click();
  await expect.poll(chart).toBe(before);

  // A chart has sizing handles, but cannot be turned.
  await expect(page.getByTestId('handle-se')).toBeVisible();
  await expect(page.getByTestId('handle-rot')).toHaveCount(0);
  await page.getByTestId('chart-element-box').selectOption('chartArea');
  await page.getByTestId('chart.shapeEffects-menu').click();
  await page.locator('[data-flyout="shadow"]').click();
  await page.getByTestId('flyout-side').locator('[data-tile="45"]').click();
  await expect.poll(chart).toMatch(/<\/c:chart><c:spPr>[\s\S]*outerShdw/);
  await page.getByTestId('chart.textEffects-menu').click();
  await cmd(page, 'chart.textShadow.on').click();
  await expect.poll(chart).toMatch(/<\/c:chart>[\s\S]*<a:defRPr[^>]*>[\s\S]*outerShdw/);
  expect(errors).toEqual([]);
});
