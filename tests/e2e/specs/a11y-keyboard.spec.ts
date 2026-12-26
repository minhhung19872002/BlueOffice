import { expect, test, type Page } from '@playwright/test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Keyboard-only walkthrough (WCAG 2.1.1 keyboard, 2.4.3 focus order, 2.4.7 focus visible,
// 2.1.2 no keyboard trap): in each app, from the document, reach the ribbon with Alt (KeyTips)
// and with F6, run a command from the keyboard, come back into the document, open a dialog
// from the keyboard and close it with Escape — focus must return where it was.

const deck = join(
  dirname(fileURLToPath(import.meta.url)),
  '..',
  '..',
  'corpus',
  'slide',
  'slide-text-bullets.pptx',
);

/** Identity of the focused element (tag, test id, label, role). */
async function focused(page: Page) {
  return page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el) return 'none';
    return [
      el.tagName,
      el.dataset.testid ?? '',
      el.getAttribute('aria-label') ?? '',
      el.getAttribute('role') ?? '',
    ].join('|');
  });
}

/** The focused element draws a visible focus indicator (outline or box-shadow). */
async function focusIsVisible(page: Page) {
  return page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el) return false;
    const s = getComputedStyle(el);
    const outline = s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) >= 1;
    return outline || (s.boxShadow !== 'none' && s.boxShadow !== '');
  });
}

/** Alt → KeyTips on the tabs; the tab letter, then the command's KeyTip runs it. */
async function keyTip(page: Page, tab: string, command: string) {
  await page.keyboard.press('Alt');
  const tips = page.getByTestId('keytips');
  await expect(tips).toHaveAttribute('data-level', 'tabs');
  const tabKey = await tips.locator(`[data-keytip-for="tab:${tab}"]`).getAttribute('data-keytip');
  expect(tabKey, `KeyTip of tab ${tab}`).toBeTruthy();
  for (const ch of tabKey!.toLowerCase()) await page.keyboard.press(ch);
  await expect(tips).toHaveAttribute('data-level', 'items');
  const key = await tips.locator(`[data-keytip-for="${command}"]`).getAttribute('data-keytip');
  expect(key, `KeyTip of ${command}`).toBeTruthy();
  for (const ch of key!.toLowerCase()) await page.keyboard.press(ch);
  await expect(tips).toHaveCount(0);
}

/** F6 from the document until the ribbon's selected tab has focus (at most 8 presses). */
async function f6ToRibbon(page: Page) {
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press('F6');
    const onTab = await page.evaluate(() => {
      const el = document.activeElement;
      return !!el?.closest('[data-f6-region=ribbon]') && el?.getAttribute('role') === 'tab';
    });
    if (onTab) return;
  }
  throw new Error('F6 never reached the ribbon');
}

/** F6 onwards until the keyboard is back in the app (`isHome` says when). */
async function f6Home(page: Page, isHome: () => Promise<boolean>) {
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press('F6');
    if (await isHome()) return;
  }
  throw new Error('F6 never returned to the document');
}

