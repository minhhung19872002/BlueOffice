import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runDocCommand } from './docRibbon';

// DOC-REVIEW-001: reply in a comment's balloon. DOC-LIST-001: the multilevel list dialog
// opens with the list at the caret. DOC-STYLE-001: a table style changes part by part.
// CORE-PRINT-001: print the selection. New dialogs pass axe (WCAG 2.2 AA).

const corpus = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'corpus', 'doc');
const page1 = (page: Page) => page.locator('.bo-page[data-page="1"]');

async function newDocument(page: Page) {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

async function accessible(page: Page, include: string) {
  await page.waitForTimeout(150);
  const r = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .exclude('canvas')
    .include(include)
    .analyze();
  expect(r.violations.map((v) => `${v.id}: ${v.nodes[0]?.target.join(' ')}`)).toEqual([]);
}

test('a comment is answered in its balloon', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Hợp đồng số 1');
  await page.keyboard.press('Control+a');
  await page.getByRole('tab', { name: 'Xem lại' }).click();
  await runDocCommand(page, 'review.newComment');
  await page.getByTestId('comment-input').fill('Làm rõ');
  await page.getByTestId('comment-add').click();
  await runDocCommand(page, 'review.comments');
  await expect(page.getByTestId('comments-pane')).toHaveCount(0);
  await page1(page).getByTestId('markup-balloon').click();
  const thread = page.getByTestId('balloon-thread');
  await expect(thread).toContainText('Làm rõ');
  await accessible(page, '[data-testid="balloon-thread"]');
  await thread.getByTestId('comment-reply-input').fill('Đã rõ');
  await thread.getByTestId('comment-reply-input').press('Control+Enter');
  await expect(thread.getByTestId('comment-reply')).toHaveCount(1);
  await expect(thread.getByTestId('comment-reply')).toContainText('Đã rõ');
  await page.keyboard.press('Escape');
  await expect(thread).toHaveCount(0);
});

test('the multilevel list dialog opens with the list at the caret', async ({ page }) => {
  await newDocument(page);
  const open = async () => {
    await page.getByTestId('multilevel-list').click();
    await page.locator('[data-command="format.defineList"]:visible').click();
    await expect(page.getByTestId('define-list-dialog')).toBeVisible();
  };
  await page.keyboard.insertText('Mục');
  await open();
  await page.getByTestId('list-text').fill('Điều %1:');
  await page.getByTestId('list-suffix').selectOption('space');
  await page.getByTestId('list-align').selectOption('right');
  await page.getByTestId('define-list-ok').click();
  await expect(page.getByTestId('define-list-dialog')).toHaveCount(0);
  await open();
  await expect(page.getByTestId('list-text')).toHaveValue('Điều %1:');
  await expect(page.getByTestId('list-suffix')).toHaveValue('space');
  await expect(page.getByTestId('list-align')).toHaveValue('right');
  await accessible(page, '[data-testid="define-list-dialog"]');
});

test('a table style changes part by part from the Styles pane', async ({ page }) => {
  await page.goto('/doc');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Mở tệp từ máy' }).click();
  await (await chooser).setFiles(join(corpus, 'blocks-01-autotext.docx'));
  await expect(page1(page)).toHaveAttribute('data-rendered', 'true');
  await page.keyboard.press('Control+Alt+Shift+S');
  const pane = page.getByTestId('styles-pane');
  await expect(pane).toBeVisible();
  const modify = pane.getByTestId('styles-others').getByTestId('other-style-modify').first();
  await modify.click();
  await page.getByTestId('table-part').selectOption('firstRow');
  await page.getByTestId('table-part-size').fill('20');
  await accessible(page, '[role="dialog"]');
  await page.getByTestId('table-style-ok').click();
  await expect(page.getByTestId('table-style-ok')).toHaveCount(0);
  await modify.click();
  await page.getByTestId('table-part').selectOption('firstRow');
  await expect(page.getByTestId('table-part-size')).toHaveValue('20');
});

test('print: only the selected text', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Một');
  await page.keyboard.press('Control+Enter');
  await page.keyboard.insertText('Hai');
  await expect(page.locator('.bo-page')).toHaveCount(2);
  await page.keyboard.press('Shift+Home');
  await page.keyboard.press('Control+p');
  const count = page.getByTestId('print-preview-count');
  await expect(count).toContainText('2');
  await page.getByTestId('print-pages').click();
  await page.getByTestId('print-pages-selection').click();
  await expect(count).not.toContainText('2');
  await expect(page.getByTestId('print-preview-canvas')).toBeVisible();
});
