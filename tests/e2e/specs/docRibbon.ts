import type { Locator, Page } from '@playwright/test';

/** BlueDoc commands in the menu of a ribbon button: command → [button, its group]. */
const MENU_OF: Record<string, [string, string]> = {
  'design.themeFile': ['design.themes', 'documentFormatting'],
  'design.saveThemeFile': ['design.themes', 'documentFormatting'],
  'table.draw': ['insert.table', 'tables'],
  'table.deleteCells': ['table.delete', 'rowsCols'],
  'object.insert': ['insert.objectMenu', 'text'],
  'equation.dialog': ['insert.equation', 'symbols'],
  'insert.screenshot': ['insert.screenshotMenu', 'illustrations'],
  'insert.screenClipping': ['insert.screenshotMenu', 'illustrations'],
  'insert.textFromFile': ['insert.objectMenu', 'text'],
  'layout.margins': ['layout.marginsMenu', 'pageSetup'],
  'layout.portrait': ['layout.orientationMenu', 'pageSetup'],
  'layout.landscape': ['layout.orientationMenu', 'pageSetup'],
  'layout.columns': ['layout.columnsMenu', 'pageSetup'],
  'mailings.newList': ['mailings.selectRecipients', 'mergeData'],
  'mailings.wizard': ['mailings.start', 'mergeData'],
  'mailings.finishEmail': ['mailings.finish', 'mergeFinish'],
  'references.removeToc': ['references.insertToc', 'toc'],
  'references.customToc': ['references.insertToc', 'toc'],
  'review.spelling': ['review.spellingDialog', 'proofing'],
  'review.deleteAllComments': ['review.deleteComment', 'comments'],
  'review.pane': ['review.reviewingPane', 'markup'],
  'review.acceptAll': ['review.accept', 'tracking'],
  'review.rejectAll': ['review.reject', 'tracking'],
  'file.protect': ['review.protectMenu', 'protect'],
  'review.compare': ['review.compareMenu', 'compare'],
  'review.combine': ['review.compareMenu', 'compare'],
  'review.sources.both': ['review.compareMenu', 'compare'],
  'review.language': ['review.languageMenu', 'language'],
  'script.viewMacros': ['script.editor', 'macros'],
  'script.convertVba': ['script.editor', 'macros'],
};

/** Commands in groups the ribbon folds before the others: command → its group. */
const FOLDS: Record<string, string> = {
  'review.newComment': 'comments',
  'review.deleteComment': 'comments',
  'review.comments': 'comments',
  'review.trackChanges': 'tracking',
  'review.accept': 'tracking',
};

/** Opens the menu of ribbon button `button` (first its group, when the ribbon collapsed it). */
export async function openDocMenu(page: Page, button: string, group: string): Promise<void> {
  const trigger = page.getByTestId(`${button}-menu`).first();
  const collapsed = page.getByTestId(`ribbon-group-${group}`);
  await trigger.or(collapsed).first().waitFor();
  if (!(await trigger.isVisible())) await collapsed.click();
  // A collapsed group lists the entries of its plain menus itself.
  if (await trigger.isVisible()) await trigger.click();
}

/** Opens group `group` of the open ribbon tab when the ribbon folded it into one button. */
export async function unfoldGroup(page: Page, group: string): Promise<void> {
  const folded = page.getByTestId(`ribbon-group-${group}`);
  await page.locator(`[role="tabpanel"][data-state="active"] [data-group="${group}"]`).waitFor();
  if (await folded.isVisible()) await folded.click();
}

/** The button of command `id` on the open ribbon tab, its menu opened when it is in one. */
export async function docCommand(page: Page, id: string): Promise<Locator> {
  const at = MENU_OF[id];
  if (at) await openDocMenu(page, at[0], at[1]);
  const command = page.locator(`[data-command="${id}"]:visible`).first();
  if (FOLDS[id] && !(await command.isVisible())) await unfoldGroup(page, FOLDS[id]);
  return command;
}

/** Runs command `id` of the open ribbon tab. */
export async function runDocCommand(page: Page, id: string): Promise<void> {
  await (await docCommand(page, id)).click();
}

/** Insert › Table: a table of `cols` × `rows` from the size grid (the Insert tab is open). */
export async function insertDocTable(page: Page, cols = 3, rows = 3): Promise<void> {
  await openDocMenu(page, 'insert.table', 'tables');
  await page.getByTestId('table-grid').locator(`[data-cell="${cols}x${rows}"]`).click();
}
