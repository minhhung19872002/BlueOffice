import { expect, test, type Page } from '@playwright/test';
import { runDocCommand } from './docRibbon';

// The Equation tab (CORE-MATH-011): structures drawn by the engine and put at the caret, symbols
// by set, LaTeX / UnicodeMath and the two forms of an equation.

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
const menuOf = (page: Page, id: string) => page.locator(`button[data-menu="${id}"]`).first();
const linear = (page: Page) =>
  page.getByTestId('equation-dialog').getByTestId('equation-input').inputValue();

async function tab(page: Page, name: string) {
  await page.getByRole('tab', { name, exact: true }).click();
}

async function newEquation(page: Page, text: string) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await tab(page, 'Insert');
  await runDocCommand(page, 'equation.dialog');
  const dialog = page.getByTestId('equation-dialog');
  await dialog.getByTestId('equation-input').fill(text);
  await dialog.getByTestId('equation-ok').click();
  await expect(dialog).toHaveCount(0);
  await tab(page, 'Equation');
}

/** The equation in the linear form, read in its dialog. */
async function read(page: Page) {
  await tab(page, 'Insert');
  await runDocCommand(page, 'equation.dialog');
  await expect(page.getByTestId('equation-dialog')).toBeVisible();
  const text = await linear(page);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('equation-dialog')).toHaveCount(0);
  await tab(page, 'Equation');
  return text;
}

test('structures and symbols are put into the equation', async ({ page }) => {
  await newEquation(page, 'y=');
  await menuOf(page, 'equation.fraction').click();
  const menu = page.getByTestId('structures-fraction');
  await expect(menu.locator('[data-structure]')).toHaveCount(10);
  // Drawn, with its empty places.
  await expect(menu.locator('[data-structure="fraction/fractions/0"] rect')).toHaveCount(2);
  await menu.locator('[data-structure="fraction/fractions/0"]').click();
  await expect(page.getByTestId('bo-math-zone')).toBeVisible();
  await page.getByTestId('equation-strip').locator('[data-symbol="∞"]').click();
  await page.keyboard.press('Tab');
  await menuOf(page, 'equation.radical').click();
  await page.locator('[data-structure="radical/radicals/0"]').click();
  // A symbol of another set.
  await page.getByTestId('equation-symbols').click();
  await page.getByTestId('equation-symbol-set').selectOption('greek');
  await page.getByTestId('equation-symbols-panel').locator('[data-symbol="β"]').click();
  await expect.poll(() => read(page)).toBe('y=∞/√β');
});

test('LaTeX is typed and the equation changes form', async ({ page }) => {
  await newEquation(page, 'a/b');
  await expect(cmd(page, 'equation.unicode')).toHaveAttribute('aria-pressed', 'true');
  await cmd(page, 'equation.latex').click();
  await expect(cmd(page, 'equation.latex')).toHaveAttribute('aria-pressed', 'true');
  await menuOf(page, 'equation.convert').click();
  await cmd(page, 'equation.linear').click();
  await expect.poll(() => read(page)).toBe('\\frac{a}{b}');
  await menuOf(page, 'equation.convert').click();
  await cmd(page, 'equation.professionalAll').click();
  await expect.poll(() => read(page)).toBe('a/b');
});

test('every structure menu opens with drawings', async ({ page }) => {
  await newEquation(page, 'x');
  // As narrow as shows every button: the last menus must move to the left.
  await page.setViewportSize({ width: 1200, height: 900 });
  for (const id of [
    'fraction',
    'script',
    'radical',
    'integral',
    'largeOperator',
    'bracket',
    'function',
    'accent',
    'limitLog',
    'operator',
    'matrix',
  ]) {
    await menuOf(page, `equation.${id}`).click();
    const menu = page.getByTestId(`structures-${id}`);
    await expect(menu.locator('[data-structure] svg').first()).toBeVisible();
    // Names, not keys.
    const names = await menu
      .locator('[data-structure]')
      .evaluateAll((l) => l.map((b) => b.getAttribute('aria-label') ?? ''));
    expect(names.filter((n) => !n || n.includes('equation.'))).toEqual([]);
    const box = await menu.boundingBox();
    expect(box && box.y + box.height).toBeLessThanOrEqual(900);
    // Inside the window, and no drawing cut off by its tile's picture.
    await expect
      .poll(async () => {
        const b = await menu.boundingBox();
        return b ? b.x + b.width : 9999;
      })
      .toBeLessThanOrEqual(1200);
    const cut = await menu.locator('svg').evaluateAll(
      (l) =>
        l.filter((svg) => {
          const v = (svg as SVGSVGElement).viewBox.baseVal;
          return [...svg.querySelectorAll('rect')].some((r) => {
            const b = r.getBBox();
            return b.y < v.y || b.y + b.height > v.y + v.height || b.x + b.width > v.x + v.width;
          });
        }).length,
    );
    expect(cut, id).toBe(0);
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);
  }
});

