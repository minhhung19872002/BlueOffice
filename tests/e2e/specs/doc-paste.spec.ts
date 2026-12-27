import { expect, test, type Page } from '../test';
import { runDocCommand } from './docRibbon';
import { savedDocx } from './docxFile';
import { runDocCommand } from './docRibbon';

// What is copied in BlueDoc arrives whole (real keys, the real clipboard of the browser).

test.use({ permissions: ['clipboard-read', 'clipboard-write'] });

const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64',
);

const times = (s: string, part: string) => s.split(part).length - 1;

async function newDocument(page: Page) {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

async function insertEquation(page: Page, text: string) {
  await page.getByRole('tab', { name: 'Chèn', exact: true }).click();
  await runDocCommand(page, 'equation.dialog');
  const dialog = page.getByTestId('equation-dialog');
  await dialog.getByTestId('equation-input').fill(text);
  await dialog.getByTestId('equation-ok').click();
  await expect(dialog).toHaveCount(0);
}

async function insertPicture(page: Page) {
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('tab', { name: 'Chèn', exact: true }).click();
  await page.getByTestId('insert.image-menu').click();
  await page.locator('[data-command="insert.image"]').last().click();
  await (await chooser).setFiles({ name: 'dot.png', mimeType: 'image/png', buffer: PNG });
}

async function clearClipboard(page: Page) {
  await page.evaluate(() => navigator.clipboard.writeText('trước'));
}

/** Formats on the clipboard once the copy is there. */
async function formats(page: Page): Promise<string[]> {
  let types: string[] = [];
  await expect
    .poll(async () => {
      types = await page.evaluate(async () =>
        (await navigator.clipboard.read()).flatMap((i) => [...i.types]),
      );
      return types.includes('text/html');
    })
    .toBe(true);
  return types;
}

async function body(page: Page): Promise<string> {
  return (await savedDocx(page)).get('word/document.xml')!().toString('utf8');
}

test('an equation alone is copied and pasted', async ({ page }) => {
  await newDocument(page);
  await insertEquation(page, 'a/b');
  await clearClipboard(page);
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Control+c');
  await formats(page);
  // Other programs get it in the linear form.
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('a/b');
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText('và ');
  await page.keyboard.press('Control+v');
  await expect(page.getByTestId('paste-options')).toBeVisible();
  expect(times(await body(page), '</m:oMath>')).toBe(2);
});

test('a picture alone is copied, cut and pasted', async ({ page }) => {
  await newDocument(page);
  await insertPicture(page);
  await clearClipboard(page);
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Control+c');
  // A picture for programs that take one.
  expect(await formats(page)).toContain('image/png');
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText('và ');
  await page.keyboard.press('Control+v');
  await expect(page.getByTestId('paste-options')).toBeVisible();
  expect(times(await body(page), '<w:drawing>')).toBe(2);
  // Cut: it goes, and comes back with the paste.
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Control+x');
  await expect.poll(async () => times(await body(page), '<w:drawing>')).toBe(1);
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Control+v');
  await expect(page.getByTestId('paste-options')).toBeVisible();
  expect(times(await body(page), '<w:drawing>')).toBe(2);
});

test('content of another window arrives whole', async ({ page, context }) => {
  await newDocument(page);
  await insertPicture(page);
  await insertEquation(page, 'a/b');
  await page.keyboard.press('Control+a');
  await clearClipboard(page);
  await page.keyboard.press('Control+c');
  expect(await formats(page)).toContain('web application/x-blueoffice-blocks+json');
  const other = await context.newPage();
  await newDocument(other);
  await other.keyboard.press('Control+v');
  await expect(other.getByTestId('paste-options')).toBeVisible();
  const file = await savedDocx(other);
  const xml = file.get('word/document.xml')!().toString('utf8');
  expect(times(xml, '<w:drawing>')).toBe(1);
  expect(times(xml, '</m:oMath>')).toBe(1);
  expect([...file.keys()].filter((n) => n.startsWith('word/media/'))).toHaveLength(1);
});
