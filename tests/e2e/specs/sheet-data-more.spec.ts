import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { savedDocx } from './docxFile';
import { clickOpen } from './sheetFile';

// Data features of BlueSheet through the real UI: filters by measure on a pivot of three
// related tables (SHEET-DM-001), steps that change the shape of a query and the columns
// people add to its table (SHEET-PQ-001), Flash Fill along a row (SHEET-FLASH-001), form
// controls on paper (SHEET-FORMCTL-001). Expected values are worked out by hand.

const corpus = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'corpus', 'sheet');

async function openSheet(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

async function openFile(page: Page, path: string) {
  const root = page.locator('[data-app="sheet"]');
  await expect(root).toHaveAttribute('aria-busy', 'false');
  const seq = Number(await root.getAttribute('data-load-seq'));
  const chooser = page.waitForEvent('filechooser');
  await clickOpen(page);
  await (await chooser).setFiles(path);
  await expect
    .poll(async () => Number(await root.getAttribute('data-load-seq')))
    .toBeGreaterThan(seq);
  await expect(root).toHaveAttribute('aria-busy', 'false');
}

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Hộp tên');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
}

async function expectInput(page: Page, ref: string, value: string) {
  await goTo(page, ref);
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(value);
}

async function typeAt(page: Page, ref: string, values: string[], next: 'Tab' | 'Enter') {
  await goTo(page, ref);
  for (const v of values) {
    await page.keyboard.type(v);
    await page.keyboard.press(next);
  }
}

test('a pivot of related tables is filtered by its measures', async ({ page }) => {
  const errors = await openSheet(page);
  await openFile(page, join(corpus, 'datamodel-1.xlsx'));
  // Quantity by product group: food 46, stationery 21 (the group is in the products table,
  // the quantity in the orders table). Household goods have not been ordered: they are a line
  // because one of the measures gives 0 for them.
  await expectInput(page, 'A16', 'Gia dụng');
  await expectInput(page, 'A17', 'Thực phẩm');
  await expectInput(page, 'B17', '46');
  const panel = page.getByTestId('pivot-panel');
  await expect(panel).toBeVisible();

  // Value filter: total quantity greater than 30.
  await panel.getByTestId('pivot-settings-rows-0').click();
  const dlg = page.getByTestId('pivot-field-dialog');
  await dlg.getByTestId('pivot-filter-mode').selectOption('value');
  await dlg.getByTestId('pivot-filter-op').selectOption('GreaterThan');
  await dlg.getByTestId('pivot-filter-value1').fill('30');
  await dlg.getByTestId('pivot-field-ok').click();
  await expect(dlg).toBeHidden();
  await expectInput(page, 'A16', 'Thực phẩm');
  await expectInput(page, 'B17', '46');
  await expectInput(page, 'A18', '');

  // The smallest one instead.
  await goTo(page, 'A16');
  await panel.getByTestId('pivot-settings-rows-0').click();
  await expect(dlg.getByTestId('pivot-filter-mode')).toHaveValue('value');
  await dlg.getByTestId('pivot-filter-mode').selectOption('bottom');
  await dlg.getByTestId('pivot-filter-count').fill('1');
  await dlg.getByTestId('pivot-field-ok').click();
  await expect(dlg).toBeHidden();
  await expectInput(page, 'A16', 'Văn phòng');
  await expectInput(page, 'B16', '21');
  await expectInput(page, 'B17', '21');

  // Back in two steps.
  await page.keyboard.press('Control+z');
  await expectInput(page, 'B16', '46');
  await expectInput(page, 'A18', '');
  await page.keyboard.press('Control+z');
  await expectInput(page, 'B18', '21');
  await expectInput(page, 'B19', '67');
  expect(errors).toEqual([]);
});

