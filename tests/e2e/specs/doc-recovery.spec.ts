import { expect, test, type Page } from '@playwright/test';

// Restoring an AutoRecover copy never takes the place of a changed document.

async function newDocument(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1500, height: 782 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

test('a restored document opens beside a changed one, AutoRecovered until it is saved', async ({
  page,
  context,
}) => {
  test.setTimeout(120_000);
  // An earlier session that ended without saving.
  await newDocument(page);
  await page.keyboard.insertText('Draft kept by autosave');
  await expect(page.getByTestId('status-info')).toHaveText(/^Autosaved/, { timeout: 30_000 });
  await page.reload();
  await expect(page.getByTestId('recovery')).toHaveCount(1, { timeout: 30_000 });
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('Typed in the new document');
  await expect(page.getByTestId('status-info')).toHaveText(/^Autosaved/, { timeout: 30_000 });

  const opened = context.waitForEvent('page');
  await page.getByTestId('recovery').getByText('Restore', { exact: true }).click();
  const other = await opened;
  await expect(other.getByTestId('save-state')).toHaveText('AutoRecovered', { timeout: 60_000 });
  await expect(other.getByTestId('doc-a11y-mirror')).toContainText('Draft kept by autosave');
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Typed in the new document');
  const download = other.waitForEvent('download');
  await other.keyboard.press('Control+s');
  await download;
  await expect(other.getByTestId('save-state')).toHaveText('Saved');
  // The text typed beside it is still kept: it is offered when this window ends too.
  await page.bringToFront();
  await page.reload();
  await expect(page.getByTestId('recovery')).toHaveCount(1, { timeout: 30_000 });
  await page.getByTestId('recovery').getByText('Restore', { exact: true }).click();
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Typed in the new document');
  await expect(page.getByTestId('save-state')).toHaveText('AutoRecovered');
  expect(context.pages()).toHaveLength(2);
});

test('no room for a recovery copy: it is said, the last one stays, and typing goes on', async ({
  page,
}, info) => {
  test.setTimeout(120_000);
  // The browser's store as it answers when the disk is full.
  await page.addInitScript(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (this: IDBObjectStore, ...args) {
      if ((window as { noRoom?: boolean }).noRoom)
        throw new DOMException('no room', 'QuotaExceededError');
      return put.apply(this, args);
    };
  });
  await newDocument(page);
  await page.keyboard.insertText('Kept. ');
  await expect(page.getByTestId('status-info')).toHaveText(/^Autosaved/, { timeout: 30_000 });
  await page.evaluate(() => ((window as { noRoom?: boolean }).noRoom = true));
  await page.keyboard.insertText('Not kept. ');
  const notice = page.getByTestId('copy-failed');
  await expect(notice).toContainText('no room on the disk', { timeout: 30_000 });
  await expect(notice).toContainText(/The copy from .+ is still there/);
  await page.keyboard.insertText('Typed on.');
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Kept. Not kept. Typed on.');
  await info.attach('no-room', { body: await page.screenshot(), contentType: 'image/png' });
  await page.evaluate(() => ((window as { noRoom?: boolean }).noRoom = false));
  await expect(notice).toHaveCount(0, { timeout: 30_000 });
  await page.reload();
  await expect(page.getByTestId('recovery')).toHaveCount(1, { timeout: 30_000 });
  await page.getByTestId('recovery').getByText('Restore', { exact: true }).click();
  await expect(page.getByTestId('doc-a11y-mirror')).toContainText('Typed on.');
});
