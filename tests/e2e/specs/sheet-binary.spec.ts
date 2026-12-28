// Workbooks of the binary formats: how they look, and the warning before parts that are not read
// are left out of a saved file.
import { expect, test, type Page } from '../test';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const fixture = (name: string) =>
  fileURLToPath(new URL(`../../../crates/bo-engine/tests/fixtures/${name}`, import.meta.url));

type Chosen = string | { name: string; mimeType: string; buffer: Buffer };

async function open(page: Page, file: Chosen) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(typeof file === 'string' ? fixture(file) : file);
}

/** A sample whose sheet `name` is a macro sheet: `dt` of its BoundSheet8 ([MS-XLS] §2.4.28). */
function withMacroSheet(sample: string, name: string) {
  const buffer = readFileSync(fixture(sample));
  // Type 0x0085, then the size, `lbPlyPos`, the state, `dt` and the name with its two counts.
  let at = buffer.indexOf(Buffer.from([0x85, 0x00]));
  while (at >= 0 && buffer.toString('latin1', at + 12, at + 12 + name.length) !== name)
    at = buffer.indexOf(Buffer.from([0x85, 0x00]), at + 1);
  expect(at).toBeGreaterThan(0);
  buffer[at + 9] = 1;
  return { name: 'macro-sheet.xls', mimeType: 'application/vnd.ms-excel', buffer };
}

test('an .xls with a pivot table keeps it: no warning', async ({ page }) => {
  await open(page, 'lost.xls');
  await expect(page.getByRole('tab', { name: 'Data', exact: true })).toBeVisible();
  await expect(page.getByTestId('lost-notice')).toHaveCount(0);
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await download;
  await expect(page.getByTestId('lost-warning')).toHaveCount(0);
});

test('an .xls with a macro sheet warns before it is lost', async ({ page }) => {
  await open(page, withMacroSheet('look.xls', 'Very'));
  const notice = page.getByTestId('lost-notice');
  await expect(notice).toContainText('macro sheets');
  await expect(notice).not.toContainText('charts');
  await notice.getByRole('button').click();
  await expect(notice).toHaveCount(0);

  // Cancel: nothing is written.
  let files = 0;
  page.on('download', () => (files += 1));
  await page.keyboard.press('Control+s');
  const warning = page.getByTestId('lost-warning');
  await expect(warning).toContainText('macro sheets');
  await page.keyboard.press('Escape');
  await expect(warning).toHaveCount(0);
  expect(files).toBe(0);

  // OK: written, and not asked again.
  await page.keyboard.press('Control+s');
  let download = page.waitForEvent('download');
  await page.getByTestId('lost-warning-ok').click();
  expect((await download).suggestedFilename()).toBe('macro-sheet.xlsx');
  download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await download;
  await expect(warning).toHaveCount(0);
});

test('an .xls opens with its look and saves without a question', async ({ page }) => {
  await open(page, 'look.xls');
  // It opens on the sheet it was saved on.
  const second = page.getByRole('tab', { name: 'Second sheet' });
  await expect(second).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByTestId('lost-notice')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Look', exact: true }).click();
  await page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/).fill('A1');
  await page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/).press('Enter');
  await expect(page.getByTestId('sheet-font-name')).toHaveValue('Arial');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await download;
  await expect(page.getByTestId('lost-warning')).toHaveCount(0);
});

test('every sheet keeps its place, also in the saved file', async ({ page }) => {
  await open(page, 'look.xlsx');
  const tab = (name: string) => page.getByRole('tab', { name, exact: true });
  await expect(tab('Second sheet')).toHaveAttribute('aria-selected', 'true');
  const box = page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/);
  await tab('Look').click();
  await box.fill('C150');
  await box.press('Enter');
  const scrolled = () =>
    page.getByTestId('sheet-canvas').evaluate((c) => c.closest('[class*="scroller"]')!.scrollTop);
  await expect.poll(scrolled).toBeGreaterThan(500);
  const at = await scrolled();
  await tab('Second sheet').click();
  await expect.poll(scrolled).toBe(0);
  await tab('Look').click();
  await expect(box).toHaveValue('C150');
  await expect.poll(async () => Math.abs((await scrolled()) - at)).toBeLessThan(2);

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const file = await (await download).path();
  await page.reload();
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (
    await chooser
  ).setFiles({
    name: 'again.xlsx',
    mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    buffer: readFileSync(file),
  });
  await expect(tab('Look')).toHaveAttribute('aria-selected', 'true');
  await expect(box).toHaveValue('C150');
  // A row at most: the first one shown is kept, not a part of it.
  await expect.poll(async () => Math.abs((await scrolled()) - at)).toBeLessThan(30);
});
