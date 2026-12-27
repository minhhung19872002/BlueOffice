import { expect, test, type Page } from '../test';
import { openDocMenu, unfoldGroup } from './docRibbon';
import { documentXml, save } from './docShapes';

// References tab: the table of contents updates from its own frame; the Cross-reference
// window lists headings and stays open; footnote text goes on being laid out as it is typed.

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`);
const mirror = (page: Page) => page.getByTestId('doc-a11y-mirror');

test('contents update from their frame; cross-references to a heading', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Pham vi');
  await page.keyboard.press('Control+Alt+1');
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Enter');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Control+Shift+n');

  await page.getByRole('tab', { name: 'Tham chiếu' }).click();
  await openDocMenu(page, 'references.insertToc', 'toc');
  await page.locator('[data-toc-design]').first().click();
  await expect(mirror(page)).toContainText(/Pham vi\s+Pham vi/);

  // The caret in the table: its frame has the button, no floating bar.
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('ArrowDown');
  await expect(page.getByTestId('control-frame')).toBeVisible();
  await expect(page.getByTestId('control-bar')).toHaveCount(0);
  await page.getByTestId('control-frame-action').click();
  await expect(page.getByTestId('toc-update')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('toc-update')).toHaveCount(0);

  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await page.keyboard.insertText('Xem ');
  await unfoldGroup(page, 'captions');
  await cmd(page, 'references.crossReference').first().click();
  const dlg = page.getByTestId('crossref-dialog');
  await dlg.getByTestId('crossref-type').selectOption('heading');
  await expect(dlg.getByTestId('crossref-target').locator('option')).toHaveText(['Pham vi']);
  await dlg.getByTestId('crossref-insert').click();
  // Still open, for the next one: where the heading is.
  await expect(dlg.getByTestId('crossref-close')).toHaveText('Đóng');
  await dlg.getByTestId('crossref-part').selectOption('position');
  await dlg.getByTestId('crossref-insert').click();
  await dlg.getByTestId('crossref-close').click();
  await expect(dlg).toHaveCount(0);
  const xml = documentXml(await save(page));
  const refs = [...xml.matchAll(/w:instr="\s*(REF [^"]*?)\s*"/g)].map((m) => m[1]);
  expect(refs).toHaveLength(2);
  expect(refs[0]).toMatch(/^REF _Ref\d+ \\h$/);
  expect(refs[1]).toMatch(/^REF _Ref\d+ .*\\p/);
  expect(errors).toEqual([]);
});
