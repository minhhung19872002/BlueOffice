// A file that is only opened gets no new version; the first edit is saved by itself.
// Needs a short autosave period: COLLAB_AUTOSAVE=00:00:05 (a stack started with it).
import { expect, test } from '@playwright/test';
import { createFromCorpus, fileState, openAs } from '../collab/drive';

test.skip(!process.env.COLLAB_AUTOSAVE, 'needs COLLAB_AUTOSAVE=00:00:05');

for (const [file, name] of [
  ['doc/phase1-sample.docx', 'Chỉ mở.docx'],
  ['sheet/sst-1.xlsx', 'Chỉ mở.xlsx'],
  ['slide/slide-text-columns.pptx', 'Chỉ mở.pptx'],
] as const) {
  test(`${name}: opening saves nothing, an edit does`, async ({ browser }) => {
    const id = await createFromCorpus(file, name);
    const p = await openAs(browser, 'u1', id);
    const second = await openAs(browser, 'u2', id);
    // Longer than the autosave period and BlueSheet's own sync of the shape mode (4 s).
    await p.page.waitForTimeout(25_000);
    expect((await fileState(id)).versions).toHaveLength(1);

    if (name.endsWith('.docx')) {
      await p.frame
        .locator('.bo-page')
        .first()
        .click({ position: { x: 200, y: 130 } });
      await p.page.keyboard.insertText('Sửa');
    } else if (name.endsWith('.xlsx')) {
      const box = p.frame.getByLabel('Hộp tên');
      await box.click();
      await box.fill('H20');
      await box.press('Enter');
      await expect(p.frame.getByLabel('Ô đang nhập')).toBeFocused();
      await p.page.keyboard.type('Sửa');
      await p.page.keyboard.press('Enter');
    } else {
      await p.frame.locator('[role="tab"][data-tab="home"]').click();
      await p.frame.locator('[data-command="slide.new"]:visible').first().click();
    }
    await expect
      .poll(async () => (await fileState(id)).versions.length, { timeout: 30_000 })
      .toBe(2);
    await second.context.close();
    await p.context.close();
  });
}
