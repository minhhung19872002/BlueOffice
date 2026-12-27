import { expect, test, type Page } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { savedDocx as savedParts } from './docxFile';

// Cells between two BlueSheet windows and from other programs. The name ends with "paste": it
// runs in the clipboard project (one spec at a time).

test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

async function openSheet(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Hộp tên');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
}

async function type(page: Page, ref: string, text: string) {
  await goTo(page, ref);
  await page.keyboard.type(text);
  await page.keyboard.press('Enter');
}

/** Clicks a cell (`row` -1: the head of its column), with Ctrl to add it to the selection. */
async function clickCell(page: Page, row: number, col: number, ctrl = false) {
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  if (ctrl) await page.keyboard.down('Control');
  await page.mouse.click(c.x + 40 + col * 64 + 32, c.y + 20 + row * 20 + 10);
  if (ctrl) await page.keyboard.up('Control');
}

async function expectInput(page: Page, ref: string, input: string) {
  await goTo(page, ref);
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(input);
}

test('formulas and formats go to another window', async ({ page, context }) => {
  const errors = await openSheet(page);
  await type(page, 'A1', '2');
  await type(page, 'B1', '=A1*3');
  await goTo(page, 'B1');
  await page.keyboard.press('Control+b');
  await goTo(page, 'A1:B1');
  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('2\t6');

  const other = await context.newPage();
  const more = await openSheet(other);
  await goTo(other, 'D4');
  await other.keyboard.press('Control+v');
  await expect(other.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'D4:E4');
  await expectInput(other, 'E4', '=D4*3');
  await expect(other.locator('[data-command="format.bold"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  // One step back takes all of it.
  await other.keyboard.press('Control+z');
  await expectInput(other, 'E4', '');
  await expectInput(other, 'D4', '');
  expect([...errors, ...more]).toEqual([]);
});

test('cut cells leave their window once they are pasted in another', async ({ page, context }) => {
  const errors = await openSheet(page);
  await type(page, 'A1', '2');
  await type(page, 'B1', '=A1*3');
  await type(page, 'D1', '=B1+1');
  await goTo(page, 'A1:B1');
  await page.keyboard.press('Control+x');
  await expect(page.getByTestId('copy-mark')).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('2\t6');

  const other = await context.newPage();
  const more = await openSheet(other);
  await goTo(other, 'D4');
  await other.keyboard.press('Control+v');
  await expect(other.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'D4:E4');
  await expectInput(other, 'E4', '=D4*3');
  // Pasted once.
  await goTo(other, 'H8');
  await other.keyboard.press('Control+v');
  await expectInput(other, 'H8', '');

  await page.bringToFront();
  await expect(page.getByTestId('copy-mark')).toHaveCount(0);
  await expectInput(page, 'A1', '');
  await expectInput(page, 'B1', '');
  await goTo(page, 'D1');
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(/!E4\+1$/);
  // One step back brings all of it.
  await page.keyboard.press('Control+z');
  await expectInput(page, 'B1', '=A1*3');
  await expectInput(page, 'D1', '=B1+1');
  expect([...errors, ...more]).toEqual([]);
});

test('cut cells whose window is gone are copied, and it says so', async ({ page, context }) => {
  const other = await context.newPage();
  const errors = await openSheet(other);
  await type(other, 'A1', '5');
  await goTo(other, 'A1');
  await other.keyboard.press('Control+x');
  await expect(other.getByTestId('copy-mark')).toHaveCount(1);
  await expect.poll(() => other.evaluate(() => navigator.clipboard.readText())).toBe('5');
  await other.close();
  const more = await openSheet(page);
  await page.bringToFront();
  await goTo(page, 'C3');
  await page.keyboard.press('Control+v');
  await expect(page.getByText(/Đã dán một bản sao/)).toBeVisible();
  await expectInput(page, 'C3', '5');
  expect([...errors, ...more]).toEqual([]);
});

test('a table of another program comes with its numbers', async ({ page }) => {
  const errors = await openSheet(page);
  await page.evaluate(async () => {
    const html = '<table><tr><td style="font-weight:700">Tên</td><td>1.234,5</td></tr></table>';
    await navigator.clipboard.write([
      new ClipboardItem({
        'text/html': new Blob([html], { type: 'text/html' }),
        'text/plain': new Blob(['Tên\t1.234,5'], { type: 'text/plain' }),
      }),
    ]);
  });
  await goTo(page, 'B2');
  await page.keyboard.press('Control+v');
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'B2:C2');
  await expectInput(page, 'B2', 'Tên');
  await expectInput(page, 'C2', '1234,5');
  expect(errors).toEqual([]);
});

test('a whole column is copied', async ({ page }) => {
  const errors = await openSheet(page);
  await type(page, 'A1', '1');
  await type(page, 'A3', '=A1+1');
  await type(page, 'D9', 'cũ');
  await clickCell(page, -1, 0);
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'A1:A1000');
  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(1);
  await goTo(page, 'D1');
  await page.keyboard.press('Control+v');
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'D1:D1048576');
  await expectInput(page, 'D3', '=D1+1');
  await expectInput(page, 'D9', '');
  expect(errors).toEqual([]);
});

