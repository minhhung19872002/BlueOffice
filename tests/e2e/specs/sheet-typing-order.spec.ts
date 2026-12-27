import { expect, test, type CDPSession, type Page } from '@playwright/test';

// Fast typing on a slow machine: the keys are sent without waiting for the page, with the
// processor slowed down, so that several of them arrive before the next frame and before
// the engine answers. No letter may get lost or change its place, wherever an edit starts
// (typing, F2, double click, formula bar) or changes (a line break, another cell).

const KEYS: Record<string, number> = {
  Backspace: 8,
  Tab: 9,
  Enter: 13,
  End: 35,
  Home: 36,
  ArrowLeft: 37,
  ArrowUp: 38,
  ArrowRight: 39,
  ArrowDown: 40,
  F2: 113,
};
const ROUNDS = 8;

async function slowSheet(page: Page) {
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 6 });
  return cdp;
}

/** Sends the keys at once: letters of a text, or `{Name}` / `{Alt+Name}`. */
async function burst(cdp: CDPSession, keys: string) {
  const sent: Promise<unknown>[] = [];
  for (const k of keys.match(/\{[^}]+\}|[^{]/gu) ?? []) {
    const alt = k.startsWith('{Alt+');
    const name = k.length > 1 && k.startsWith('{') ? k.slice(alt ? 5 : 1, -1) : null;
    const key = name ?? k;
    const code = name ? KEYS[name]! : 0;
    const text = name === null ? k : name === 'Enter' ? '\r' : undefined;
    const common = { key, code: name ?? '', modifiers: alt ? 1 : 0, windowsVirtualKeyCode: code };
    sent.push(
      cdp.send('Input.dispatchKeyEvent', {
        ...common,
        type: text === undefined ? 'rawKeyDown' : 'keyDown',
        ...(text === undefined ? {} : { text }),
      }),
      cdp.send('Input.dispatchKeyEvent', { ...common, type: 'keyUp' }),
    );
  }
  await Promise.all(sent);
}

async function goTo(page: Page, ref: string) {
  const box = page.getByLabel('Hộp tên');
  await box.click();
  await box.fill(ref);
  await box.press('Enter');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
}

async function expectInput(page: Page, ref: string, input: string) {
  await goTo(page, ref);
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(input);
}

test('letters after Alt+Enter keep their order in the cell', async ({ page }) => {
  const cdp = await slowSheet(page);
  for (let i = 1; i <= ROUNDS; i++) {
    await goTo(page, `A${i}`);
    await burst(cdp, 'dòng 1{Alt+Enter}dòng 2{Enter}');
    await expectInput(page, `A${i}`, 'dòng 1\ndòng 2');
  }
});

test('letters after a line break in the middle of the formula bar stay there', async ({ page }) => {
  const cdp = await slowSheet(page);
  for (let i = 1; i <= ROUNDS; i++) {
    await goTo(page, `A${i}`);
    await burst(cdp, 'abcdef{Enter}');
    await expectInput(page, `A${i}`, 'abcdef');
    await page.getByLabel('Thanh công thức').click();
    await burst(cdp, '{Home}{ArrowRight}{ArrowRight}xy{Alt+Enter}123{Enter}');
    await expectInput(page, `A${i}`, 'abxy\n123cdef');
  }
});

test('letters right after F2 go on from the content of the cell', async ({ page }) => {
  const cdp = await slowSheet(page);
  for (let i = 1; i <= ROUNDS; i++) {
    const row = 2 * i;
    await goTo(page, `B${row}`);
    // The entry is just made when F2 asks for it; the next cell gets its own letters.
    await burst(cdp, '12{Enter}{ArrowUp}{F2}345{ArrowLeft}x{Backspace}y{Enter}next{Enter}');
    await expectInput(page, `B${row}`, '1234y5');
    await expectInput(page, `B${row + 1}`, 'next');
  }
});

test('letters right after a double click stay together', async ({ page }) => {
  const cdp = await slowSheet(page);
  await goTo(page, 'A1');
  await burst(cdp, 'abcdef{Enter}');
  await expectInput(page, 'A1', 'abcdef');
  await goTo(page, 'C5');
  const grid = (await page.getByTestId('sheet-canvas').boundingBox())!;
  const at = { x: grid.x + 60, y: grid.y + 30 };
  const mouse = (type: 'mousePressed' | 'mouseReleased', clickCount: number) =>
    cdp.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount });
  const clicks = [
    mouse('mousePressed', 1),
    mouse('mouseReleased', 1),
    mouse('mousePressed', 2),
    mouse('mouseReleased', 2),
  ];
  await Promise.all([...clicks, burst(cdp, '12345')]);
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(/^a?b?c?d?e?f?12345a?b?c?d?e?f?$/);
  await expect(page.getByLabel('Thanh công thức')).toHaveValue(/^.{11}$/);
});

test('letters right after a click on a cell go into that cell', async ({ page }) => {
  const cdp = await slowSheet(page);
  const grid = (await page.getByTestId('sheet-canvas').boundingBox())!;
  const at = { x: grid.x + 60, y: grid.y + 30 };
  const mouse = (type: 'mousePressed' | 'mouseReleased') =>
    cdp.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
  for (let i = 1; i <= ROUNDS; i++) {
    await goTo(page, 'C5');
    await Promise.all([
      mouse('mousePressed'),
      mouse('mouseReleased'),
      burst(cdp, `word ${i}{Enter}`),
    ]);
    await expectInput(page, 'A1', `word ${i}`);
  }
});
