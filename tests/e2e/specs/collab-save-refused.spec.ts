// A save the storage refuses is never shown as saved (docs/wopi-bluedrive.md §7): the user is
// told, the edits stay on the screen and can be downloaded. A file that is only opened gets no
// new version, and a view-only workbook shows its cells.
import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';
import {
  createFromCorpus,
  fileState,
  hostCommand,
  openAs,
  setPerms,
  zipEntry,
  type Participant,
} from '../collab/drive';

const NONE = { view: false, comment: false, edit: false, share: false, download: false };

const cases = [
  {
    app: 'BlueDoc',
    file: 'doc/phase1-sample.docx',
    name: 'Thu quyền.docx',
    part: 'word/document.xml',
    async edit(p: Participant) {
      const page = p.frame.locator('.bo-page').first();
      await page.click({ position: { x: 200, y: 130 } });
      await p.page.keyboard.insertText('CHUALUU');
    },
  },
  {
    app: 'BlueSheet',
    file: 'sheet/sst-1.xlsx',
    name: 'Thu quyền.xlsx',
    part: 'xl/sharedStrings.xml',
    async edit(p: Participant) {
      await expect(p.frame.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
      const box = p.frame.getByLabel('Hộp tên');
      await box.click();
      await box.fill('H20');
      await box.press('Enter');
      await expect(p.frame.getByLabel('Ô đang nhập')).toBeFocused();
      await p.page.keyboard.type('CHUALUU');
      await p.page.keyboard.press('Enter');
    },
  },
  {
    app: 'BlueSlide',
    file: 'slide/slide-text-columns.pptx',
    name: 'Thu quyền.pptx',
    part: null,
    async edit(p: Participant) {
      await p.frame.locator('[role="tab"][data-tab="home"]').click();
      await p.frame.locator('[data-command="slide.new"]:visible').first().click();
    },
  },
];

for (const c of cases) {
  test(`${c.app}: a save after access was lost is reported and the edits can be downloaded`, async ({
    browser,
  }) => {
    const id = await createFromCorpus(c.file, c.name);
    const p = await openAs(browser, 'u2', id);
    await c.edit(p);
    await setPerms(id, 'u2', NONE);
    const saved = await hostCommand(p, 'save').then(
      () => true,
      () => false,
    );
    expect(saved).toBe(false);
    expect((await fileState(id)).versions).toHaveLength(1);

    const banner = p.frame.getByTestId('hosted-banner');
    await expect(banner).toBeVisible();
    await expect(banner).toContainText(/[Cc]hưa (được )?lưu/);
    const [download] = await Promise.all([
      p.page.waitForEvent('download'),
      p.frame.getByTestId('hosted-download-copy').click(),
    ]);
    expect(download.suggestedFilename()).toBe(c.name);
    const bytes = readFileSync(await download.path());
    if (c.part) expect(zipEntry(bytes, c.part)?.toString('utf8')).toContain('CHUALUU');
    else expect(zipEntry(bytes, 'ppt/slides/slide2.xml')).not.toBeNull();
    expect(p.errors).toEqual([]);
    await p.context.close();
  });
}

test('a view-only workbook shows its cells', async ({ browser }) => {
  const id = await createFromCorpus('sheet/sst-1.xlsx', 'Chỉ xem.xlsx');
  const p = await openAs(browser, 'u3', id);
  await expect(p.frame.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  expect(p.errors).toEqual([]);
  await p.context.close();
});