test('several ranges are copied as one block, or not at all', async ({ page }) => {
  const errors = await openSheet(page);
  await type(page, 'A1', '1');
  await type(page, 'C1', '=A1+2');
  await clickCell(page, 0, 0);
  await clickCell(page, 0, 2, true);
  await expect(page.getByTestId('selection-extra')).toHaveCount(1);
  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(2);
  await goTo(page, 'E5');
  await page.keyboard.press('Control+v');
  await expect(page.getByTestId('sheet-overlay')).toHaveAttribute('data-sel', 'E5:F5');
  await expectInput(page, 'F5', '3');
  // Not one block: said, and nothing is pasted.
  await clickCell(page, 0, 0);
  await clickCell(page, 2, 2, true);
  await expect(page.getByTestId('selection-extra')).toHaveCount(1);
  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(0);
  await goTo(page, 'H8');
  await page.keyboard.press('Control+v');
  await expectInput(page, 'H8', '');
  expect(errors).toEqual([]);
});

async function openFile(page: Page, path: string) {
  const errors = await openSheet(page);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(path);
  await expectInput(page, 'B2', '10');
  return errors;
}

/** The chart over E2:L17 as it is drawn, nothing selected near it. */
async function chartPicture(page: Page) {
  await goTo(page, 'A25');
  await page.waitForTimeout(500);
  const c = (await page.getByTestId('sheet-canvas').boundingBox())!;
  const clip = { x: c.x + 40 + 4 * 64 + 2, y: c.y + 20 + 20 + 2, width: 444, height: 296 };
  return (await page.screenshot({ clip })).toString('base64');
}

test('a chart in another workbook shows the values of now, not those last saved', async ({
  page,
  context,
}) => {
  const corpus = new URL('../../corpus/sheet/charts-1.xlsx', import.meta.url);
  const errors = await openFile(page, fileURLToPath(corpus));
  const before = await chartPicture(page);
  await type(page, 'B3', '45');
  const now = await chartPicture(page);
  expect(now).not.toBe(before);
  await goTo(page, 'A1:M18');
  await page.keyboard.press('Control+c');
  await expect(page.getByTestId('copy-mark')).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toContain('45');

  const other = await context.newPage();
  const more = await openSheet(other);
  await goTo(other, 'A1');
  await other.keyboard.press('Control+v');
  await expectInput(other, 'B3', '45');
  await expect.poll(() => chartPicture(other)).toBe(now);

  const charts = [...(await savedParts(other))].filter(([n]) =>
    /^xl\/charts\/chart\d+\.xml$/.test(n),
  );
  expect(charts).toHaveLength(1);
  const xml = charts[0]![1]().toString('utf8');
  expect(xml).toMatch(/<c:f>[^<]*\[1\][^<]*\$B\$2:\$B\$4<\/c:f>/);
  expect(xml).toContain('<c:v>45</c:v>');
  expect(xml).not.toContain('<c:v>20</c:v>');
  expect([...errors, ...more]).toEqual([]);
});
