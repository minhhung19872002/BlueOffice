import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

// The slide sorter: its own zoom, keys, selection, dragging, menus.
const deck = path.resolve(import.meta.dirname, '../../corpus/slide/slide-shapes-presets.pptx');

async function sorter(page: Page): Promise<number> {
  await page.goto('/slide');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở', exact: true }).click();
  await (await chooser).setFiles(deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  // Enough slides for a few rows.
  let n = Number((await page.getByTestId('slide-status').textContent())!.split('/')[1]);
  while (n < 7) {
    await page.getByTestId('thumb-1').click();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Control+d');
    n *= 2;
    await expect(page.getByTestId('slide-status')).toHaveText(new RegExp(`/ ${n}$`));
  }
  await page.getByTestId('status-views').getByRole('radio').nth(1).click();
  await expect(page.getByTestId('slide-sorter')).toBeVisible();
  await expect(page.locator('[data-sorter]')).toHaveCount(n);
  return n;
}

const current = (page: Page) => page.locator('[data-sorter][aria-current="true"]');
const status = (page: Page) => page.getByTestId('slide-status');

test('the sorter has a zoom of its own', async ({ page }) => {
  await sorter(page);
  const width = async () =>
    (await page.getByTestId('sorter-1').locator('canvas').boundingBox())!.width;
  await expect(page.getByTestId('status-zoom')).toHaveText('100%');
  const full = await width();
  await page.getByTestId('status-zoom-out').click();
  await expect(page.getByTestId('status-zoom')).toHaveText('90%');
  await page.getByTestId('slide-sorter').hover();
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, 100);
  await page.keyboard.up('Control');
  await expect(page.getByTestId('status-zoom')).toHaveText('80%');
  expect(Math.abs((await width()) - full * 0.8)).toBeLessThan(2);
  // The other views keep theirs, the sorter comes back as it was.
  await page.getByTestId('status-views').getByRole('radio').first().click();
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  await page.getByTestId('status-views').getByRole('radio').nth(1).click();
  await expect(page.getByTestId('status-zoom')).toHaveText('80%');
  await page.getByTestId('status-zoom').click();
  await expect(page.getByTestId('slide-zoom-dialog')).toBeVisible();
  await expect(page.getByTestId('slide-zoom-fit')).toHaveCount(0);
  await page.getByTestId('slide-zoom-50').check();
  await page.getByTestId('view-dialog-ok').click();
  await expect(page.getByTestId('status-zoom')).toHaveText('50%');
});

test('keys, a drag, copies and the menus of the sorter', async ({ page }) => {
  const n = await sorter(page);
  await page.keyboard.press('Home');
  await expect(current(page)).toHaveAttribute('data-sorter', '0');
  await page.keyboard.press('ArrowRight');
  await expect(status(page)).toHaveText(`Slide 2 / ${n}`);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await expect(status(page)).toHaveText(`Slide 2 / ${n}`);
  await page.keyboard.press('Shift+ArrowRight');
  await expect(page.locator('[data-picked]')).toHaveCount(2);

  // A drag of one slide behind the third, one undo brings it back.
  await page.getByTestId('sorter-1').click();
  const third = (await page.getByTestId('sorter-3').boundingBox())!;
  await page.getByTestId('sorter-1').dragTo(page.getByTestId('sorter-3'), {
    targetPosition: { x: third.width - 5, y: 30 },
  });
  await expect(status(page)).toHaveText(`Slide 3 / ${n}`);
  await page.keyboard.press('Control+z');
  await expect(page.locator('[data-sorter]')).toHaveCount(n);

  // Copy and paste, then delete.
  await page.getByTestId('sorter-1').click();
  await page.keyboard.press('Control+c');
  await page.keyboard.press('Control+v');
  await expect(page.locator('[data-sorter]')).toHaveCount(n + 1);
  await page.keyboard.press('Delete');
  await expect(page.locator('[data-sorter]')).toHaveCount(n);

  // The menu of a slide and that of the gap behind it.
  await page.getByTestId('sorter-1').click({ button: 'right' });
  const menu = page.getByTestId('context-menu-thumbnail');
  await expect(menu.locator('[data-menu-command="slide.hide"]')).toBeVisible();
  await page.keyboard.press('Escape');
  const one = (await page.getByTestId('sorter-1').boundingBox())!;
  await page.mouse.click(one.x + one.width + 18, one.y + 40, { button: 'right' });
  const gap = page.getByTestId('context-menu-slideGap');
  await expect(gap.locator('[data-menu-command="slide.new"]')).toBeVisible();
  await expect(gap.locator('[data-menu-command="slide.duplicate"]')).toHaveCount(0);
  await gap.locator('[data-menu-command="section.add"]').click();
  await expect(page.getByTestId('section-header-2')).toBeVisible();
  await page.getByTestId('section-header-2').click({ button: 'right' });
  await page.locator('[data-menu-command="section.collapseAll"]').click();
  await expect(page.locator('[data-sorter]')).toHaveCount(0);
  await page.getByTestId('section-toggle-1').click();
  await expect(page.locator('[data-sorter]')).toHaveCount(1);
  await page.getByTestId('sorter-1').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
});

test('the gap before slide 1, a section after the last slide, a drag over a boundary', async ({
  page,
}) => {
  const n = await sorter(page);
  const list = page.locator('[data-sorter]');
  const count = (k: number) => page.getByTestId(`section-name-${k}`);

  // Small enough for all slides to be in sight: a drag needs both ends of its way.
  for (let k = 0; k < 6; k++) await page.getByTestId('status-zoom-out').click();
  await expect(page.getByTestId('status-zoom')).toHaveText('40%');
  await page.getByTestId('sorter-1').click();

  // Before slide 1: from the keyboard; the new slide is the first, one undo takes it away.
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByTestId('sorter-1')).toHaveAttribute('data-drop', 'before');
  await expect(page.locator('[data-picked]')).toHaveCount(0);
  await page.keyboard.press('Control+m');
  await expect(list).toHaveCount(n + 1);
  await expect(status(page)).toHaveText(`Slide 1 / ${n + 1}`);
  await page.keyboard.press('Control+z');
  await expect(list).toHaveCount(n);

  // A section after the last slide is empty.
  await page.keyboard.press('End');
  await expect(current(page)).toHaveAttribute('data-sorter', String(n - 1));
  const last = (await page.getByTestId(`sorter-${n}`).boundingBox())!;
  await page.mouse.click(last.x + last.width + 18, last.y + 20, { button: 'right' });
  await page.locator('[data-menu-command="section.add"]').click();
  await expect(count(1)).toContainText(`(${n})`);
  await expect(count(2)).toContainText('(0)');

  // Onto its heading, back over the boundary behind the slide before, and once more.
  await page.getByTestId(`sorter-${n}`).dragTo(count(2));
  await expect(count(2)).toContainText('(1)');
  const before = page.getByTestId(`sorter-${n - 1}`);
  const box = (await before.boundingBox())!;
  await page.getByTestId(`sorter-${n}`).dragTo(before, {
    targetPosition: { x: box.width - 5, y: 20 },
  });
  await expect(count(1)).toContainText(`(${n})`);
  await page.keyboard.press('Control+z');
  await expect(count(2)).toContainText('(1)');
  // To the left side of the first slide of the second section: it joins that one.
  await page.getByTestId('sorter-1').dragTo(page.getByTestId(`sorter-${n}`), {
    targetPosition: { x: 5, y: 20 },
  });
  await expect(status(page)).toHaveText(`Slide ${n - 1} / ${n}`);
  await expect(count(2)).toContainText('(2)');
});
