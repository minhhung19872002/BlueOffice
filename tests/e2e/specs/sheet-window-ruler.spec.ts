import { expect, test, type Page } from '@playwright/test';

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function open(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  await page.locator('[role="tab"][data-tab="view"]').click();
}

test('the rulers of the page layout view start at the margins and can be hidden', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await open(page);
  await expect(cmd(page, 'view.ruler')).toBeDisabled();
  await cmd(page, 'view.pageLayout').click();
  const across = page.getByTestId('page-ruler-h');
  await expect(across).toBeVisible();
  await expect(page.getByTestId('page-ruler-v')).toBeVisible();
  // The ruler lies over the page of the active cell.
  const paper = (await page.getByTestId('page-layout-page-0').boundingBox())!;
  const drawn = (await across.locator('svg').boundingBox())!;
  expect(Math.abs(paper.x - drawn.x)).toBeLessThan(2);
  expect(Math.abs(paper.width - drawn.width)).toBeLessThan(3);
  // The selection is marked on the ruler and the headings; a heading selects its column.
  await expect(page.getByTestId('page-ruler-mark-h')).toBeAttached();
  const heads = page.getByTestId('page-headings-cols');
  await expect(heads.locator('[data-on]')).toHaveText('A');
  await heads.locator('[data-heading="1"]').click();
  await expect(heads.locator('[data-on]')).toHaveText('B');
  await expect(page.getByTestId('page-layout-range-0')).toBeVisible();
  await page.getByTestId('page-layout-view').press('ArrowDown');
  await expect(page.getByTestId('view.freezeMenu-menu')).toBeDisabled();
  // Split: the same pages twice; the lower pane scrolls by itself and selects as the upper one.
  await cmd(page, 'window.split').click();
  const lower = page.getByTestId('page-layout-split');
  await expect(lower.getByTestId('page-layout-page-0')).toBeVisible();
  await lower.evaluate((el) => (el.scrollTop = 900));
  expect(await page.getByTestId('page-layout-view').evaluate((el) => el.scrollTop)).toBe(0);
  await expect(heads).toHaveCount(2);
  await heads.last().locator('[data-heading="3"]').click();
  await expect(heads.first().locator('[data-on]')).toHaveText('D');
  await cmd(page, 'window.split').click();
  await expect(lower).toHaveCount(0);
  await cmd(page, 'view.headings').click();
  await expect(heads).toHaveCount(0);
  await cmd(page, 'view.headings').click();
  await cmd(page, 'view.ruler').click();
  await expect(across).toHaveCount(0);
  await cmd(page, 'view.ruler').click();
  await expect(across).toBeVisible();
  await cmd(page, 'view.normal').click();
  await expect(across).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('Hide leaves an empty frame, Unhide lists the hidden windows', async ({ context }) => {
  const a = await context.newPage();
  const b = await context.newPage();
  await open(a);
  await open(b);
  await expect(cmd(a, 'window.unhide')).toBeDisabled();
  await cmd(a, 'window.hide').click();
  await expect(a.getByTestId('sheet-work-area')).toBeHidden();
  await expect(cmd(a, 'window.hide')).toBeDisabled();
  await expect(a.getByTestId('window.switch-menu')).toBeDisabled();
  await expect(a.getByLabel('Name box')).toHaveValue('');
  await expect(cmd(a, 'view.pageLayout')).toBeDisabled();
  await expect(cmd(a, 'window.new')).toBeDisabled();
  await expect(cmd(a, 'window.split')).toBeDisabled();
  await expect(cmd(a, 'script.viewMacros')).toBeEnabled();
  await expect(a.getByRole('tablist', { name: 'Sheets' })).toHaveCount(0);
  // Shown again from the other window.
  await expect(cmd(b, 'window.unhide')).toBeEnabled();
  await cmd(b, 'window.unhide').click();
  await b.getByTestId('window-unhide-ok').click();
  await expect(a.getByTestId('sheet-work-area')).toBeVisible();
  await expect(cmd(b, 'window.unhide')).toBeDisabled();
  // …and from its own empty frame.
  await cmd(a, 'window.hide').click();
  await cmd(a, 'window.unhide').click();
  await expect(a.getByTestId('window-unhide-item')).toHaveCount(1);
  await a.getByTestId('window-unhide-ok').click();
  await expect(a.getByTestId('sheet-canvas')).toBeVisible();
});
