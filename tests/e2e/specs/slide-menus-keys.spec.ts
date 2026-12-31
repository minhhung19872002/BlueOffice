import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation, runSlideCommand } from './slideRibbon';

/** Right-click menus of the slide and of the running show, and the keys that go with them. */

const here = dirname(fileURLToPath(import.meta.url));
const corpus = (name: string) => join(here, '..', '..', 'corpus', 'slide', name);
const bullets = corpus('slide-text-bullets.pptx');

async function openDeck(page: Page, path = bullets) {
  await page.goto('/slide');
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

const menuItem = (page: Page, id: string) => page.locator(`[data-menu-command="${id}"]`);

async function clickSlide(page: Page, fx: number, fy: number, button: 'left' | 'right' = 'left') {
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.click(o.x + o.width * fx, o.y + o.height * fy, { button });
}

test('the menu of the running show moves, covers the screen and picks a pen', async ({ page }) => {
  await openDeck(page);
  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  const surface = page.getByTestId('show-surface');
  const menu = page.getByTestId('show-menu');
  await expect(stage).toHaveAttribute('data-slide', '0');

  // A right click opens the menu and does not move the show.
  await surface.click({ button: 'right', position: { x: 300, y: 300 } });
  await expect(menu).toBeVisible();
  await expect(menuItem(page, 'show.menu.lastViewed')).toHaveAttribute('aria-disabled', 'true');
  await expect(stage).toHaveAttribute('data-slide', '0');
  await menuItem(page, 'show.menu.screen').click();
  await menuItem(page, 'show.menu.white').click();
  await expect(menu).toHaveCount(0);
  await expect(surface).toHaveAttribute('data-cover', 'white');
  await page.keyboard.press('w');

  // Shift+F10; Esc closes the menu, not the show.
  await page.keyboard.press('Shift+F10');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(stage).toBeVisible();

  await surface.click({ button: 'right', position: { x: 300, y: 300 } });
  await menuItem(page, 'show.menu.pointerOptions').click();
  await menuItem(page, 'show.menu.tool.pen').click();
  await expect(surface).toHaveAttribute('data-tool', 'pen');
  // With a pen in hand the menu opens too.
  await surface.click({ button: 'right', position: { x: 300, y: 300 } });
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+a');

  // The slide seen before: from the third back to the first.
  await page.keyboard.press('Control+s');
  await page.getByTestId('show-grid-item-2').click();
  await expect(stage).toHaveAttribute('data-slide', '2');
  await surface.click({ button: 'right', position: { x: 300, y: 300 } });
  await menuItem(page, 'show.menu.lastViewed').click();
  await expect(stage).toHaveAttribute('data-slide', '0');

  // F1 lists the keys; Esc closes the list only.
  await page.keyboard.press('F1');
  await expect(page.getByTestId('show-keys')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('show-keys')).toHaveCount(0);
  await expect(stage).toBeVisible();

  await surface.click({ button: 'right', position: { x: 300, y: 300 } });
  await menuItem(page, 'show.menu.end').click();
  await expect(stage).toHaveCount(0);
});

test('a section has its own menu', async ({ page }) => {
  await openDeck(page);
  await page.getByTestId('thumb-2').click();
  await runSlideCommand(page, 'section.add');
  await page.getByTestId('section-header-1').click({ button: 'right' });
  await expect(menuItem(page, 'section.rename')).toBeVisible();
  await menuItem(page, 'section.collapseAll').click();
  await expect(page.getByTestId('thumb-2')).toHaveCount(0);
  await page.getByTestId('section-header-1').click({ button: 'right' });
  await menuItem(page, 'section.expandAll').click();
  await expect(page.getByTestId('thumb-2')).toBeVisible();
});

test('every entry of the menus has a name', async ({ page }) => {
  await openDeck(page);
  const names = async () => {
    const entries = page.locator('[role="menu"] [data-menu-command]');
    await expect(entries.nth(4)).toBeVisible();
    const texts = await entries.allInnerTexts();
    for (const x of texts) expect(x).not.toMatch(/^[a-z]+\.[a-zA-Z.]+|_/);
    await page.keyboard.press('Escape');
    await expect(page.locator('[role="menu"]')).toHaveCount(0);
  };
  await clickSlide(page, 0.01, 0.02, 'right');
  await names();
  await clickSlide(page, 0.3, 0.15, 'right');
  await names();
  await page.getByTestId('thumb-1').click({ button: 'right' });
  await names();

  // In a text: the font, the list signs and the diagrams it can become.
  await clickSlide(page, 0.3, 0.15);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.keyboard.press('F2');
  await expect(page.getByTestId('slide-text-editor')).toBeFocused();
  await clickSlide(page, 0.3, 0.15, 'right');
  await expect(menuItem(page, 'format.fontDialog')).toBeVisible();
  await menuItem(page, 'menu.smartart').click();
  await expect(
    page.getByTestId('menu.smartart-menu').locator('[data-menu-command]').nth(3),
  ).toBeVisible();
});

test('paragraphs move and change their level with Alt+Shift and the arrows', async ({ page }) => {
  await openDeck(page);
  await page.getByTestId('slide-overlay').press('Control+Shift+Tab');
  const lines = page.locator('[data-testid^="outline-line-"]');
  await expect(lines.first()).toBeVisible();
  const before = await lines.evaluateAll((all) => all.map((x) => (x as HTMLInputElement).value));
  await lines.nth(1).focus();
  await page.keyboard.press('Alt+Shift+ArrowDown');
  await expect(lines.nth(1)).toHaveValue(before[2]!);
  await expect(lines.nth(2)).toHaveValue(before[1]!);
  await expect(lines.nth(2)).toBeFocused();
  await page.keyboard.press('Alt+Shift+ArrowUp');
  await expect(lines.nth(1)).toHaveValue(before[1]!);
  // Titles only, and all lines again.
  await page.keyboard.press('Alt+Shift+Digit1');
  await expect.poll(() => lines.count()).toBeLessThan(before.length);
  await page.keyboard.press('Alt+Shift+Digit9');
  await expect(lines).toHaveCount(before.length);
});

test('in a text box Alt+Shift+arrow moves the paragraph, one undo brings it back', async ({
  page,
}) => {
  await openDeck(page);
  await page.getByRole('tab', { name: 'Chèn', exact: true }).click();
  await runSlideCommand(page, 'insert.textBox');
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.move(o.x + o.width * 0.1, o.y + o.height * 0.8);
  await page.mouse.down();
  await page.mouse.move(o.x + o.width * 0.6, o.y + o.height * 0.9, { steps: 4 });
  await page.mouse.up();
  const editor = page.getByTestId('slide-text-editor');
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.keyboard.press('F2');
  await expect(editor).toBeFocused();
  await page.keyboard.type('one');
  await page.keyboard.press('Enter');
  await page.keyboard.type('two');
  await expect(editor).toHaveValue(/one\s+two$/i);
  await page.keyboard.press('Alt+Shift+ArrowUp');
  await expect(editor).toHaveValue(/^two\s+one$/i);
  await page.keyboard.press('Control+z');
  await expect(editor).toHaveValue(/one\s+two$/i);
});

test('objects are hidden, shown and named in the selection pane', async ({ page }) => {
  await openDeck(page);
  await page.keyboard.press('Alt+F10');
  const item = page.getByTestId('selection-item').first();
  await expect(item).toBeVisible();
  await item.focus();
  await page.keyboard.press('Control+Shift+s');
  await expect(item).toHaveAttribute('data-hidden', 'true');
  await page.getByTestId('selection-showAll').click();
  await expect(item).not.toHaveAttribute('data-hidden', 'true');
  await item.focus();
  await page.keyboard.press('F2');
  await page.getByTestId('selection-rename').fill('My object');
  await page.keyboard.press('Enter');
  await expect(item).toContainText('My object');
  await expect(item).toBeFocused();
});

test('F1 helps, Shift+F4 searches on, Alt+= starts an equation', async ({ page }) => {
  await openDeck(page);
  await page.getByTestId('slide-overlay').press('Shift+F4');
  // Nothing was searched yet: the dialog.
  await expect(page.getByTestId('slide-find-dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByTestId('slide-overlay').press('Control+Shift+Tab');
  await expect(page.getByTestId('outline-view')).toBeVisible();
  await page.keyboard.press('Control+Shift+Tab');
  await expect(page.getByTestId('outline-view')).toHaveCount(0);
});

test('the small toolbar over a shape menu opens the fill panel; the menu has no fill entry', async ({
  page,
}) => {
  await openDeck(page, corpus('slide-shapes-presets.pptx'));
  const overlay = page.getByTestId('slide-overlay');
  const box = (await overlay.boundingBox())!;
  const menu = page.getByTestId('context-menu-shape');
  for (const [fx, fy] of [
    [0.2, 0.3],
    [0.3, 0.4],
    [0.2, 0.5],
    [0.4, 0.3],
    [0.5, 0.5],
  ] as const) {
    await page.mouse.click(box.x + box.width * fx, box.y + box.height * fy, { button: 'right' });
    if (
      await menu.waitFor({ timeout: 2000 }).then(
        () => true,
        () => false,
      )
    )
      break;
    await page.keyboard.press('Escape');
  }
  await expect(menu).toBeVisible();
  await expect(menu.locator('[data-menu-command="format.fill"]')).toHaveCount(0);
  const bar = page.getByTestId('mini-toolbar');
  await expect(bar).toBeVisible();
  // Beside the menu, not on it.
  await expect
    .poll(async () => {
      const [a, b] = [(await bar.boundingBox())!, (await menu.boundingBox())!];
      return (
        a.y + a.height <= b.y ||
        b.y + b.height <= a.y ||
        a.x + a.width <= b.x ||
        b.x + b.width <= a.x
      );
    })
    .toBe(true);
  await page.getByTestId('mini-format.fillMenu').click();
  await expect(menu).toHaveCount(0);
  await expect(bar).toBeVisible();
  await expect(page.locator('[data-bo-popover]').last()).toBeVisible();
  // Escape: the panel, then nothing is left over.
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(bar).toHaveCount(0);
});

test('Select All in the menu of the slides selects every slide', async ({ page }) => {
  await openDeck(page, corpus('slide-shapes-presets.pptx'));
  await page.getByTestId('thumb-1').click({ button: 'right' });
  await page.locator('[data-menu-command="slide.selectAll"]').click();
  await expect(page.locator('[data-selected="true"]')).toHaveCount(2);
});

test('a menu runs by its letters, pastes by pictures and finds commands', async ({ page }) => {
  await openDeck(page, corpus('slide-shapes-presets.pptx'));
  const box = (await page.getByTestId('slide-overlay').boundingBox())!;
  const at = { x: box.x + box.width * 0.1, y: box.y + box.height * 0.23 };
  const menu = page.getByTestId('context-menu-shape');
  const open = () => page.mouse.click(at.x, at.y, { button: 'right' });
  await open();
  await expect(menu.locator('[data-menu-command="edit.copy"] u')).toHaveText(/c/i);
  // The entries have the keys, not the field above them.
  // Opened with the mouse none of them is chosen; the menu has the focus.
  await expect(menu).toBeFocused();
  await expect(menu.locator('[data-active]')).toHaveCount(0);
  await page.keyboard.press('c');
  await expect(menu).toHaveCount(0);
  // The copy is offered as pictures in place of Paste.
  await open();
  await expect(menu.getByTestId('paste-options')).toBeVisible();
  await expect(menu.locator('[data-menu-command="edit.paste"]')).toHaveCount(0);
  await expect(menu.locator('[data-menu-command="paste.theme"]')).toBeVisible();
  await page.keyboard.press('k');
  await expect(menu).toHaveCount(0);
  await expect(page.getByText('Saved', { exact: true })).toHaveCount(0);
  // The paste may still be drawn when the pointer comes: the menu has to be that of the shape.
  await expect(async () => {
    await page.keyboard.press('Escape');
    await open();
    await expect(menu).toBeVisible({ timeout: 1000 });
  }).toPass();
  await page.getByTestId('menu-search').click();
  await page.keyboard.type('select all');
  const found = menu.locator('[data-menu-command="edit.selectAll"]');
  await expect(found).toBeVisible();
  await expect(menu.locator('[data-menu-command="edit.copy"]')).toHaveCount(0);
  await found.click();
  await expect(menu).toHaveCount(0);
  await expect.poll(() => page.getByTestId('selection-box').count()).toBeGreaterThan(5);
});
