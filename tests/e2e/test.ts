import { test as base } from '@playwright/test';

export * from '@playwright/test';

/**
 * `test` of the specs that pick files. The browser hands its file dialogs to the test only while
 * somebody listens on the page, and `waitForEvent('filechooser')` asks for that without waiting
 * for the answer: a click or a key right after it can open a dialog nobody hears of. Here every
 * page of the test's context is listened to from the start, so each dialog arrives.
 */
export const test = base.extend({
  context: async ({ context }, run) => {
    context.on('page', (page) => {
      page.on('filechooser', () => undefined);
    });
    await run(context);
  },
});
