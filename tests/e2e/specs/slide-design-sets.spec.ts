import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { readZip } from './zip';

/**
 * Themes with their variants, colour and font sets of one's own (kept in the file), the layouts of
 * a new presentation, times on the ribbon and the branches of an organisation chart in BlueSlide.
 */

test.use({ viewport: { width: 1920, height: 1080 } });

const tab = (page: Page, name: string) => page.getByRole('tab', { name, exact: true }).click();
const command = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

async function newDeck(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(page.getByTestId('slide-status')).toHaveText('Slide 1 of 1');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

/** The picture goes into the report: looks are checked by eye. */
async function picture(page: Page, name: string) {
  const body = await page.screenshot({ animations: 'disabled' });
  await test.info().attach(name, { body, contentType: 'image/png' });
}

async function part(page: Page, name: string): Promise<string> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const zip = readZip(readFileSync(await (await download).path()));
  return zip.get(name)?.toString('utf8') ?? '';
}

test('a new presentation offers the usual layouts with their placeholders', async ({ page }) => {
  await newDeck(page);
  await page.getByTestId('slide.layout-menu').click();
  const tiles = page.locator('[data-command^="design.layout."]:visible');
  await expect(tiles).toHaveCount(11);
  await expect(tiles.nth(1).locator('svg, canvas, img, span').first()).toBeVisible();
  await picture(page, 'layouts');
  await page.keyboard.press('Escape');
  const master = await part(page, 'ppt/slideMasters/slideMaster1.xml');
  for (const kind of ['dt', 'ftr', 'sldNum']) expect(master).toContain(`type="${kind}"`);
});

test('colours of a variant, colours and fonts of one’s own', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Design');
  await page.getByTestId('design.themes-gallery').click();
  await expect(page.locator('[data-command^="design.theme."]:visible')).not.toHaveCount(0);
  await picture(page, 'themes');
  await page.keyboard.press('Escape');
  await page.getByTestId('design.colorsMenu-menu').click();
  await expect(page.locator('[data-command^="design.colors."]:visible')).toHaveCount(21);
  await picture(page, 'colours');
  await page.locator('[data-command="design.customizeColors"]:visible').first().click();
  const dialog = page.getByTestId('theme-colors-dialog');
  await expect(dialog).toBeVisible();
  await picture(page, 'customize-colours');
  await dialog.getByTestId('theme-set-name').fill('House colours');
  await dialog.getByTestId('theme-set-save').click();
  await expect(dialog).toHaveCount(0);
  await page.getByTestId('design.fontsMenu-menu').click();
  await picture(page, 'fonts');
  await page.locator('[data-command="design.customizeFonts"]:visible').first().click();
  const fonts = page.getByTestId('theme-fonts-dialog');
  await picture(page, 'customize-fonts');
  await fonts.getByTestId('theme-font-major').fill('Caladea');
  await fonts.getByTestId('theme-set-name').fill('House fonts');
  await fonts.getByTestId('theme-set-save').click();
  await expect(fonts).toHaveCount(0);
  const theme = await part(page, 'ppt/theme/theme1.xml');
  expect(theme).toContain('<a:clrScheme name="House colours"');
  expect(theme).toMatch(
    /<a:fontScheme name="House fonts"><a:majorFont><a:latin typeface="Caladea"/,
  );
  // The sets stay in the menus of this device.
  await page.getByTestId('design.colorsMenu-menu').click();
  await expect(page.locator('[data-command^="design.customColors."]:visible')).not.toHaveCount(0);
});

test('the variants of the standard theme have colours of their own', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Design');
  const pick = async (id: string) => {
    await page.getByTestId('design.variants-menu').click();
    if (id === 'dark') await picture(page, 'variants');
    await page.locator(`[data-command="design.ground.${id}"]:visible`).last().click();
  };
  await pick('dark');
  expect(await part(page, 'ppt/theme/theme1.xml')).toContain(
    '<a:clrScheme name="BlueOffice Orchid"',
  );
  await pick('light');
  expect(await part(page, 'ppt/theme/theme1.xml')).toContain('<a:clrScheme name="BlueSlide"');
});

