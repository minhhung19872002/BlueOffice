import { expect, test, type Page } from '../test';
import { insertDocTable } from './docRibbon';
import { documentXml, newDocument, save, tab } from './docShapes';

/** Keys of word processors beside the first ones of a command (`wordKeys.ts`). */

const text = async (page: Page) =>
  [...documentXml(await save(page)).matchAll(/<w:t(?: [^>]*)?>([^<]*)</g)]
    .map((m) => m[1])
    .join('');

test('F8 grows the selection, caret keys extend it, Esc ends it', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await newDocument(page);
  await page.keyboard.insertText('One two. Three four.');
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('F8');
  await expect(page.getByTestId('status-extending')).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('status-extending')).toHaveCount(0);
  await page.keyboard.press('Control+Shift+b');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.insertText('X');
  const xml = documentXml(await save(page));
  expect(xml).toMatch(/<w:b\/>[\s\S]*?>OneX</);
  // The word, the sentence.
  await page.keyboard.press('Control+End');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  for (let i = 0; i < 3; i += 1) await page.keyboard.press('F8');
  await page.keyboard.press('Shift+Delete');
  await expect.poll(() => text(page)).toBe('OneX two. ');
  await page.keyboard.press('Shift+Insert');
  await expect.poll(() => text(page)).toBe('OneX two. Three four.');
  await page.keyboard.press('Alt+Backspace');
  await expect.poll(() => text(page)).toBe('OneX two. ');
});

test('Alt+X, special characters, Find again and Go To', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('20AC');
  await page.keyboard.press('Alt+x');
  await page.keyboard.press('Control+Alt+.');
  await page.keyboard.press('Control+Alt+NumpadSubtract');
  await expect.poll(() => text(page)).toBe('€…—');
  await page.keyboard.insertText(' word word');
  await page.keyboard.press('Control+h');
  const query = page.getByTestId('find-query');
  await query.fill('word');
  await query.press('Enter');
  await expect(page.getByTestId('find-message')).toContainText('2');
  await query.press('Escape');
  await page.keyboard.press('Shift+F4');
  await page.keyboard.insertText('Z');
  await expect.poll(() => text(page)).toBe('€…— word Z');
  await page.keyboard.press('F5');
  await expect(page.getByTestId('go-to-dialog')).toBeVisible();
});

test('Alt+Home and Alt+End, PageUp and PageDown go to the ends of a row and a column', async ({
  page,
}) => {
  await newDocument(page);
  await tab(page, 'Insert').click();
  await insertDocTable(page);
  await expect(page.getByTestId('caret')).toBeVisible();
  for (const [key, mark] of [
    ['Alt+End', 'a'],
    ['Alt+PageDown', 'b'],
    ['Alt+Home', 'c'],
    ['Alt+PageUp', 'd'],
  ] as const) {
    await page.keyboard.press(key);
    await page.keyboard.insertText(mark);
  }
  const rows = documentXml(await save(page))
    .split('<w:tr>')
    .slice(1);
  const cells = (row: string) =>
    row
      .split('<w:tc>')
      .slice(1)
      .map((c) => />([a-d])</.exec(c)?.[1]);
  expect(cells(rows[0]!).at(0)).toBe('d');
  expect(cells(rows[0]!).at(-1)).toBe('a');
  expect(cells(rows.at(-1)!).at(0)).toBe('c');
  expect(cells(rows.at(-1)!).at(-1)).toBe('b');
});
