import { expect, test, type Page } from '@playwright/test';

async function open(page: Page, language?: string) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  if (language)
    await page.addInitScript((l) => localStorage.setItem('blueoffice.language', l), language);
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  return errors;
}

const nameBox = (page: Page) => page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/);
const tab = (page: Page, id: string) => page.locator(`[role="tab"][data-tab="${id}"]`).click();
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function goTo(page: Page, ref: string) {
  await nameBox(page).click();
  await nameBox(page).fill(ref);
  await nameBox(page).press('Enter');
}

/** Types rows from A1. */
async function fill(page: Page, rows: string[][]) {
  for (const [i, row] of rows.entries()) {
    await goTo(page, `A${i + 1}`);
    for (const text of row) {
      await page.keyboard.type(text);
      await page.keyboard.press('Tab');
    }
  }
}

const SALES = [
  ['Vùng', 'Quý 1', 'Quý 2'],
  ['Bắc', '10', '20'],
  ['Nam', '30', '40'],
  ['Trung', '50', '60'],
];

/** The grid's picture once it stopped changing. */
async function grid(page: Page): Promise<string> {
  let last = '';
  await expect
    .poll(async () => {
      const next = await page
        .getByTestId('sheet-canvas')
        .evaluate((c: HTMLCanvasElement) => c.toDataURL());
      const same = next === last;
      last = next;
      return same;
    })
    .toBe(true);
  return last;
}

test('the page title names the app in the interface language until a file is named', async ({
  page,
}) => {
  await page.route('**/*.wasm', (r) => r.abort());
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  for (const [route, title] of [
    ['/sheet', 'BlueSheet – Spreadsheets'],
    ['/doc', /^BlueDoc – /],
    ['/slide', /^BlueSlide – /],
  ] as const) {
    await page.goto(route);
    await expect(page).toHaveTitle(title);
  }
});

test('text that runs over beside a merged range is drawn as a full redraw draws it', async ({
  page,
}) => {
  const errors = await open(page);
  await goTo(page, 'A5:C6');
  await command(page, 'format.mergeCenter').click();
  await goTo(page, 'B4');
  await page.keyboard.type('SAVEPROBE');
  await page.keyboard.press('Enter');
  const typed = await grid(page);
  // Another size and back: everything is drawn again.
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: size.width - 40, height: size.height });
  await expect.poll(() => grid(page)).not.toBe(typed);
  await page.setViewportSize(size);
  await expect.poll(() => grid(page)).toBe(typed);
  expect(errors).toEqual([]);
});

test('Arrange: a chart goes behind the other one and comes back', async ({ page }) => {
  const errors = await open(page);
  await fill(page, SALES);
  // The second chart covers the first; only the first one is dark.
  for (const style of ['night', 'clean']) {
    await goTo(page, 'A1:C4');
    await page.keyboard.press('Alt+F1');
    await tab(page, 'chartDesign');
    await page.getByTestId('chart.styles-menu').click();
    await page.getByTestId(`chart-styles-grid-${style}`).click();
  }
  const box = (await page.getByTestId('chart-selection').boundingBox())!;
  const backward = command(page, 'arrange.backward');
  /** The grid with no chart selected, then the topmost chart sent backward. */
  const look = async () => {
    await goTo(page, 'A8');
    await tab(page, 'page');
    await expect(backward).toBeDisabled();
    return grid(page);
  };
  const sendTopBack = async () => {
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    // Selecting a chart may bring its own tab forward.
    await expect(page.getByTestId('chart-selection')).toBeVisible();
    await tab(page, 'page');
    await backward.click();
  };
  const light = await look();
  await sendTopBack();
  const dark = await look();
  expect(dark).not.toBe(light);
  // A click takes the chart that is on top now: sending that one back shows the first again.
  await sendTopBack();
  expect(await look()).toBe(light);
  await page.keyboard.press('Control+z');
  await expect.poll(() => grid(page)).toBe(dark);
  expect(errors).toEqual([]);
});

test('Arrange: a slicer under a chart leaves the chart free', async ({ page }) => {
  const errors = await open(page);
  await fill(page, SALES);
  await goTo(page, 'A2');
  await page.keyboard.press('Control+t');
  await page.getByTestId('create-table-ok').click();
  await tab(page, 'insert');
  await command(page, 'insert.slicer').click();
  await page.getByTestId('frame-field-0').check();
  await page.getByTestId('frame-insert-ok').click();
  const slicer = page.getByTestId('slicer');
  await expect(slicer).toBeVisible();
  await goTo(page, 'A1:C4');
  await page.keyboard.press('Alt+F1');
  const clip = () => slicer.evaluate((e) => getComputedStyle(e).clipPath);
  await expect.poll(clip).toMatch(/^path/);
  await tab(page, 'page');
  await page.getByTestId('arrange.backward-menu').click();
  await page.locator('[data-command="arrange.back"]').click();
  await expect.poll(clip).toBe('none');
  expect(errors).toEqual([]);
});

test('the keyboard stays in the grid after a click on a ribbon tab, box or list', async ({
  page,
}) => {
  const errors = await open(page, 'en-US');
  await fill(page, SALES);
  const input = page.getByLabel('Cell editor', { exact: true });
  const bar = page.getByLabel('Formula bar', { exact: true });
  await goTo(page, 'B2');
  await tab(page, 'data');
  await page.keyboard.press('Delete');
  await expect(bar).toHaveValue('');
  await tab(page, 'page');
  await page.keyboard.press('Control+z');
  await expect(bar).toHaveValue('10');
  await tab(page, 'formulas');
  await page.keyboard.press('Control+y');
  await expect(bar).toHaveValue('');
  await page.keyboard.press('Control+z');
  await expect(bar).toHaveValue('10');
  // Check boxes and lists of the ribbon hand the keyboard back too.
  await tab(page, 'page');
  await page.getByTestId('page-view-gridlines').click();
  await expect(input).toBeFocused();
  await page.getByTestId('page-scale').fill('80');
  await tab(page, 'home');
  await expect(input).toBeFocused();
  await tab(page, 'page');
  await expect(page.getByTestId('page-scale')).toHaveValue('80');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await download;
  expect(errors).toEqual([]);
});

test('Breaks: nothing to break before A1, reset only with breaks set by hand', async ({ page }) => {
  const errors = await open(page);
  const breaks = page.getByTestId('page.breaks-menu');
  await tab(page, 'page');
  await expect(breaks).toBeDisabled();
  await goTo(page, 'C5');
  await expect(breaks).toBeEnabled();
  await breaks.click();
  await expect(page.locator('[data-command="page.resetBreaks"]')).toBeDisabled();
  await page.locator('[data-command="page.insertBreak"]').click();
  await goTo(page, 'A1');
  await breaks.click();
  await expect(page.locator('[data-command="page.insertBreak"]')).toBeDisabled();
  await page.locator('[data-command="page.resetBreaks"]').click();
  await expect(breaks).toBeDisabled();
  expect(errors).toEqual([]);
});
