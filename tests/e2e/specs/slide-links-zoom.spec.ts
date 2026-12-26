import { expect, test, type Page } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateSync } from 'node:zlib';
import { openPresentation, runSlideCommand } from './slideRibbon';
import { readZip, writeZip } from './zip';

/**
 * SLIDE-ACTION-001 / SLIDE-ZOOM-001 / SLIDE-MASTER-001: links from the context menu and in a
 * table cell, zooms in the presenter view with the audience following, the sections of a
 * summary zoom picked again, themes with pictures imported and saved.
 */

const here = dirname(fileURLToPath(import.meta.url));
const corpus = (n: string) => join(here, '..', '..', 'corpus', 'slide', n);
const temp = (n: string) => join(tmpdir(), `bo-e2e-${Date.now()}-${n}`);

async function openDeck(page: Page, path: string) {
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

async function tab(page: Page, name: string) {
  await page.getByRole('tab', { name, exact: true }).click();
}

async function save(page: Page): Promise<Buffer> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return readFileSync(await (await download).path());
}

const menuItem = (page: Page, name: string) =>
  page
    .getByRole('menuitem', { name: new RegExp(`^${name}`) })
    .or(page.getByRole('menuitemcheckbox', { name: new RegExp(`^${name}`) }));

test('a shape: its link is edited, opened and removed from the context menu', async ({ page }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  await tab(page, 'Chèn');
  await runSlideCommand(page, 'insert.rect');
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.move(o.x + o.width * 0.6, o.y + o.height * 0.65);
  await page.mouse.down();
  await page.mouse.move(o.x + o.width * 0.8, o.y + o.height * 0.85, { steps: 4 });
  await page.mouse.up();
  const box = page.getByTestId('selection-box');
  await expect(box).toHaveCount(1);
  const at = async () => {
    const b = (await box.boundingBox())!;
    await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2, { button: 'right' });
  };
  await at();
  await expect(menuItem(page, 'Mở liên kết')).toHaveCount(0);
  await expect(menuItem(page, 'Bỏ liên kết')).toHaveCount(0);
  await menuItem(page, 'Liên kết').click();
  await page.getByTestId('link-url').fill('https://example.vn/tin');
  await page.getByTestId('link-ok').click();
  await expect(page.getByTestId('link-url')).toHaveCount(0);

  // On a link: opening asks first, and "no" opens nothing.
  await at();
  await menuItem(page, 'Mở liên kết').click();
  await expect(page.getByTestId('show-link-url')).toHaveText('https://example.vn/tin');
  await page.getByTestId('show-link-cancel').click();
  await expect(page.getByTestId('show-link-ask')).toHaveCount(0);

  await at();
  await menuItem(page, 'Bỏ liên kết').click();
  await at();
  await expect(menuItem(page, 'Mở liên kết')).toHaveCount(0);
});

test('text in a table cell takes a link that works in the show and is saved', async ({ page }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  await tab(page, 'Chèn');
  await page.locator('[data-command="insert.table"]').first().click();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.locator('textarea:focus')).toBeVisible();
  await page.keyboard.type('Trang ba');
  const word = (await page.getByTestId('slide-text-editor').boundingBox())!;
  await page.keyboard.press('Shift+Home');
  await page.keyboard.press('Control+k');
  await expect(page.getByTestId('link-scope')).toContainText('Trang ba');
  await page.getByTestId('link-url').fill('https://example.vn/bang');
  await page.getByTestId('link-ok').click();
  await expect(page.getByTestId('link-url')).toHaveCount(0);

  // The right click puts the caret in the link: the menu is about it, no text selected.
  await page.mouse.dblclick(word.x + 40, word.y + 14);
  await expect(page.getByTestId('slide-text-editor')).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await page.mouse.click(word.x + 40, word.y + 14, { button: 'right' });
  await menuItem(page, 'Sửa liên kết').click();
  await expect(page.getByTestId('link-url')).toHaveValue('https://example.vn/bang');
  await page.getByTestId('link-cancel').click();

  const xml = readZip(await save(page))
    .get('ppt/slides/slide1.xml')!
    .toString('utf8');
  expect(xml).toMatch(/<a:tc>.*<a:hlinkClick [^>]*r:id="[^"]+".*Trang ba/s);

  await page.keyboard.press('Shift+F5');
  await page.locator('[data-testid^="show-link-"][data-action="url"]').first().click();
  await expect(page.getByTestId('show-link-url')).toHaveText('https://example.vn/bang');
  await page.getByTestId('show-link-cancel').click();
});

test('a zoom clicked in the presenter view plays on the audience screen too', async ({
  page,
  context,
}) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-zoom-summary.pptx'));
  await tab(page, 'Trình chiếu');
  const opened = context.waitForEvent('page');
  await page.locator('[data-command="show.audience"]').first().click();
  const audience = (await opened).getByTestId('show-stage');
  const stage = page.getByTestId('show-stage').first();
  await expect(audience).toHaveAttribute('data-slide', '0', { timeout: 30_000 });
  const zooms = page.locator('[data-testid^="show-link-"][data-action="zoom"]');
  for (let i = 0; i < 5 && (await zooms.count()) === 0; i++)
    await page.keyboard.press('ArrowRight');
  const home = (await stage.getAttribute('data-slide'))!;
  await zooms.last().click();
  await expect(stage).not.toHaveAttribute('data-slide', home);
  const target = (await stage.getAttribute('data-slide'))!;
  await expect(audience).toHaveAttribute('data-slide', target);
  // After the section, both are back at the summary.
  for (let i = 0; i < 20 && (await stage.getAttribute('data-slide')) !== home; i++) {
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(150);
  }
  await expect(stage).toHaveAttribute('data-slide', home);
  await expect(audience).toHaveAttribute('data-slide', home);
});

