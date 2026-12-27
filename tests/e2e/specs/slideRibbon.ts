import type { Locator, Page } from '@playwright/test';

/** BlueSlide commands in the menu of a ribbon button: command → button. */
const MENU_OF: Record<string, string> = {
  'slide.duplicate': 'slide.new',
  'slide.fromOutline': 'slide.new',
  'slide.reuse': 'slide.new',
  'slide.delete': 'slide.new',
  'slide.hide': 'slide.new',
  'slide.moveUp': 'slide.new',
  'slide.moveDown': 'slide.new',
  'slide.copy': 'slide.new',
  'slide.cut': 'slide.new',
  'slide.paste': 'slide.new',
  'section.add': 'slide.section',
  'section.moveDown': 'slide.section',
  'insert.rect': 'insert.shapes',
  'insert.ellipse': 'insert.shapes',
  'insert.arrow': 'insert.shapes',
  'insert.triangle': 'insert.shapes',
  'insert.actionButtons': 'insert.action',
  'insert.zoom.summary': 'insert.zoom',
  'insert.zoom.section': 'insert.zoom',
  'insert.zoom.slide': 'insert.zoom',
  'link.remove': 'insert.link',
  'anim.drawPath': 'anim.addMenu',
  'show.linkCustom': 'show.customShows',
  'show.recordFromStart': 'show.recordFromCurrent',
  'show.recordSlide': 'show.recordFromCurrent',
  'section.collapseAll': 'slide.section',
  'section.expandAll': 'slide.section',
  'show.clearRecordingAll': 'show.recordFromCurrent',
  'show.clearTimingAll': 'show.recordFromCurrent',
  'show.captionSettings': 'show.captions',
  'script.editor': 'script.menu',
};

/** Those a step further, beside an entry of that menu. */
const BESIDE: Record<string, string> = {
  'show.clearRecordingAll': 'clear',
  'show.clearTimingAll': 'clear',
};

/** Commands of the title bar, and those of File › Export. */
const TITLE_BAR = new Set(['file.save', 'edit.undo', 'edit.redo']);
const FILE_EXPORT = new Set(['file.exportPng', 'file.exportVideo', 'design.saveThemeFile']);

/** The button of command `id` on the open ribbon tab, its menu opened when it is in one. */
export async function slideCommand(page: Page, id: string): Promise<Locator> {
  if (TITLE_BAR.has(id)) return page.locator(`[data-command="qat:${id}"]`);
  if (FILE_EXPORT.has(id)) {
    await page.getByTestId('file-tab').click();
    const screen = page.getByTestId('backstage');
    await screen.getByRole('button', { name: /^(Xuất|Export)$/ }).click();
    return screen.locator(`[data-command="${id}"]`);
  }
  const menu = MENU_OF[id];
  if (!menu) return page.locator(`[data-command="${id}"]`).first();
  const panel = page.getByTestId(`${menu}-menu-panel`);
  if ((await panel.count()) === 0) await page.getByTestId(`${menu}-menu`).first().click();
  const beside = BESIDE[id];
  if (beside) {
    await panel.locator(`[data-flyout="${beside}"]`).click();
    return page.locator(`[data-flyout="${id}"]`).last();
  }
  return panel.locator(`[data-command="${id}"]`).first();
}

/** Runs command `id` of the open ribbon tab. */
export async function runSlideCommand(page: Page, id: string): Promise<void> {
  await (await slideCommand(page, id)).click();
}

/**
 * Opens a presentation: the button of the empty window, or File › Open once one is open.
 */
export async function openPresentation(page: Page, path: string): Promise<void> {
  if ((await page.getByTestId('slide-overlay').count()) === 0) {
    const chooser = page.waitForEvent('filechooser');
    await page.getByRole('button', { name: 'Mở', exact: true }).click();
    await (await chooser).setFiles(path);
    return;
  }
  await page.getByTestId('file-tab').click();
  await page
    .getByRole('navigation', { name: 'Tệp' })
    .getByRole('button', { name: 'Mở', exact: true })
    .click();
  const chooser = page.waitForEvent('filechooser');
  await page.locator('[data-testid="backstage"] [data-command="file.open"]').click();
  await (await chooser).setFiles(path);
}