test('query steps fill down and pivot; an added column survives a refresh', async ({ page }) => {
  const errors = await openSheet(page);
  await page.getByRole('tab', { name: 'Dữ liệu', exact: true }).click();
  const csv = 'Vùng,Quý,SL\r\nBắc,Q1,5\r\n,Q2,7\r\nNam,Q1,1\r\n,Q2,4\r\n';
  const file = (text: string) => ({
    name: 'quy.csv',
    mimeType: 'text/csv',
    buffer: Buffer.from(text, 'utf8'),
  });
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-command="data.fromCsv"]').click();
  await (await chooser).setFiles(file(csv));
  const editor = page.getByTestId('query-editor');
  await expect(page.getByTestId('query-row-count')).toContainText('4 dòng, 3 cột');
  const form = page.getByTestId('query-form');
  const add = async (op: string) => {
    await editor.getByTestId('query-add-step').click();
    await page.getByTestId(`query-add-${op}`).click();
    await expect(form).toBeVisible();
  };

  // Fill the region down, then one column per quarter.
  await add('fill');
  await form.getByTestId('query-more-columns').getByLabel('Vùng').check();
  await form.getByTestId('query-form-ok').click();
  await expect(form).toBeHidden();
  await expect(page.getByTestId('query-row-count')).toContainText('4 dòng, 3 cột');
  await add('pivot');
  await form.getByTestId('query-more-column').selectOption('Quý');
  await form.getByTestId('query-more-value').selectOption('SL');
  await form.getByTestId('query-form-ok').click();
  await expect(form).toBeHidden();
  await expect(page.getByTestId('query-row-count')).toContainText('2 dòng, 3 cột');
  await expect(page.getByTestId('query-col-1')).toContainText('Q1');
  await page.getByTestId('query-load').click();
  await expect(editor).toBeHidden();
  await expectInput(page, 'A2', 'Bắc');
  await expectInput(page, 'C2', '7');
  await expectInput(page, 'A3', 'Nam');
  await expectInput(page, 'B3', '1');

  // A column typed beside the table joins it; its notes stay with their region.
  await typeAt(page, 'D1', ['Ghi chú', 'gọi lại', 'xong'], 'Enter');
  const edited = csv.replace('Bắc,Q1,5', 'An,Q1,3\r\n,Q2,9\r\nBắc,Q1,5');
  await page.getByTestId('query-refresh-0').click();
  const reload = page.getByTestId('query-reload');
  const again = page.waitForEvent('filechooser');
  await reload.getByTestId('query-reload-pick-0').click();
  await (await again).setFiles(file(edited));
  await reload.getByTestId('query-reload-ok').click();
  await expect(reload).toBeHidden();
  await expectInput(page, 'A2', 'An');
  await expectInput(page, 'D2', '');
  await expectInput(page, 'A3', 'Bắc');
  await expectInput(page, 'D3', 'gọi lại');
  await expectInput(page, 'D4', 'xong');
  expect(errors).toEqual([]);
});

test('Flash Fill suggests the rest of a row', async ({ page }) => {
  const errors = await openSheet(page);
  await typeAt(page, 'A1', ['Nguyễn An', 'Trần Bích', 'Lê Tuấn', 'Phạm Hùng'], 'Tab');
  await typeAt(page, 'A2', ['An'], 'Tab');
  await page.keyboard.type('B');
  const hint = page.getByTestId('flash-fill-hint');
  await expect(hint.locator('[data-row="1"][data-col="2"]')).toHaveText('Tuấn');
  await expect(hint.locator('[data-row="1"][data-col="3"]')).toHaveText('Hùng');
  await page.keyboard.type('ích');
  await expect(hint.locator('[data-row="1"][data-col="3"]')).toHaveText('Hùng');
  await page.keyboard.press('Enter');
  await expect(hint).toHaveCount(0);
  await expectInput(page, 'B2', 'Bích');
  await expectInput(page, 'C2', 'Tuấn');
  await expectInput(page, 'D2', 'Hùng');
  await page.keyboard.press('Control+z');
  await expectInput(page, 'C2', '');
  await expectInput(page, 'B2', 'Bích');
  expect(errors).toEqual([]);
});

test('a form control takes its page when it prints and none when it does not', async ({ page }) => {
  const errors = await openSheet(page);
  await typeAt(page, 'A1', ['Đơn hàng'], 'Enter');
  await goTo(page, 'B70');
  await page.getByRole('tab', { name: 'Nhà phát triển' }).click();
  await page.locator('[data-command="insert.formControl.checkBox"]').click();
  await expect(page.getByTestId('form-control-selected')).toBeVisible();

  /** The page count of the print preview, and how many pixels are drawn on its last page. */
  const preview = async (count: string) => {
    await page.getByRole('tab', { name: 'Bố cục trang', exact: true }).click();
    await page.getByTestId('page.printArea-menu').click();
    await page.locator('[data-command="page.preview"]').click();
    const dlg = page.getByTestId('print-preview');
    await expect(dlg.getByTestId('print-preview-count')).toHaveText(count);
    const last = Number(count.split('/')[1]) - 1;
    for (let i = 0; i < last; i++) await dlg.getByTestId('print-preview-next').click();
    const canvas = dlg.getByTestId('print-preview-canvas');
    await expect(canvas).toHaveAttribute('data-page', String(last));
    const drawn = await canvas.evaluate((el) => {
      const c = el as HTMLCanvasElement;
      const d = c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
      let n = 0;
      for (let i = 0; i < d.length; i += 4) {
        if (d[i + 3]! > 0 && d[i]! + d[i + 1]! + d[i + 2]! < 700) n++;
      }
      return n;
    });
    await page.keyboard.press('Escape');
    await expect(dlg).toBeHidden();
    return drawn;
  };
  expect(await preview('Trang 1 / 2')).toBeGreaterThan(20);

  await page.getByRole('tab', { name: 'Nhà phát triển' }).click();
  await page.locator('[data-command="formControl.format"]').click();
  const dlg = page.getByTestId('format-control-dialog');
  await expect(dlg.getByTestId('fc-print')).toBeChecked();
  await dlg.getByTestId('fc-print').uncheck();
  await dlg.getByTestId('format-control-ok').click();
  await expect(dlg).toBeHidden();
  await preview('Trang 1 / 1');
  expect(errors).toEqual([]);
});

