import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { copyFileSync, mkdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateRawSync } from 'node:zlib';

// CORE-INK-001 in BlueDoc: the Draw tab (pen with pressure, highlighter, eraser, lasso, ink to
// shape, replay) and Review › Hide Ink, with the mouse, a pen, fingers and the keyboard.
const outDir = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'fidelity', 'output');
const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]:visible`).first();
const layer = (page: Page) => page.locator('.bo-page[data-page="1"]').getByTestId('draw-layer');
type Pt = [number, number];

/** Every entry of a zip package (stored or deflated), from the central directory. */
function unzip(zip: Buffer): Map<string, string> {
  const out = new Map<string, string>();
  let eocd = zip.length - 22;
  while (eocd >= 0 && zip.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  if (eocd < 0) throw new Error('not a zip');
  let p = zip.readUInt32LE(eocd + 16);
  for (let i = 0; i < zip.readUInt16LE(eocd + 10); i++) {
    const nameLen = zip.readUInt16LE(p + 28);
    const local = zip.readUInt32LE(p + 42);
    const start = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28);
    const data = zip.subarray(start, start + zip.readUInt32LE(p + 20));
    const text = (zip.readUInt16LE(p + 10) === 8 ? inflateRawSync(data) : data).toString('utf8');
    out.set(zip.toString('utf8', p + 46, p + 46 + nameLen), text);
    p += 46 + nameLen + zip.readUInt16LE(p + 30) + zip.readUInt16LE(p + 32);
  }
  return out;
}

/** Pixels of the first page close to `hex`: ink the engine has drawn (not the pointer layer). */
const painted = (page: Page, hex: string) =>
  page.locator('.bo-page[data-page="1"] > canvas').evaluate((el, want) => {
    const c = el as HTMLCanvasElement;
    const { data } = c.getContext('2d')!.getImageData(0, 0, c.width, c.height);
    const [r, g, b] = [0, 2, 4].map((i) => parseInt(want.slice(i, i + 2), 16)) as [
      number,
      number,
      number,
    ];
    let n = 0;
    for (let i = 0; i < data.length; i += 4)
      if (
        Math.abs(data[i]! - r) + Math.abs(data[i + 1]! - g) + Math.abs(data[i + 2]! - b) < 40 &&
        data[i + 3]! > 200
      )
        n += 1;
    return n;
  }, hex);

/** Drag the mouse through page points (from the top left corner of the page, in CSS pixels). */
async function drag(page: Page, pts: Pt[]) {
  const box = (await page.locator('.bo-page[data-page="1"]').boundingBox())!;
  const [first, ...rest] = pts;
  await page.mouse.move(box.x + first![0], box.y + first![1]);
  await page.mouse.down();
  for (const [x, y] of rest) await page.mouse.move(box.x + x, box.y + y, { steps: 8 });
  await page.mouse.up();
}

async function newDocument(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Hợp đồng cần ký nháy');
  await page.getByRole('tab', { name: 'Vẽ', exact: true }).click();
  return errors;
}

const RED = 'C8261E';

test('BlueDoc: draws, undoes, saves and reopens ink; picks, moves and erases it', async ({
  page,
}) => {
  const errors = await newDocument(page);
  await cmd(page, 'draw.pen').click();
  await expect(cmd(page, 'draw.pen')).toHaveAttribute('aria-pressed', 'true');
  await cmd(page, 'draw.color.red').click();
  await cmd(page, 'draw.width.bold').click();
  await drag(page, [
    [200, 300],
    [300, 340],
    [400, 300],
  ]);
  await expect.poll(() => painted(page, RED)).toBeGreaterThan(500);
  // The text was left alone, and the stroke is one step.
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Hợp đồng cần ký nháy');
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, RED)).toBe(0);
  await page.keyboard.press('Control+y');
  await expect.poll(() => painted(page, RED)).toBeGreaterThan(500);

  // A pen presses harder: the pressure of each point is kept (Pointer Events).
  const cdp = await page.context().newCDPSession(page);
  const box = (await layer(page).boundingBox())!;
  const pen = (type: string, x: number, force: number) =>
    cdp.send('Input.dispatchMouseEvent', {
      type,
      x: box.x + x,
      y: box.y + 450,
      button: 'left',
      buttons: 1,
      clickCount: 1,
      force,
      pointerType: 'pen',
    } as Parameters<typeof cdp.send<'Input.dispatchMouseEvent'>>[1]);
  await pen('mousePressed', 200, 0.2);
  for (let i = 1; i <= 10; i++) await pen('mouseMoved', 200 + 12 * i, 0.2 + 0.07 * i);
  await pen('mouseReleased', 320, 0);
  await cmd(page, 'draw.highlighter').click();
  await drag(page, [
    [180, 130],
    [330, 130],
  ]);
  await expect(page.getByTestId('draw-live')).toHaveCount(0);

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  mkdirSync(outDir, { recursive: true });
  copyFileSync(saved, join(outDir, 'web-doc-draw.docx'));
  const parts = unzip(readFileSync(saved));
  const inks = [...parts.keys()].filter((k) => k.startsWith('word/ink/'));
  expect(inks).toHaveLength(3);
  expect(parts.get('word/document.xml')!.match(/<w14:contentPart /g)).toHaveLength(3);
  expect(parts.get('[Content_Types].xml')).toContain('application/inkml+xml');
  expect(inks.filter((k) => parts.get(k)!.includes('name="F"'))).toHaveLength(1);

  // Reopened: the same ink.
  const before = await painted(page, RED);
  await page.reload();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở tệp từ máy' }).click();
  await (await chooser).setFiles(saved);
  await expect(page.locator('.bo-page[data-page="1"]')).toHaveAttribute('data-rendered', 'true');
  await expect.poll(async () => Math.abs((await painted(page, RED)) - before)).toBeLessThan(30);

  // The lasso picks the red stroke; it is dragged and then moved with the arrow keys.
  await page.getByRole('tab', { name: 'Vẽ', exact: true }).click();
  await cmd(page, 'draw.lasso').click();
  await drag(page, [
    [180, 280],
    [420, 280],
    [420, 370],
    [180, 370],
  ]);
  await expect(page.getByTestId('draw-picked')).toHaveCount(1);
  await expect(page.getByTestId('status-info')).toContainText('1');
  const frame = async () => (await page.getByTestId('draw-picked').boundingBox())!;
  const at = await frame();
  await drag(page, [
    [300, 330],
    [340, 380],
  ]);
  await expect.poll(async () => Math.round((await frame()).x - at.x)).toBe(40);
  await expect.poll(async () => Math.round((await frame()).y - at.y)).toBe(50);
  await page.keyboard.press('ArrowDown');
  await expect.poll(async () => (await frame()).y - at.y).toBeGreaterThan(58);

  // The eraser takes the middle out of it: two pieces of one object; then both pieces.
  await page.getByTestId('draw.eraserStroke-menu').click();
  await cmd(page, 'draw.eraserPoint').click();
  const full = await painted(page, RED);
  await drag(page, [
    [340, 380],
    [340, 420],
  ]);
  await expect.poll(() => painted(page, RED)).toBeLessThan(full - 40);
  await cmd(page, 'draw.eraserStroke').click();
  await drag(page, [
    [250, 330],
    [250, 420],
  ]);
  await drag(page, [
    [430, 330],
    [430, 420],
  ]);
  await expect.poll(() => painted(page, RED)).toBeLessThan(full / 2);
  await page.keyboard.press('Escape');
  await expect(layer(page)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('BlueDoc: hides ink, turns it into a shape and plays it again', async ({ page }) => {
  const errors = await newDocument(page);
  await cmd(page, 'draw.color.red').click();
  await drag(page, [
    [200, 300],
    [400, 302],
    [398, 420],
    [201, 418],
    [201, 304],
  ]);
  await expect.poll(() => painted(page, RED)).toBeGreaterThan(300);

  await page.getByRole('tab', { name: 'Xem lại', exact: true }).click();
  await cmd(page, 'review.hideInk').click();
  await expect(cmd(page, 'review.hideInk')).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => painted(page, RED)).toBe(0);
  await cmd(page, 'review.hideInk').click();
  await expect.poll(() => painted(page, RED)).toBeGreaterThan(300);

  await page.getByRole('tab', { name: 'Vẽ', exact: true }).click();
  await cmd(page, 'draw.replay').click();
  await expect(page.getByTestId('ink-replay')).toBeVisible();
  await page.getByTestId('ink-replay-stop').click();
  await expect(page.getByTestId('ink-replay')).toHaveCount(0);

  await cmd(page, 'draw.inkToShape').click();
  await expect(page.getByTestId('status-info')).toContainText('Đã chuyển 1 hình');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  copyFileSync(saved, join(outDir, 'web-doc-ink-shape.docx'));
  const parts = unzip(readFileSync(saved));
  expect(parts.get('word/document.xml')).toContain('prst="rect"');
  expect([...parts.keys()].filter((k) => k.startsWith('word/ink/'))).toEqual([]);
  expect(errors).toEqual([]);
});

test('BlueDoc: draws on a drawing canvas that is saved with what is on it', async ({ page }) => {
  const errors = await newDocument(page);
  await cmd(page, 'draw.canvas').click();
  await cmd(page, 'draw.color.red').click();
  const edge = page.locator('.bo-page[data-page="1"] svg rect').first();
  await expect(edge).toBeVisible();
  const at = (await edge.boundingBox())!;
  const sheet = (await page.locator('.bo-page[data-page="1"]').boundingBox())!;
  const [x, y] = [at.x - sheet.x, at.y - sheet.y];
  await drag(page, [
    [x + 60, y + 60],
    [x + 260, y + 120],
  ]);
  await expect.poll(() => painted(page, RED)).toBeGreaterThan(200);
  await page.keyboard.press('Escape');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  copyFileSync(saved, join(outDir, 'web-doc-canvas.docx'));
  const parts = unzip(readFileSync(saved));
  const main = parts.get('word/document.xml')!;
  expect(main).toContain('<wpc:wpc');
  expect(main.match(/<w14:contentPart/g)).toHaveLength(1);
  expect([...parts.keys()].filter((k) => k.startsWith('word/ink/'))).toHaveLength(1);

  // Undone, the canvas stays; undone again, it is gone.
  await page.keyboard.press('Control+z');
  await expect.poll(() => painted(page, RED)).toBe(0);
  await cmd(page, 'draw.pen').click();
  await expect(edge).toBeVisible();
  await page.keyboard.press('Control+z');
  await expect(edge).toHaveCount(0);
  expect(errors).toEqual([]);
});

test.describe('fingers', () => {
  test.use({ hasTouch: true });

  test('BlueDoc: a finger draws, or scrolls the pages when drawing with touch is off', async ({
    page,
  }) => {
    await newDocument(page);
    await cmd(page, 'draw.color.red').click();
    await cmd(page, 'draw.width.bold').click();
    const cdp = await page.context().newCDPSession(page);
    const swipe = async (from: Pt, to: Pt) => {
      const box = (await page.getByTestId('document-view').boundingBox())!;
      const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', p?: Pt) =>
        cdp.send('Input.dispatchTouchEvent', {
          type,
          touchPoints: p ? [{ x: box.x + p[0], y: box.y + p[1] }] : [],
        });
      await touch('touchStart', from);
      for (let i = 1; i <= 12; i++)
        await touch('touchMove', [
          from[0] + ((to[0] - from[0]) * i) / 12,
          from[1] + ((to[1] - from[1]) * i) / 12,
        ]);
      await touch('touchEnd');
    };
    const scroll = () => page.locator('.bo-doc-scroller').evaluate((e) => e.scrollTop);
    await swipe([600, 450], [650, 250]);
    await expect.poll(() => painted(page, RED)).toBeGreaterThan(300);
    expect(await scroll()).toBe(0);
    const drawn = await painted(page, RED);
    await cmd(page, 'draw.touch').click();
    await expect(cmd(page, 'draw.touch')).toHaveAttribute('aria-pressed', 'false');
    await swipe([700, 450], [700, 250]);
    await expect.poll(scroll).toBeGreaterThan(50);
    expect(await painted(page, RED)).toBe(drawn);
  });
});

test('BlueDoc: the Draw tab passes axe and works from the keyboard', async ({ page }) => {
  test.setTimeout(180_000);
  await newDocument(page);
  await cmd(page, 'draw.pen').click();
  await drag(page, [
    [200, 300],
    [400, 340],
  ]);
  await drag(page, [
    [200, 400],
    [400, 440],
  ]);
  const scan = async (label: string) => {
    await page.waitForTimeout(200);
    const r = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
      .exclude('canvas')
      .analyze();
    expect(
      r.violations.map((v) => `${label}: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join()}`),
    ).toEqual([]);
  };
  await scan('pen');
  // From the ribbon with the keyboard: the next stroke is picked, moved and deleted.
  await cmd(page, 'draw.nextInk').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('draw-picked')).toHaveCount(1);
  const y = async () => (await page.getByTestId('draw-picked').boundingBox())!.y;
  const from = await y();
  await page.keyboard.press('ArrowUp');
  await expect.poll(async () => from - (await y())).toBeGreaterThan(8);
  await scan('lasso');
  await cmd(page, 'draw.selectAllInk').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('draw-picked')).toHaveCount(2);
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('draw-picked')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await cmd(page, 'draw.selectAllInk').click();
  await expect(page.getByTestId('draw-picked')).toHaveCount(2);
  for (const media of [
    { colorScheme: 'dark' as const, contrast: 'no-preference' as const },
    { colorScheme: 'light' as const, contrast: 'more' as const },
  ]) {
    await page.emulateMedia(media);
    await scan(JSON.stringify(media));
  }
  await page.emulateMedia({ colorScheme: 'light', contrast: 'no-preference' });
  await cmd(page, 'draw.replay').click();
  await scan('replay');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('ink-replay')).toHaveCount(0);
});

test('BlueDoc: Delete takes all the picked ink even right after the outlines show', async ({
  page,
}) => {
  await newDocument(page);
  await cmd(page, 'draw.pen').click();
  await cmd(page, 'draw.color.red').click();
  await drag(page, [
    [200, 300],
    [400, 340],
  ]);
  await drag(page, [
    [200, 400],
    [400, 440],
  ]);
  await expect.poll(() => painted(page, RED)).toBeGreaterThan(200);
  // The key comes in the very moment the outlines are in the page, before the next frame.
  await page.evaluate(() => {
    const seen = new MutationObserver(() => {
      if (document.querySelectorAll('[data-testid="draw-picked"]').length < 2) return;
      seen.disconnect();
      const target = document.activeElement ?? document.body;
      target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    });
    seen.observe(document.body, { childList: true, subtree: true });
  });
  await cmd(page, 'draw.selectAllInk').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => painted(page, RED)).toBe(0);
  await expect(page.getByTestId('draw-picked')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await cmd(page, 'draw.selectAllInk').click();
  await expect(page.getByTestId('draw-picked')).toHaveCount(2);
});
