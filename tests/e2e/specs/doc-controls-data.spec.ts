import { expect, test, type Page } from '@playwright/test';
import { unfoldGroup } from './docRibbon';

// DOC-CC-002: a content control bound to an XML node follows the node and writes it back.
// DOC-FORM-001: the shading of legacy form fields is a setting of the document.
// DOC-BB-001: an AutoText entry is suggested while its name is typed.

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`);

async function newDocument(page: Page) {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

test('a control bound to an XML node is filled from it and writes it back', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await newDocument(page);
  await page.getByRole('tab', { name: 'Nhà phát triển' }).click();
  await cmd(page, 'insert.control').click();
  await page.getByTestId('control-kind').selectOption('text');
  await page.getByTestId('control-ok').click();
  await expect(page.getByTestId('control-bar')).toBeVisible();
  await cmd(page, 'insert.xmlMapping').click();
  await page.getByTestId('xml-mapping-paste').click();
  await page
    .getByTestId('xml-mapping-paste-text')
    .fill('<hopDong><ben>Công ty Sao Xanh</ben></hopDong>');
  await page.getByTestId('xml-mapping-add-pasted').click();
  const node = page.getByTestId('xml-mapping-node').filter({ hasText: 'ben' }).last();
  await node.click();
  await expect(page.getByTestId('status-words')).toHaveText(/(^|\/ )4 từ$/);
  // The node's new value shows in the document.
  await node.click();
  await page.getByTestId('xml-mapping-value').fill('Liên danh');
  await page.getByTestId('xml-mapping-set-value').click();
  await expect(page.getByTestId('status-words')).toHaveText(/(^|\/ )2 từ$/);
  await expect(node).toContainText('Liên danh');
  await page.getByTestId('xml-mapping-unbind').click();
  await expect(page.getByTestId('xml-mapping-unbind')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('a repeating section follows the nodes of a data part', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await newDocument(page);
  const words = page.getByTestId('status-words');
  const node = (name: string) => page.getByTestId('xml-mapping-node').filter({ hasText: name });
  await page.getByRole('tab', { name: 'Nhà phát triển' }).click();
  await cmd(page, 'insert.control').click();
  await page.getByTestId('control-kind').selectOption('repeatingSection');
  await page.getByTestId('control-ok').click();
  await expect(page.getByTestId('control-bar')).toBeVisible();
  await cmd(page, 'insert.control').click();
  await page.getByTestId('control-kind').selectOption('text');
  await page.getByTestId('control-ok').click();
  await cmd(page, 'insert.xmlMapping').click();
  await page.getByTestId('xml-mapping-paste').click();
  await page
    .getByTestId('xml-mapping-paste-text')
    .fill(
      '<don><dong><ten>Bút</ten></dong><dong><ten>Vở</ten></dong><dong><ten>Mực</ten></dong></don>',
    );
  await page.getByTestId('xml-mapping-add-pasted').click();
  // The element with children goes to the section, though the cursor is in the text control.
  await node('dong').first().click();
  await expect(page.getByTestId('xml-mapping-error')).toHaveCount(0);
  // Its value goes to the text control, in each of the three items.
  await node('ten').first().click();
  await expect(words).toHaveText(/(^|\/ )3 từ$/);
  // A new item brings a node with it, and undo takes it away.
  await page.getByTestId('control-add-item').click();
  await expect(node('ten')).toHaveCount(4);
  await page.keyboard.press('Control+z');
  await expect(node('ten')).toHaveCount(3);
  expect(errors).toEqual([]);
});

test('form field shading is switched off and on', async ({ page }) => {
  await newDocument(page);
  await page.getByRole('tab', { name: 'Nhà phát triển' }).click();
  await unfoldGroup(page, 'formFields');
  const button = cmd(page, 'insert.formShading');
  await expect(button).toHaveAttribute('aria-pressed', 'true');
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'true');
});

test('typing the name of an AutoText entry suggests it; Enter inserts it', async ({ page }) => {
  await newDocument(page);
  const words = page.getByTestId('status-words');
  const tip = page.getByTestId('autotext-tip');
  await page.keyboard.type('Kính g');
  await expect(tip).toContainText('Kính gửi');
  // Esc drops it: Enter is then a new paragraph and the text stays.
  await page.keyboard.press('Escape');
  await expect(tip).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect(words).toHaveText('2 từ');
  await page.keyboard.type('căn c');
  await expect(tip).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(tip).toHaveCount(0);
  await expect(words).not.toHaveText('4 từ');
  await page.keyboard.press('Control+z');
  await expect(words).toHaveText('4 từ');
  // Any other key hides a suggestion.
  await page.keyboard.press('Enter');
  await page.keyboard.type('quốc h');
  await expect(tip).toBeVisible();
  await page.keyboard.type('x');
  await expect(tip).toHaveCount(0);
});