test('the frame selects the equation and changes how it stands', async ({ page }) => {
  await newEquation(page, 'a/b');
  await page.keyboard.press('ArrowLeft');
  const zone = page.getByTestId('bo-math-zone');
  await expect(zone).toBeVisible();
  const inline = (await zone.boundingBox())!;
  const handle = (await page.getByTestId('equation-handle').boundingBox())!;
  expect(Math.abs(handle.x + handle.width - inline.x)).toBeLessThanOrEqual(1);
  await page.getByTestId('equation-options').click();
  const menu = page.getByTestId('equation-options-menu');
  await menu.getByRole('menuitem', { name: 'Change to Display' }).click();
  // On its own line, in the middle, the caret still in it.
  await expect.poll(async () => (await zone.boundingBox())?.x ?? 0).toBeGreaterThan(inline.x + 100);
  await page.getByTestId('equation-handle').click();
  await expect(zone).toHaveCount(0);
  await expect(page.locator('.bo-overlay .bo-sel')).toHaveCount(1);
});

test('a new equation is an empty place in the text', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Alt+=');
  // The frame with the selected prompt; no dialog.
  await expect(page.getByTestId('bo-math-zone')).toBeVisible();
  await expect(page.getByTestId('equation-dialog')).toHaveCount(0);
  await page.keyboard.type('a/b ');
  await expect.poll(() => read(page)).toBe('a/b');
  // Backspace takes an empty equation away.
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Alt+=');
  await expect(page.getByTestId('bo-math-zone')).toBeVisible();
  await page.keyboard.press('Backspace');
  await expect(page.getByTestId('bo-math-zone')).toHaveCount(0);
  // Alt+= in an equation leaves it.
  await page.keyboard.press('Alt+=');
  await expect(page.getByTestId('bo-math-zone')).toBeVisible();
  await page.keyboard.type('x');
  await page.keyboard.press('Alt+=');
  await expect(page.getByTestId('bo-math-zone')).toHaveCount(0);
  await expect(page.getByTestId('equation-dialog')).toHaveCount(0);
});

test('equation options and the gallery of saved equations', async ({ page }) => {
  await newEquation(page, 'a/b');
  const zone = page.getByTestId('bo-math-zone');
  await menuOf(page, 'equation.menu').click();
  await cmd(page, 'equation.editInPlace').click();
  await expect(zone).toBeVisible();
  // On its own line and at the left: the document's justification.
  await page.getByTestId('equation-options').click();
  await page.getByRole('menuitem', { name: 'Change to Display' }).click();
  const centred = (await zone.boundingBox())!.x;
  await cmd(page, 'equation.options').click();
  const options = page.getByTestId('equation-options-dialog');
  await options.getByTestId('eq-options-justify').selectOption('left');
  await options.getByTestId('equation-options-ok').click();
  await expect(options).toHaveCount(0);
  await expect.poll(async () => (await zone.boundingBox())?.x).toBeLessThan(centred - 50);
  // Saved from the menu of the frame, offered in Equation ▾.
  await page.getByTestId('equation-options').click();
  await page.getByRole('menuitem', { name: 'Save as New Equation' }).click();
  const save = page.getByTestId('save-block');
  await expect(save.getByTestId('block-gallery')).toHaveValue('eq');
  await save.getByTestId('block-name').fill('My ratio');
  await save.getByTestId('save-block-ok').click();
  await expect(save).toHaveCount(0);
  await tab(page, 'Insert');
  await page.getByTestId('insert.equation-menu').click();
  await expect(page.locator('[data-block="My ratio"]')).toBeVisible();
});

test('math autocorrect, equation defaults and a display equation wider than the column', async ({
  page,
}) => {
  await newEquation(page, 'a/b');
  const options = page.getByTestId('equation-options-dialog');
  await cmd(page, 'equation.options').click();
  await options.getByTestId('eq-options-justify').selectOption('left');
  await options.getByTestId('equation-options-default').click();
  await expect(options).toHaveCount(0);
  await cmd(page, 'equation.options').click();
  await options.getByTestId('eq-options-math-autocorrect').click();
  const math = page.getByTestId('math-autocorrect-dialog');
  await math.getByTestId('math-autocorrect-from').fill('\\ohm');
  await math.getByTestId('math-autocorrect-to').fill('Ω');
  await math.getByTestId('math-autocorrect-add').click();
  await math.getByTestId('math-autocorrect-ok').click();
  await expect(math).toHaveCount(0);

  // The user's word is replaced in an equation; the new line keeps the caret in it.
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Alt+=');
  const zone = page.getByTestId('bo-math-zone');
  await expect(zone).toBeVisible();
  await page.keyboard.type('\\ohm ');
  await page.keyboard.type('=1');
  const one = (await zone.boundingBox())!;
  await page.keyboard.type('+aaaaaaaaaa'.repeat(9));
  // On in the next line: the zone is higher, and the caret is in its second line.
  await expect
    .poll(async () => (await zone.boundingBox())?.height ?? 0)
    .toBeGreaterThan(one.height * 1.6);
  const caret = (await page.getByTestId('caret').boundingBox())!;
  expect(caret.y).toBeGreaterThan(one.y + one.height * 0.6);
  await expect.poll(() => read(page)).toContain('Ω=1');

  // A new document starts with the settings kept as default.
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.press('Alt+=');
  await tab(page, 'Equation');
  await cmd(page, 'equation.options').click();
  await expect(options.getByTestId('eq-options-justify')).toHaveValue('left');
});
