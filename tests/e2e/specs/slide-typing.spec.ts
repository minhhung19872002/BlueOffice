import { expect, test, type Page } from '@playwright/test';

// Typing and moving on a slide with real keys and a real mouse (docs/parity/
// office-behaviour-slide.md, rows 30, 39, 56, 62, 68 and 76).

async function newDeck(page: Page) {
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 1 / 1');
  await expect(page.getByTestId('placeholder-prompt')).toHaveCount(2);
}

const editor = (page: Page) => page.getByTestId('slide-text-editor');
const caret = (page: Page) =>
  editor(page).evaluate((e) => {
    const ta = e as HTMLTextAreaElement;
    return [ta.selectionStart, ta.selectionEnd];
  });

/** Pixels per slide point (the slide is 960 points wide). */
async function slide(page: Page) {
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  return { ...o, scale: o.width / 960 };
}

/** The selected boxes, `[x, y, width, height]` in points. */
const boxes = (page: Page) =>
  page
    .getByTestId('selection-box')
    .evaluateAll((els) =>
      els.map((e) =>
        ['x', 'y', 'width', 'height'].map((a) => Math.round(Number(e.getAttribute(a)))),
      ),
    );

/** Opens the text of the title of a new deck. */
async function openTitle(page: Page) {
  const o = await slide(page);
  await page.mouse.click(o.x + o.width * 0.5, o.y + o.height * 0.42);
  await expect(editor(page)).toBeFocused();
}

/** Puts a rectangle of the default size into the middle of the slide. */
async function insertRect(page: Page) {
  await page.getByRole('tab', { name: 'Chèn', exact: true }).click();
  await page.getByTestId('insert.shapes-menu').first().click();
  await page
    .getByTestId('insert.shapes-menu-panel')
    .locator('[data-command="insert.rect"]')
    .first()
    .click();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
}

test('text is corrected while typing; Ctrl+Z takes back only the correction', async ({ page }) => {
  await newDeck(page);
  await openTitle(page);
  await page.keyboard.type('hello "world" wiht ', { delay: 30 });
  await expect(editor(page)).toHaveValue('Hello “world” with ');
  await page.keyboard.press('Control+z');
  await expect(editor(page)).toHaveValue('Hello “world” wiht ');
  // Typed on: the word is left as it is.
  await page.keyboard.type('us');
  await expect(editor(page)).toHaveValue('Hello “world” wiht us');
});

test('keys faster than the answers keep the corrections and every letter', async ({ page }) => {
  await newDeck(page);
  await openTitle(page);
  await page.keyboard.type('i saw teh dog (c) and hte "cat" today. it ran ', { delay: 0 });
  await expect(editor(page)).toHaveValue('I saw the dog © and the “cat” today. It ran ');
});

test('keys sent with a click wait for what it selects, in their order', async ({ page }) => {
  await newDeck(page);
  const o = await slide(page);
  // Slow: every key is there before the engine has answered the click.
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 6 });
  const burst = (at: [number, number], ...keys: string[]) =>
    Promise.all([
      page.mouse.click(o.x + o.width * at[0], o.y + o.height * at[1]),
      ...keys.map((k) => page.keyboard.press(k)),
    ]);
  const empty: [number, number] = [0.02, 0.02];
  await burst(empty, 'Control+a');
  await expect(page.getByTestId('selection-box')).toHaveCount(2);
  // In reading order: Tab goes to the title, once more to the subtitle.
  const second = (await boxes(page)).sort((a, z) => a[1]! - z[1]!)[1]!;
  await burst(empty, 'Tab', 'Tab');
  await expect.poll(() => boxes(page)).toEqual([second]);
  // Into the text that was clicked: letters (a capital first, which AutoCorrect leaves as it
  // is), a space, Backspace, Home.
  await burst([0.5, 0.42], 'A', 'b', ' ', 'c', 'x', 'Backspace', 'Home', 'd');
  await expect(editor(page)).toHaveValue('dAb c');
  await page.keyboard.press('Escape');
  await expect(editor(page)).toHaveCount(0);
  await burst([0.5, 0.42], 'End', 'Z');
  await expect(editor(page)).toHaveValue('dAb cZ');
  await page.keyboard.press('Escape');
  await expect(editor(page)).toHaveCount(0);
  // The next click does not overtake an Undo that waits for the one before.
  await Promise.all([
    burst(empty, 'Control+z'),
    page.mouse.click(o.x + o.width * 0.5, o.y + o.height * 0.42),
  ]);
  await expect(editor(page)).toHaveValue('dAb c');
  await page.keyboard.press('Escape');
  await expect(editor(page)).toHaveCount(0);
  await burst(empty, 'Control+a', 'Delete');
  await expect(page.getByTestId('selection-box')).toHaveCount(0);
});

