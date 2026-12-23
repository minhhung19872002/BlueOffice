import { expect, test, type Page } from '@playwright/test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runSlideCommand } from './slideRibbon';

// The slide panel, the notes pane, when Cut and Copy can be used, and what the editing layer
// (prompts, spelling marks) shows of a covered shape.

const corpus = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'corpus', 'slide');
const errors: string[] = [];

async function open(page: Page) {
  await page.goto('/slide');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở', exact: true }).click();
  await (await chooser).setFiles(join(corpus, 'slide-text-bullets.pptx'));
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

test.beforeEach(async ({ page }) => {
  errors.length = 0;
  page.on('pageerror', (e) => errors.push(e.message));
  await open(page);
});

test.afterEach(() => expect(errors).toEqual([]));

const thumbs = (page: Page) => page.locator('[data-testid^="thumb-"]');
const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();
const tab = (page: Page, id: string) =>
  page.locator(`[data-testid="ribbon"] [role="tab"][data-tab="${id}"]`).click();

/** Draws a rectangle over the part (fractions) of the slide. */
async function drawRect(page: Page, x: number, y: number, w: number, h: number) {
  await tab(page, 'insert');
  await runSlideCommand(page, 'insert.rect');
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.move(o.x + o.width * x, o.y + o.height * y);
  await page.mouse.down();
  await page.mouse.move(o.x + o.width * (x + w), o.y + o.height * (y + h), { steps: 5 });
  await page.mouse.up();
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
}

/** Starts typing into the selected shape. */
async function write(page: Page, text: string) {
  await page.keyboard.type(text[0]!);
  await expect(page.getByTestId('slide-text-editor')).toBeFocused();
  await page.keyboard.type(text.slice(1), { delay: 60 });
}

test('slides are added from the panel by Enter, Ctrl+M and the menu; the number is beside the frame', async ({
  page,
}) => {
  await expect(thumbs(page)).toHaveCount(3);
  await page.getByTestId('thumb-3').click();
  await page.keyboard.press('Enter');
  await expect(thumbs(page)).toHaveCount(4);
  await page.keyboard.press('Control+m');
  await expect(thumbs(page)).toHaveCount(5);
  await page.getByTestId('thumb-1').click({ button: 'right' });
  await page.getByRole('menuitemcheckbox', { name: 'Slide mới' }).first().click();
  await expect(thumbs(page)).toHaveCount(6);
  // Under the last slide, too.
  const panel = (await page.locator('[data-slide-thumbs]').boundingBox())!;
  await page.getByTestId('thumb-6').scrollIntoViewIfNeeded();
  await page.mouse.click(panel.x + 3, panel.y + 40, { button: 'right' });
  await page.getByRole('menuitemcheckbox', { name: 'Slide mới' }).first().click();
  await expect(thumbs(page)).toHaveCount(7);
  const thumb = page.locator('[data-testid^="thumb-"][aria-current="true"]');
  const [no, pic] = await Promise.all([
    thumb.locator('span').first().boundingBox(),
    thumb.locator('canvas').boundingBox(),
  ]);
  expect(no!.x + no!.width).toBeLessThan(pic!.x - 3);
  expect(pic!.width).toBe(138);
  await expect(thumb.locator('canvas')).toHaveCSS('outline-width', '2px');
});

test('the notes pane opens at one line, is resized and remembers its height', async ({ page }) => {
  const pane = page.getByTestId('notes-pane');
  const height = async () => (await pane.boundingBox())!.height;
  expect(await height()).toBe(32);
  const bar = (await page.getByTestId('notes-splitter').boundingBox())!;
  await page.mouse.move(bar.x + 200, bar.y + 4);
  await page.mouse.down();
  await page.mouse.move(bar.x + 200, bar.y - 96, { steps: 4 });
  await page.mouse.up();
  expect(await height()).toBe(132);
  await page.getByTestId('notes-splitter').focus();
  await page.keyboard.press('ArrowUp');
  expect(await height()).toBe(148);
  await open(page);
  expect(await height()).toBe(148);
});

test('Cut and Copy need a selection: a shape or the slides of the panel', async ({ page }) => {
  const off = (id: string) => expect(cmd(page, id)).toHaveAttribute('aria-disabled', 'true');
  const on = (id: string) => expect(cmd(page, id)).not.toHaveAttribute('aria-disabled', 'true');
  await off('edit.cut');
  await off('edit.copy');
  await page.getByTestId('thumb-2').click();
  await on('edit.cut');
  await cmd(page, 'edit.copy').click();
  await cmd(page, 'edit.paste').click();
  await expect(thumbs(page)).toHaveCount(4);
  const stage = (await page.getByTestId('slide-stage').boundingBox())!;
  await page.mouse.click(stage.x + 4, stage.y + 4);
  await off('edit.copy');
  await drawRect(page, 0.6, 0.6, 0.2, 0.2);
  await tab(page, 'home');
  await on('edit.copy');
});

test('prompts and spelling marks under another shape are not seen', async ({ page }) => {
  await page.keyboard.press('Control+m');
  const prompt = page.getByTestId('placeholder-prompt').first();
  await expect(prompt).toBeVisible();
  const covered = page.locator('g[mask]').filter({ has: page.getByTestId('placeholder-prompt') });
  await expect(covered).toHaveCount(0);
  const marks = page.getByTestId('slide-spell-mark');
  await drawRect(page, 0.05, 0.05, 0.6, 0.6);
  await expect(covered).toHaveCount(2);
  await write(page, 'Documnet');
  await page.keyboard.press('Escape');
  await expect(marks).toHaveCount(1);
  await expect(marks).not.toHaveAttribute('mask', /./);
  await page.keyboard.press('Escape');
  await drawRect(page, 0.05, 0.05, 0.6, 0.6);
  await expect(marks).toHaveAttribute('mask', /spell-cover/);
});

test('spelling marks follow the text while it is typed', async ({ page }) => {
  await page.keyboard.press('Control+m');
  await drawRect(page, 0.05, 0.05, 0.6, 0.6);
  await write(page, 'documnet');
  const mark = page.getByTestId('slide-spell-mark').first();
  await expect(mark).toBeVisible();
  await page.keyboard.press('Home');
  const seen = new Set<string | null>();
  // Faster than the checks: they must not wait for a pause.
  for (const c of 'one two one two one two one ') {
    await page.keyboard.type(c, { delay: 40 });
    seen.add(await page.getByTestId('slide-spell-mark').last().getAttribute('d'));
  }
  expect(seen.size).toBeGreaterThan(3);
});