test('times on the ribbon have two digits after the point', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Transitions');
  await page.locator('[data-command="transition.fade"]:visible').first().click();
  const time = page.getByTestId('ribbon-transition-duration');
  await expect(time).toHaveValue(/^\d\d\.\d\d$/);
  await time.fill('2');
  await time.press('Enter');
  await expect(time).toHaveValue('02.00');
  await time.press('ArrowUp');
  await expect(time).toHaveValue('02.25');
  await picture(page, 'times');
});

test('colourings and looks of a diagram', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Insert');
  await command(page, 'insert.smartart').click();
  const dialog = page.getByTestId('smartart-dialog');
  await dialog.getByTestId('smartart-layout-process').check();
  await dialog.getByTestId('smartart-text').fill('Plan\nBuild\nTest\nShip');
  await dialog.getByTestId('smartart-ok').click();
  await expect(dialog).toHaveCount(0);
  await tab(page, 'Smart Diagram');
  // The styles stand beside the button, in the height of the other tabs.
  const top = async (id: string) => (await page.getByTestId(id).boundingBox())?.y ?? 0;
  const apart = (await top('smartart-styles-menu')) - (await top('smartart.colors-menu'));
  expect(Math.abs(apart)).toBeLessThan(30);
  await page.getByTestId('smartart.colors-menu').click();
  const colours = page.getByTestId('smartart-colors-list');
  await expect(colours.locator('img')).toHaveCount(44);
  await picture(page, 'diagram-colours');
  await page.getByTestId('smartart-colors-list-accent2Range').click();
  await page.getByTestId('smartart-styles-menu').click();
  const looks = page.getByTestId('smartart-styles-list');
  await expect(looks.locator('img')).toHaveCount(15);
  await picture(page, 'diagram-looks');
  await page.getByTestId('smartart-styles-list-bevel').click();
  await expect(looks).toHaveCount(0);
  await picture(page, 'diagram-bevel');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const zip = readZip(readFileSync(await (await download).path()));
  const xml = (start: string) => {
    const name = [...zip.keys()].find((n) => n.startsWith(`ppt/diagrams/${start}`));
    return name ? (zip.get(name)?.toString('utf8') ?? '') : '';
  };
  expect(xml('drawing')).toMatch(/<a:schemeClr val="accent2">.*<a:bevelT /);
  expect(xml('colors')).toContain('colors/accent2Range"');
  expect(xml('quickStyle')).toContain('quickstyle/bevel"');
});

test('the branch of an organisation chart', async ({ page }) => {
  await newDeck(page);
  await tab(page, 'Insert');
  await command(page, 'insert.smartart').click();
  const dialog = page.getByTestId('smartart-dialog');
  await dialog.getByTestId('smartart-layout-hierarchy').check();
  await picture(page, 'diagram-library');
  await dialog.getByTestId('smartart-text').fill('Head\n\tOne\n\tTwo\n\tThree\n\tFour');
  await dialog.getByTestId('smartart-ok').click();
  await expect(dialog).toHaveCount(0);
  await tab(page, 'Smart Diagram');
  await command(page, 'smartart.textPane').click();
  await page.getByTestId('smartart-pane').locator('input').first().focus();
  await page.getByTestId('smartart.branch-menu').click();
  await picture(page, 'branch-menu');
  const mark = page.getByTestId('smartart-node-selection');
  const before = (await mark.boundingBox())?.width ?? 0;
  await page.locator('[data-command="smartart.branch.both"]:visible').click();
  // The children go below each other: wider boxes, and the mark goes with its shape.
  await expect
    .poll(async () => (await mark.boundingBox())?.width ?? 0)
    .toBeGreaterThan(1.5 * before);
  await expect
    .poll(async () => part(page, 'ppt/diagrams/data1.xml'))
    .toContain('<dgm:hierBranch val="hang"/>');
  await picture(page, 'branch-both');
});