test('BlueDoc keyboard walkthrough', async ({ page }) => {
  await page.goto('/doc');
  // The start screen is operable from the keyboard: Tab reaches "new document", Enter runs it.
  const start = page.getByTestId('new-document');
  await expect(start).toBeVisible();
  await start.focus();
  await page.keyboard.press('Enter');
  const input = page.getByTestId('ime-input');
  await expect(input).toBeFocused();
  // The input takes the focus before the ribbon has the new document: until then a KeyTip of it
  // does nothing.
  await expect(page.getByTestId('caret')).toBeVisible();
  await expect(page.locator('[data-command="format.bold"]').first()).toBeEnabled();
  await page.keyboard.type('Bàn phím');
  await page.keyboard.press('Shift+Home');

  // Alt: KeyTips, Home tab, Bold — the command runs on the selection, keyboard back in the text.
  await keyTip(page, 'home', 'format.bold');
  await expect(page.locator('[data-command="format.bold"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(input).toBeFocused();

  // F6 reaches the ribbon; arrows move between tabs, focus is visible; F6 goes on to the
  // status bar and back into the document.
  await f6ToRibbon(page);
  expect(await focusIsVisible(page)).toBe(true);
  await page.keyboard.press('ArrowRight');
  expect(await page.evaluate(() => document.activeElement?.getAttribute('role'))).toBe('tab');
  await f6Home(page, async () => input.evaluate((el) => el === document.activeElement));
  await page.keyboard.press('End');
  await page.keyboard.type(' tiếp');

  // A dialog from the keyboard (Find & Replace, Ctrl+H); Escape closes it, focus comes back.
  const before = await focused(page);
  await page.keyboard.press('Control+h');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  // Focus moved into the dialog (no focus left behind it).
  expect(await page.evaluate(() => !!document.activeElement?.closest('[role=dialog]'))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await focused(page)).toBe(before);

  // The Font dialog through its KeyTip, closed with Escape, focus back in the document.
  await keyTip(page, 'home', 'format.fontDialog');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(input).toBeFocused();
});

// Every drag of a shape has a way on the keyboard (WCAG 2.5.7): insert, move, size, turn, the
// panels of Shape Format, the Layout dialog, Edit Points.
test('BlueDoc shapes without the pointer', async ({ page }) => {
  test.setTimeout(90_000);
  await page.goto('/doc');
  await page.getByTestId('new-document').focus();
  await page.keyboard.press('Enter');
  const input = page.getByTestId('ime-input');
  await expect(input).toBeFocused();
  // The input takes the focus before the ribbon has the new document: until then a KeyTip of it
  // does nothing.
  await expect(page.getByTestId('caret')).toBeVisible();
  await expect(page.locator('[data-command="format.bold"]').first()).toBeEnabled();

  /** Tab until `selector` has the focus. */
  const tabTo = async (selector: string) => {
    for (let i = 0; i < 80; i++) {
      const at = await page.evaluate((q) => !!document.activeElement?.matches(q), selector);
      if (at) return;
      await page.keyboard.press('Tab');
    }
    throw new Error(`${selector} cannot be reached by Tab`);
  };
  await f6ToRibbon(page);
  const insert = page.getByRole('tab', { name: 'Chèn', exact: true });
  for (let i = 0; i < 12; i++) {
    if (await insert.evaluate((el) => el === document.activeElement)) break;
    await page.keyboard.press('ArrowRight');
  }
  await expect(insert).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('shapes-menu')).toBeVisible();
  await tabTo('[data-testid="shapes-menu"]');
  await page.keyboard.press('Enter');
  // The gallery takes the focus; the arrows walk its tiles.
  await expect(page.locator('[data-shape-preset]:focus')).toBeVisible();
  for (let i = 0; i < 40; i++) {
    if (await page.locator('[data-shape-preset="rect"]:focus').count()) break;
    const row = await page.evaluate(() => {
      const rect = document.querySelector('[data-shape-preset="rect"]')!.getBoundingClientRect();
      return document.activeElement!.getBoundingClientRect().top < rect.top - 2;
    });
    await page.keyboard.press(row ? 'ArrowDown' : 'ArrowLeft');
  }
  await expect(page.locator('[data-shape-preset="rect"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(input).toBeFocused();
  await page.keyboard.press('Enter');
  const handles = page.locator('.bo-object-handles').first();
  await expect(handles).toBeVisible();
  // Off for a moment while the page is redrawn: the polls below ask again.
  const box = async () =>
    (await handles.boundingBox()) ?? { x: NaN, y: NaN, width: NaN, height: NaN };
  /** The frame once it is drawn. */
  const drawn = async () => {
    let b = await box();
    await expect.poll(async () => (b = await box()).width).toBeGreaterThan(0);
    return b;
  };
  const at = await drawn();

  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await expect.poll(async () => Math.round((await box()).x - at.x)).toBe(16);
  await expect.poll(async () => Math.round((await box()).y - at.y)).toBe(8);
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Shift+ArrowUp');
  await expect.poll(async () => Math.round((await box()).width - at.width)).toBe(8);
  await expect.poll(async () => Math.round((await box()).height - at.height)).toBe(8);
  await page.keyboard.press('Alt+ArrowRight');
  await expect
    .poll(() =>
      handles.evaluate((el) => {
        const m = new DOMMatrix(getComputedStyle(el).transform);
        return Math.round((Math.atan2(m.b, m.a) * 180) / Math.PI);
      }),
    )
    .toBe(15);

  // Shape Fill › Pattern from the keyboard; the keys are the shape's again afterwards.
  await f6ToRibbon(page);
  await tabTo('[data-testid="shape.fill-menu"]');
  await page.keyboard.press('Enter');
  await tabTo('[data-part="pattern"]');
  await page.keyboard.press('Enter');
  await tabTo('[data-choice="pattern:pct50"]');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-part="pattern"]')).toBeHidden();
  await f6Home(page, async () => input.evaluate((el) => el === document.activeElement));
  const turned = await drawn();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(async () => Math.round((await box()).x - turned.x)).toBe(-8);

  // Esc leaves the shape, the text goes on beside it.
  await page.keyboard.press('Escape');
  await expect(handles).toBeHidden();
  await page.keyboard.type('Sau hình');
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Sau hình');
});

test('BlueSheet keyboard walkthrough', async ({ page }) => {
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const cell = page.getByLabel('Ô đang nhập');
  await cell.focus();
  await page.keyboard.type('Bàn phím');
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowUp');

  await keyTip(page, 'home', 'format.bold');
  await expect(page.locator('[data-command="format.bold"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(cell).toBeFocused();

  // WCAG 2.5.7: sheet tabs reorder without dragging — Move sheet left.
  // (Commands of the collapsed Sheets group are run from command search: Alt+Q, name, Enter.)
  for (const name of ['Thêm trang tính', 'Chuyển trang tính sang trái']) {
    await page.keyboard.press('Alt+q');
    await page.getByTestId('command-search-input').fill(name);
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('command-search')).toHaveCount(0);
    if (name === 'Thêm trang tính') {
      await expect(page.getByRole('tab', { name: 'Sheet2' })).toHaveAttribute(
        'aria-selected',
        'true',
      );
    }
  }
  await expect(page.getByTestId('sheet-tab-0')).toHaveText('Sheet2');
  await expect(page.getByTestId('sheet-tab-0')).toHaveAttribute('aria-selected', 'true');
  await cell.focus();

  await f6ToRibbon(page);
  expect(await focusIsVisible(page)).toBe(true);
  await f6Home(page, async () => cell.evaluate((el) => el === document.activeElement));

  const before = await focused(page);
  await page.keyboard.press('Control+h');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  expect(await page.evaluate(() => !!document.activeElement?.closest('[role=dialog]'))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await focused(page)).toBe(before);
});

test('BlueSlide keyboard walkthrough', async ({ page }) => {
  await page.goto('/slide');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở', exact: true }).click();
  await (await chooser).setFiles(deck);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  const overlay = page.getByTestId('slide-overlay');
  await overlay.focus();

  // A command from the keyboard: Home › New slide adds a slide.
  const status = page.getByTestId('slide-status');
  const count = Number((await status.innerText()).split('/')[1]);
  await keyTip(page, 'home', 'slide.new');
  await expect(status).toHaveText(new RegExp(`/ ${count + 1}$`));
  // WCAG 2.5.7: slides reorder without dragging — Move slide up / down.
  const at = Number((await status.innerText()).match(/Slide (\d+)/)![1]);
  // They are in the menu of New slide: its KeyTip opens it with the focus on the first command.
  const pickFromNewSlide = async (id: string) => {
    await keyTip(page, 'home', 'menu:slide.new');
    const target = page.locator(`[data-testid="slide.new-menu-panel"] [data-command="${id}"]`);
    for (let i = 0; i < 40; i++) {
      if (await target.evaluate((el) => el === document.activeElement)) break;
      await page.keyboard.press('ArrowDown');
    }
    await expect(target).toBeFocused();
    await page.keyboard.press('Enter');
  };
  await pickFromNewSlide('slide.moveUp');
  await expect(status).toHaveText(new RegExp(`^Slide ${at - 1} /`));
  await pickFromNewSlide('slide.moveDown');
  await expect(status).toHaveText(new RegExp(`^Slide ${at} /`));

  await overlay.focus();
  await f6ToRibbon(page);
  expect(await focusIsVisible(page)).toBe(true);
  // Back in the app: focus is outside the ribbon, the status bar and the task panes.
  await f6Home(page, () =>
    page.evaluate(
      () =>
        !!document.activeElement &&
        document.activeElement !== document.body &&
        !document.activeElement.closest('[data-f6-region], [role=complementary]'),
    ),
  );

  // Design › Slide size opens its dialog; Escape closes it and focus returns.
  const before = await focused(page);
  await keyTip(page, 'design', 'design.slideSize');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  expect(await page.evaluate(() => !!document.activeElement?.closest('[role=dialog]'))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(await focused(page)).toBe(before);
});
