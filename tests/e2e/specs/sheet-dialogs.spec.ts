import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

// Dialogs of BlueSheet that work on what the cells already hold: data validation, Format Cells,
// function arguments, conditional formatting, Go To Special, Paste Special, Find All, the filter
// menu and the shortcut menu of cells. Each one is driven through the real UI and scanned with
// axe. SHEET_DIALOG_SHOTS=<folder> also saves a picture of each dialog.

const shots = process.env.SHEET_DIALOG_SHOTS;

async function openSheet(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.setViewportSize({ width: 1920, height: 1000 });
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

async function typeRows(page: Page, ref: string, rows: string[][]) {
  await goTo(page, ref);
  for (const row of rows) {
    for (const [i, text] of row.entries()) {
      await page.keyboard.type(text);
      if (i < row.length - 1) await page.keyboard.press('Tab');
    }
    await page.keyboard.press('Enter');
  }
}

async function formula(page: Page, ref: string, text: string | RegExp) {
  await goTo(page, ref);
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(text);
}

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

/** A command of a drop-down of the Home tab. */
async function fromMenu(page: Page, menu: string, id: string) {
  await page.getByTestId(`${menu}-menu`).click();
  await page.getByTestId(`${menu}-menu-panel`).locator(`[data-command="${id}"]`).click();
}

/** The dialog has no accessibility violation; its picture when asked for. */
async function check(page: Page, dialog: Locator, name: string) {
  await expect(dialog).toBeVisible();
  await page.waitForTimeout(150);
  const id = await dialog.getAttribute('data-testid');
  const r = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .include(`[data-testid="${id}"]`)
    .analyze();
  expect
    .soft(
      r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`),
      name,
    )
    .toEqual([]);
  if (!shots) return;
  mkdirSync(shots, { recursive: true });
  await dialog.screenshot({ path: join(shots, `${name}.png`) });
}

test('Data Validation shows the rule of the cells and keeps what was not touched', async ({
  page,
}) => {
  const errors = await openSheet(page);
  await goTo(page, 'B2:B5');
  await page.getByRole('tab', { name: 'Dữ liệu', exact: true }).click();
  await cmd(page, 'data.validation').click();
  const dialog = page.getByTestId('dv-dialog');
  await page.getByTestId('dv-kind').selectOption('whole');
  await page.getByTestId('dv-source').fill('1');
  await page.getByTestId('dv-source2').fill('10');
  await check(page, dialog, 'dv-settings');
  await page.getByTestId('dv-tab-input').click();
  await page.getByTestId('dv-promptTitle').fill('Số lượng');
  await page.getByTestId('dv-prompt').fill('Từ 1 đến 10');
  await check(page, dialog, 'dv-input');
  await page.getByTestId('dv-tab-error').click();
  await page.getByTestId('dv-style').selectOption('warning');
  await check(page, dialog, 'dv-error');
  await page.getByTestId('dv-ok').click();
  await expect(dialog).toHaveCount(0);

  // Opened again on one of the cells: everything is there.
  await goTo(page, 'B3');
  await cmd(page, 'data.validation').click();
  await expect(page.getByTestId('dv-kind')).toHaveValue('whole');
  await expect(page.getByTestId('dv-source2')).toHaveValue('10');
  await page.getByTestId('dv-tab-error').click();
  await expect(page.getByTestId('dv-style')).toHaveValue('warning');
  await page.keyboard.press('Escape');

  // A selection that only partly has the rule: asked first.
  await goTo(page, 'B4:B8');
  await cmd(page, 'data.validation').click();
  await expect(page.getByTestId('dv-ask')).toBeVisible();
  expect(errors).toEqual([]);
});

test('Format Cells: mixed cells keep what was not touched', async ({ page }) => {
  const errors = await openSheet(page);
  await typeRows(page, 'B2', [['đậm'], ['thường']]);
  await goTo(page, 'B2');
  await page.keyboard.press('Control+b');
  await goTo(page, 'B2:C3');
  await page.keyboard.press('Control+1');
  const dialog = page.getByTestId('format-cells');
  for (const tab of ['number', 'alignment', 'font', 'border', 'fill', 'protection']) {
    await page.getByTestId(`format-cells-tab-${tab}`).click();
    await check(page, dialog, `fc-${tab}`);
  }
  await page.getByTestId('format-cells-tab-border').click();
  await page.getByTestId('format-cells-edge-diagonalDown').click();
  await page.getByTestId('format-cells-tab-alignment').click();
  await page.getByTestId('format-cells-wrap').click();
  await page.getByTestId('format-cells-ok').click();
  await expect(dialog).toHaveCount(0);
  await goTo(page, 'B2');
  await expect(cmd(page, 'format.bold')).toHaveAttribute('aria-pressed', 'true');
  await expect(cmd(page, 'format.wrap')).toHaveAttribute('aria-pressed', 'true');
  await goTo(page, 'B3');
  await expect(cmd(page, 'format.bold')).toHaveAttribute('aria-pressed', 'false');
  expect(errors).toEqual([]);
});

test('Function Arguments: live values, a nested function, Ctrl+A', async ({ page }) => {
  const errors = await openSheet(page);
  await typeRows(page, 'A1', [['4'], ['6']]);
  await goTo(page, 'C1');
  await page.keyboard.press('Shift+F3');
  await check(page, page.getByTestId('insert-function-dialog'), 'fn-insert');
  await page.getByTestId('insert-function-search').fill('ROUND');
  await page.getByTestId('insert-function-ok').click();
  const args = page.getByTestId('function-arguments');
  await page.getByTestId('function-arg-0').fill('AVERAGE(A1:A2)/3');
  await page.getByTestId('function-arg-1').fill('2');
  await expect(page.getByTestId('function-result')).toContainText('1,67');
  await check(page, args, 'fn-args');
  await page.getByTestId('function-arguments-ok').click();
  await formula(page, 'C1', /^=ROUND\(AVERAGE\(A1:A2\)\/3[;,]2\)$/);
  // Ctrl+A after a function name opens the same dialog.
  await goTo(page, 'C2');
  await page.keyboard.type('=SUM(');
  await page.keyboard.press('Control+a');
  await expect(args).toBeVisible();
  await page.getByTestId('function-arg-0').fill('A1:A2');
  await page.getByTestId('function-arguments-ok').click();
  await formula(page, 'C2', '=SUM(A1:A2)');
  expect(errors).toEqual([]);
});

test('Conditional formatting: quick rule, colour scale, manager', async ({ page }) => {
  const errors = await openSheet(page);
  await typeRows(page, 'A1', [['1'], ['5'], ['9']]);
  await goTo(page, 'A1:A3');
  await page.getByTestId('format.conditionalMenu-menu').click();
  await page.getByTestId('fly-cf-highlight').click();
  if (shots) await page.screenshot({ path: join(shots, 'cf-menu.png') });
  await page.getByTestId('fly-cf-greater').click();
  await page.getByTestId('cf-quick-value').fill('4');
  await check(page, page.getByTestId('cf-quick'), 'cf-quick');
  await page.getByTestId('cf-quick-ok').click();
  await page.getByTestId('format.conditionalMenu-menu').click();
  await page.getByTestId('fly-cf-new').click();
  const rule = page.getByTestId('cf-dialog');
  await check(page, rule, 'cf-new');
  await page.getByTestId('cf-form').selectOption('scale3');
  await page.getByTestId('cf-ok').click();
  await expect(rule).toHaveCount(0);
  await page.getByTestId('format.conditionalMenu-menu').click();
  await page.getByTestId('fly-cf-manage').click();
  const manager = page.getByTestId('cf-manager');
  await expect(page.getByTestId('cf-rule-1')).toBeVisible();
  await check(page, manager, 'cf-manage');
  await page.getByTestId('cf-rule-0').click();
  await page.getByTestId('cf-delete').click();
  await expect(page.getByTestId('cf-rule-1')).toHaveCount(0);
  await page.getByTestId('cf-manager-ok').click();
  // All the changes of the manager are one step.
  await page.keyboard.press('Control+z');
  await page.getByTestId('format.conditionalMenu-menu').click();
  await page.getByTestId('fly-cf-manage').click();
  await expect(page.getByTestId('cf-rule-1')).toBeVisible();
  expect(errors).toEqual([]);
});

test('Go To Special, Paste Special, Find All, fill up, Ctrl+;', async ({ page }) => {
  const errors = await openSheet(page);
  await typeRows(page, 'A1', [['2', 'x'], ['3', 'y'], ['=A1+A2']]);
  await goTo(page, 'A1');
  await fromMenu(page, 'edit.findMenu', 'edit.goToSpecial');
  await page.getByTestId('goto-special-formulas').check();
  await check(page, page.getByTestId('goto-special'), 'special');
  await page.getByTestId('goto-special-ok').click();
  await expect(page.getByLabel('Hộp tên')).toHaveValue('A3');

  // Values times the ones there.
  await goTo(page, 'A1');
  await page.keyboard.press('Control+c');
  await goTo(page, 'A2');
  await page.keyboard.press('Control+Alt+v');
  await page.getByTestId('paste-special-values').check();
  await page.getByTestId('paste-special-multiply').check();
  await check(page, page.getByTestId('paste-special'), 'paste');
  await page.getByTestId('paste-special-ok').click();
  await formula(page, 'A2', '6');

  await page.keyboard.press('Control+f');
  await page.getByTestId('find-options').click();
  await page.getByTestId('find-look-in').selectOption('values');
  await page.getByTestId('find-query').fill('?');
  await page.getByTestId('find-whole').check();
  await page.getByTestId('find-all').click();
  await expect(page.getByTestId('find-list').locator('tbody tr')).toHaveCount(5);
  await check(page, page.getByTestId('find-dialog'), 'find');
  await page.getByTestId('find-close').click();

  await typeRows(page, 'D3', [['7']]);
  await goTo(page, 'D1:D3');
  await fromMenu(page, 'edit.fillMenu', 'edit.fillUp');
  await formula(page, 'D1', '7');
  await goTo(page, 'E1');
  await page.keyboard.press('Control+;');
  await page.keyboard.press('Enter');
  const now = new Date();
  await formula(
    page,
    'E1',
    `${String(now.getDate()).padStart(2, '0')}/${String(now.getMonth() + 1).padStart(2, '0')}/${now.getFullYear()}`,
  );
  expect(errors).toEqual([]);
});

test('Filter menu by type and the shortcut menu of cells', async ({ page }) => {
  const errors = await openSheet(page);
  await typeRows(page, 'A1', [['Điểm'], ['5'], ['7'], ['9'], ['3']]);
  await goTo(page, 'A1');
  await page.keyboard.press('Control+Shift+L');
  await page.keyboard.press('Alt+ArrowDown');
  await page.getByTestId('fly-filter-typed').click();
  await check(page, page.getByTestId('filter-menu'), 'filter-menu');
  await page.getByTestId('fly-filter-op-between').click();
  await page.getByTestId('custom-filter-value-0').fill('4');
  await page.getByTestId('custom-filter-value-1').fill('8');
  await check(page, page.getByTestId('custom-filter'), 'filter-custom');
  await page.getByTestId('custom-filter-ok').click();
  await expect(page.getByTestId('sheet-status')).toHaveText('Tìm thấy 2 trong 4 bản ghi');

  const canvas = (await page.getByTestId('sheet-canvas').boundingBox())!;
  await page.mouse.click(canvas.x + 300, canvas.y + 150, { button: 'right' });
  const menu = page.getByTestId('context-menu-cell');
  await expect(menu).toBeVisible();
  await expect(menu.locator('[data-menu-command="menu.filter"]')).toHaveAttribute(
    'aria-haspopup',
    'menu',
  );
  await expect(page.getByRole('toolbar', { name: 'Thanh định dạng nổi' })).toBeVisible();
  if (shots) await page.screenshot({ path: join(shots, 'cell-menu.png') });
  expect(errors).toEqual([]);
});
