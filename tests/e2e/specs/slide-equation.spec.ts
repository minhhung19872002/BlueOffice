import { expect, test, type Page } from '@playwright/test';

// CORE-MATH-009: equations on slides are inserted, changed and kept; the ribbon of a master view.

test.use({ viewport: { width: 1600, height: 900 } });

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
const status = (page: Page) => page.getByTestId('slide-status');

async function newDeck(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(status(page)).toHaveText(/^Slide 1/);
}

/** The picture goes into the report: looks are checked by eye. */
async function picture(page: Page, name: string) {
  await test.info().attach(name, { body: await page.screenshot(), contentType: 'image/png' });
}

test('an equation is inserted, changed in its box and kept in the file', async ({ page }) => {
  await newDeck(page);
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await expect(page.locator('[data-equation="quadratic"] svg')).toBeVisible();
  await picture(page, 'slide-equation-menu');
  await page.locator('[data-equation="quadratic"]').click();
  await expect(page.getByTestId('selection-box').first()).toBeVisible();
  await expect(page.getByRole('tab', { name: 'Equation', exact: true })).toBeVisible();

  // The equation box shows its text; the new content takes the place of the old one.
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await page.getByRole('menuitem', { name: 'Equation from Text…' }).click();
  const input = page.getByTestId('equation-input');
  await expect(input).toHaveValue(/√/);
  await picture(page, 'slide-equation-edit');
  await expect(page.getByTestId('equation-display')).toHaveCount(0);
  await page.getByTestId('equation-latex').check();
  await input.fill('\\frac{a}{b}');
  await page.getByTestId('equation-ok').click();
  await expect(page.getByTestId('equation-dialog')).toBeHidden();
  await page.getByRole('tab', { name: 'Equation', exact: true }).click();
  await picture(page, 'slide-equation-tab');

  // Where it stands on the slide, to find it again in the opened file.
  const slide = (await page.getByTestId('slide-overlay').boundingBox())!;
  const box = (await page.getByTestId('selection-box').first().boundingBox())!;
  const at = {
    x: (box.x + box.width / 2 - slide.x) / slide.width,
    y: (box.y + box.height / 2 - slide.y) / slide.height,
  };

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  await page.reload();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open', exact: true }).click();
  await (await chooser).setFiles(saved);
  await expect(status(page)).toHaveText(/^Slide 1/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.click(o.x + o.width * at.x, o.y + o.height * at.y);
  await expect(page.getByTestId('slide-math')).toBeAttached();
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await page.getByRole('menuitem', { name: 'Equation from Text…' }).click();
  await expect(input).toHaveValue('a/b');
});

test('an equation is typed on the slide', async ({ page }) => {
  await newDeck(page);
  // An empty slide shows the equation alone.
  await page.getByTestId('slide-overlay').click({ position: { x: 10, y: 10 } });
  await page.keyboard.press('Control+a');
  await expect(page.getByTestId('selection-box')).toHaveCount(2);
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('selection-box')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await page.getByTestId('equation-new').click();
  const editor = page.getByTestId('slide-math-editor');
  await expect(editor).toBeFocused();
  await expect(page.getByTestId('slide-math-slot')).toHaveCount(1);
  await page.keyboard.type('x=a/b +');
  await expect(page.getByTestId('slide-math-slot')).toHaveCount(0);

  // A structure and a symbol of the tab go to the caret, and the keyboard stays there.
  await page.getByRole('tab', { name: 'Equation', exact: true }).click();
  await page.getByTestId('equation.radical-menu').first().click();
  await picture(page, 'slide-equation-structures');
  await page.locator('[data-structure]').first().click();
  await expect(page.getByTestId('slide-math-slot')).toHaveCount(1);
  await expect(editor).toBeFocused();
  await picture(page, 'slide-equation-typing');
  await page.keyboard.type('y');
  await page.locator('[data-symbol="∞"]').first().click();
  await expect(editor).toBeFocused();
  await expect(page.getByTestId('slide-math-slot')).toHaveCount(0);
  await picture(page, 'slide-equation-tab-typing');

  // Escape leaves the box selected; a key goes on at the end of the equation.
  await page.keyboard.press('Escape');
  await expect(editor).toHaveCount(0);
  await expect(page.getByTestId('selection-box').first()).toBeVisible();
  await page.keyboard.type('z');
  await expect(editor).toBeFocused();
  await page.keyboard.press('Escape');

  // The equation box shows what was typed.
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await page.getByRole('menuitem', { name: 'Equation from Text…' }).click();
  await expect(page.getByTestId('equation-input')).toHaveValue(/^x=a\/b\+√.*y∞.*z$/);
});

test('an equation is typed in a table cell', async ({ page }) => {
  await newDeck(page);
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.locator('[data-command="insert.table"]').first().click();
  await page.getByTestId('table-size-picker').locator('[data-cell="2x3"]').click();
  const text = page.getByTestId('slide-text-editor');
  await expect(text).toBeFocused();
  await page.keyboard.type('Area ');
  await page.getByRole('tab', { name: 'Insert', exact: true }).click();
  await page.getByTestId('insert.equation-menu').first().click();
  await page.getByTestId('equation-new').click();
  const editor = page.getByTestId('slide-math-editor');
  await expect(editor).toBeFocused();
  // The table is still the only object.
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.keyboard.type('A=πr^2 /2 ');
  await expect(page.getByTestId('slide-math-slot')).toHaveCount(0);
  await expect(page.getByRole('tab', { name: 'Equation', exact: true })).toBeVisible();
  await picture(page, 'slide-equation-in-table');
  const zone = (await page.getByTestId('slide-math-zone').boundingBox())!;

  // Out at its end: on in the text of the cell, which kept what was before it.
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowRight');
  await expect(text).toBeFocused();
  await expect(text).toHaveValue('Area ');
  await page.keyboard.press('Tab');
  await expect(text).toHaveValue('');

  // Keys in quick succession: the one inside the equation may not close the text entered by the
  // one that leaves it. Each round is a new chance for the race.
  for (let i = 0; i < 8; i++) {
    await page.mouse.click(zone.x + zone.width / 2, zone.y + zone.height / 2);
    await expect(editor).toBeFocused();
    await editor.evaluate((el) => {
      for (const key of ['End', 'ArrowRight'])
        el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    });
    await expect(text).toBeFocused();
    await expect(editor).toHaveCount(0);
  }
  await expect(text).toHaveValue('Area ');

  // A click on the equation goes back into it.
  await page.mouse.click(zone.x + zone.width / 2, zone.y + zone.height / 2);
  await expect(editor).toBeFocused();
});

test('a master view shows the tabs that work on masters', async ({ page }) => {
  await newDeck(page);
  const tabs = page.getByTestId('ribbon').getByRole('tab');
  await expect(tabs.filter({ hasText: /^Design$/ })).toHaveCount(1);
  await page.getByRole('tab', { name: 'View', exact: true }).click();
  await cmd(page, 'view.slideMaster').click();
  await expect(tabs.filter({ hasText: /^(Design|Slide Show|Record)$/ })).toHaveCount(0);
  await expect(tabs.filter({ hasText: /^(Transitions|Animations)$/ })).toHaveCount(2);
  // The theme is changed here now.
  await expect(page.getByTestId('design.themes-menu')).toBeVisible();
  await expect(page.getByTestId('design.fontsMenu-menu')).toBeVisible();
  await picture(page, 'slide-master-tab');
  await cmd(page, 'master.close').click();
  await expect(page.getByRole('tab', { name: 'Home', exact: true })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(tabs.filter({ hasText: /^(Design|Slide Show)$/ })).toHaveCount(2);
});