test('analysis tools draw their charts and make patterned numbers', async ({ page }) => {
  const errors = await openSheet(page);
  await typeAt(page, 'A1', ['1', '2', '3', '4'], 'Enter');
  await goTo(page, 'A1:A4');
  await page.getByRole('tab', { name: 'Dữ liệu', exact: true }).click();
  await page.locator('[data-command="data.analysis"]').click();
  const dlg = page.getByTestId('analysis-dialog');
  await dlg.getByTestId('analysis-tool').selectOption('histogram');
  await dlg.getByTestId('analysis-chart').check();
  await dlg.getByTestId('analysis-ok').click();
  await expect(dlg).toBeHidden();
  // hand: 4 values make 2 bins, up to 2.5 and up to 4, with two values each.
  await expectInput(page, 'B2', '2');
  await expectInput(page, 'B3', '2');
  // The chart stands two columns right of the table: a click in it selects it.
  const canvas = page.getByTestId('sheet-canvas');
  await canvas.click({ position: { x: 420, y: 60 } });
  await expect(page.locator('[data-testid="chart-selection"][data-chart="0"]')).toBeVisible();
  await canvas.screenshot({ path: test.info().outputPath('histogram.png') });
  await page.keyboard.press('Escape');

  await page.locator('[data-command="data.analysis"]').click();
  await dlg.getByTestId('analysis-tool').selectOption('random');
  await dlg.getByTestId('analysis-dist').selectOption('patterned');
  await dlg.getByTestId('analysis-p2').fill('3');
  await dlg.getByTestId('analysis-each').fill('2');
  await dlg.getByTestId('analysis-times').fill('2');
  await dlg.getByTestId('analysis-ok').click();
  await expect(dlg).toBeHidden();
  // hand: 1 1 2 2 3 3, twice.
  await expectInput(page, 'A2', '1');
  await expectInput(page, 'A3', '2');
  await expectInput(page, 'A7', '1');
  await expectInput(page, 'A12', '3');
  await expectInput(page, 'A13', '');
  expect(errors).toEqual([]);
});

test('F2 and Bold leave the parts of a text their fonts, also in the saved file', async ({
  page,
}) => {
  const errors = await openSheet(page);
  // A1: "Đỏ đậm" bold and red, " và thường" in the font of the cell.
  await openFile(page, join(corpus, 'sst-1.xlsx'));
  await goTo(page, 'A1');
  await page.keyboard.press('F2');
  await page.keyboard.type(' 1');
  await page.keyboard.press('Enter');
  await expectInput(page, 'A1', 'Đỏ đậm và thường 1');
  // In the formula bar: typed inside the red part.
  const bar = page.getByLabel('Thanh công thức');
  await bar.click();
  await bar.press('Home');
  await bar.press('ArrowRight');
  await page.keyboard.type('ỏ');
  await page.keyboard.press('Enter');
  await expectInput(page, 'A1', 'Đỏỏ đậm và thường 1');
  await page.keyboard.press('Control+i');
  const strings = (await savedDocx(page)).get('xl/sharedStrings.xml')!().toString('utf8');
  const red = /<r><rPr>((?:(?!<\/rPr>).)*)<\/rPr><t[^>]*>Đỏỏ đậm<\/t><\/r>/.exec(strings)?.[1];
  expect(red).toContain('FFFF0000');
  expect(red).toContain('<b/>');
  expect(red).toContain('<i/>');
  expect(strings).toMatch(/<t xml:space="preserve"> và thường 1<\/t>/);
  expect(errors).toEqual([]);
});