test('"1. " starts a numbered list; the options are respected', async ({ page }) => {
  await newDeck(page);
  await openTitle(page);
  await page.keyboard.type('1. ', { delay: 30 });
  await expect(editor(page)).toHaveValue('');
  await page.keyboard.press('Control+z');
  await expect(editor(page)).toHaveValue('1. ');
  await page.keyboard.press('Escape');

  // Review › Spelling ▾ › AutoCorrect options: everything off.
  await page.getByRole('tab', { name: 'Xem lại', exact: true }).click();
  await page.getByTestId('review.spellingDialog-menu').first().click();
  await page.locator('[data-command="review.autoCorrect"]').first().click();
  await page.getByTestId('autocorrect-enabled').uncheck();
  await page.getByTestId('autocorrect-ok').click();
  await expect(page.getByTestId('autocorrect-dialog')).toHaveCount(0);
  await openTitle(page);
  await page.keyboard.press('Control+a');
  await page.keyboard.type('teh "a" ', { delay: 30 });
  await expect(editor(page)).toHaveValue('teh "a" ');
});

test('Tab inside a paragraph types a tab, at its start it changes the level', async ({ page }) => {
  await newDeck(page);
  await openTitle(page);
  await page.keyboard.type('Ab');
  await page.keyboard.press('Tab');
  await page.keyboard.type('Cd');
  await expect(editor(page)).toHaveValue('Ab\tCd');
  await expect(editor(page)).toBeFocused();
  await page.keyboard.press('Home');
  await page.keyboard.press('Tab');
  await expect(editor(page)).toHaveValue('Ab\tCd');
});

test('Up and Down go by the lines drawn on the slide', async ({ page }) => {
  await newDeck(page);
  await openTitle(page);
  // Lines of the title are centred; on the left every line starts at the same x.
  await page.keyboard.press('Control+l');
  // Wide letters, then narrow ones: 60 point text wraps far from where a text field would.
  await page.keyboard.type('Wwww wwww wwww wwww iiii iiii iiii iiii llll llll llll', { delay: 5 });
  await expect(editor(page)).toHaveValue(/llll$/);
  await page.keyboard.press('Control+Home');
  const text = await editor(page).inputValue();
  const starts = [0];
  for (let at = 0; at < text.length;) {
    await page.keyboard.press('ArrowDown');
    const before = at;
    await expect.poll(async () => (at = (await caret(page))[0]!)).toBeGreaterThan(before);
    starts.push(at);
  }
  // Two lines at least; the last key went on to the end of the text.
  expect(starts.length).toBeGreaterThan(2);
  // From the start of a line down: the start of the next one, after a space.
  for (const s of starts.slice(1, -1)) expect(text[s - 1]).toBe(' ');
  // Shift+Up selects back to the line above.
  await page.keyboard.press('Shift+ArrowUp');
  await expect.poll(async () => (await caret(page))[0]).toBeLessThan(text.length);
  expect((await caret(page))[1]).toBe(text.length);
});

test('Ctrl sizes around the centre, Ctrl+D goes on with the last distance', async ({ page }) => {
  await newDeck(page);
  await insertRect(page);
  const o = await slide(page);
  const [x, y, w, h] = (await boxes(page))[0]!;
  const handle = (await page.getByTestId('handle-se').boundingBox())!;
  const [hx, hy] = [handle.x + handle.width / 2, handle.y + handle.height / 2];
  await page.mouse.move(hx, hy);
  await page.mouse.down();
  await page.keyboard.down('Control');
  await page.keyboard.down('Alt');
  await page.mouse.move(hx + 20 * o.scale, hy + 10 * o.scale, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await page.keyboard.up('Control');
  await expect.poll(async () => (await boxes(page))[0]![2]).toBeGreaterThan(w! + 30);
  const big = (await boxes(page))[0]!;
  expect(Math.abs(big[0]! + big[2]! / 2 - (x! + w! / 2))).toBeLessThanOrEqual(1);
  expect(Math.abs(big[1]! + big[3]! / 2 - (y! + h! / 2))).toBeLessThanOrEqual(1);

  await page.keyboard.press('Control+d');
  await expect.poll(async () => (await boxes(page))[0]![0]).toBe(big[0]! + 12);
  for (let i = 0; i < 5; i++) await page.keyboard.press('Control+ArrowRight');
  await expect.poll(async () => (await boxes(page))[0]![0]).toBe(big[0]! + 17);
  await page.keyboard.press('Control+d');
  await expect
    .poll(async () => (await boxes(page))[0]!.slice(0, 2))
    .toEqual([big[0]! + 34, big[1]! + 24]);
});

test('Ctrl+Y does the last action again when there is nothing to redo', async ({ page }) => {
  await newDeck(page);
  await insertRect(page);
  const count = async () => {
    await page.keyboard.press('Control+a');
    return page.getByTestId('selection-box').count();
  };
  await expect.poll(count).toBe(3);
  await page.keyboard.press('Control+y');
  await expect.poll(count).toBe(4);
  // With something to redo it is a redo.
  await page.keyboard.press('Control+z');
  await expect.poll(count).toBe(3);
  await page.keyboard.press('Control+y');
  await expect.poll(count).toBe(4);
});