test('the sections of a summary zoom are picked again', async ({ page }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  await tab(page, 'Chèn');
  await runSlideCommand(page, 'insert.zoom.summary');
  await page.getByTestId('zoom-pick-1').check();
  await page.getByTestId('zoom-pick-2').check();
  await page.getByTestId('zoom-insert').click();
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 2 / 4');
  await tab(page, 'Thu phóng');
  await page.locator('[data-command="zoom.sections"]').first().click();
  const picks = page.locator('[data-testid^="zoom-pick-"]');
  // Every section but the zoom's own, those shown now picked.
  await expect(picks).toHaveCount(3);
  await expect(page.getByTestId('zoom-pick-0')).not.toBeChecked();
  await expect(page.getByTestId('zoom-pick-2')).toBeChecked();
  await expect(page.getByTestId('zoom-pick-3')).toBeChecked();
  await page.getByTestId('zoom-pick-0').check();
  await page.getByTestId('zoom-pick-2').uncheck();
  await page.getByTestId('zoom-insert').click();
  await expect(page.getByTestId('zoom-dialog')).toHaveCount(0);

  await page.keyboard.press('Shift+F5');
  const zooms = page.locator('[data-testid^="show-link-"][data-action="zoom"]');
  await expect(zooms).toHaveCount(2);
  await zooms.first().click();
  await expect(page.getByTestId('show-stage')).toHaveAttribute('data-slide', '0');
});

/** A PNG of one colour. */
function png(size: number, rgb: [number, number, number]): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc32(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(size, 0);
  head.writeUInt32BE(size, 4);
  head.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(size * 3, Buffer.from(rgb))]);
  return Buffer.concat([
    Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'),
    chunk('IHDR', head),
    chunk('IDAT', deflateSync(Buffer.concat(Array<Buffer>(size).fill(row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';

/** The deck with a theme whose third background fill, used by the master, is `picture`. */
function pictureTheme(picture: Buffer): Buffer {
  const pkg = readZip(readFileSync(corpus('slide-rec-narration.pptx')));
  const edit = (name: string, f: (xml: string) => string) =>
    pkg.set(name, Buffer.from(f(pkg.get(name)!.toString('utf8')), 'utf8'));
  edit('ppt/theme/theme1.xml', (x) =>
    x.replace(
      /(<a:bgFillStyleLst>.*?)<a:gradFill.*(<\/a:bgFillStyleLst>)/s,
      `$1<a:blipFill><a:blip xmlns:r="${REL}" r:embed="rId5"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>$2`,
    ),
  );
  edit('ppt/slideMasters/slideMaster1.xml', (x) =>
    x.replace('<p:bgRef idx="1001">', '<p:bgRef idx="1003">'),
  );
  edit('[Content_Types].xml', (x) =>
    x.includes('Extension="png"')
      ? x
      : x.replace(/<Override /, '<Default Extension="png" ContentType="image/png"/><Override '),
  );
  pkg.set('ppt/media/backdrop.png', picture);
  pkg.set(
    'ppt/theme/_rels/theme1.xml.rels',
    Buffer.from(
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="${REL}/image" Target="../media/backdrop.png"/></Relationships>`,
    ),
  );
  return writeZip(pkg);
}

test('a theme with a picture is imported from a file, and saved in a theme file', async ({
  page,
}) => {
  const picture = png(16, [10, 120, 60]);
  const source = temp('theme.pptx');
  writeFileSync(source, pictureTheme(picture));
  const holds = (file: Buffer) =>
    [...readZip(file)].filter(([n, d]) => n.includes('/media/') && d.equals(picture)).length;
  /** The colour near the top left corner of the slide as drawn. */
  const corner = async () => {
    const o = (await page.getByTestId('slide-overlay').boundingBox())!;
    const shot = await page.screenshot({ clip: { x: o.x + 6, y: o.y + 6, width: 4, height: 4 } });
    return page.evaluate(async (b64) => {
      const img = await createImageBitmap(
        await (await fetch(`data:image/png;base64,${b64}`)).blob(),
      );
      const c = new OffscreenCanvas(4, 4).getContext('2d')!;
      c.drawImage(img, 0, 0);
      return [...c.getImageData(1, 1, 1, 1).data.slice(0, 3)];
    }, shot.toString('base64'));
  };
  const importTheme = async (path: string) => {
    await tab(page, 'Thiết kế');
    const chooser = page.waitForEvent('filechooser');
    await page.getByTestId('design.themes-gallery').click();
    await page.locator('[data-command="design.themeFile"]').click();
    await (await chooser).setFiles(path);
  };

  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  expect(await corner()).not.toEqual([10, 120, 60]);
  await importTheme(source);
  await expect.poll(corner).toEqual([10, 120, 60]);
  expect(holds(await save(page))).toBe(1);

  // File › Save As › theme: the picture is in the .thmx, which brings it to another deck.
  const download = page.waitForEvent('download');
  await runSlideCommand(page, 'design.saveThemeFile');
  const thmx = readFileSync(await (await download).path());
  expect(holds(thmx)).toBe(1);
  const copy = temp('saved.thmx');
  writeFileSync(copy, thmx);

  await page.reload();
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  await importTheme(copy);
  await expect(page.getByTestId('status-modified')).toBeVisible();
  expect(holds(await save(page))).toBe(1);
});
