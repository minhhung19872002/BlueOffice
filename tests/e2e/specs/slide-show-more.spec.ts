import { expect, test, type Page } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation, runSlideCommand } from './slideRibbon';

/**
 * SLIDE-SHOW-001 / SLIDE-VIEW-001: narration that plays by itself, the scroll bar of a browsed
 * show, ink on the audience screen, folded sections kept in the file.
 */

const here = dirname(fileURLToPath(import.meta.url));
const corpus = (n: string) => join(here, '..', '..', 'corpus', 'slide', n);

async function openDeck(page: Page, path: string) {
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

test('a recorded narration plays without a click', async ({ page }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-rec-narration.pptx'));
  await page.keyboard.press('F5');
  const clip = page.getByTestId('media-audio');
  await expect(clip).toHaveCount(1);
  await expect(clip).toHaveAttribute('data-playing', 'true');
});

test('a show browsed in a window has a scroll bar through its slides', async ({ page }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  await page.getByRole('tab', { name: 'Trình chiếu' }).click();
  await runSlideCommand(page, 'show.setup');
  await page.getByTestId('setup-type-browse').check();
  await page.getByTestId('setup-scrollbar').check();
  await page.getByTestId('setup-ok').click();
  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  const bar = page.getByTestId('browse-scrollbar');
  await expect(stage).toHaveAttribute('data-slide', '0');
  await expect(bar).toHaveAttribute('data-at', '0');
  await bar.getByTestId('slide-next').click();
  await expect(stage).toHaveAttribute('data-slide', '1');
  await expect(bar).toHaveAttribute('data-at', '1');
  // The keyboard moves the bar too.
  await page.keyboard.press('ArrowRight');
  await expect(bar).toHaveAttribute('data-at', '2');
  await bar.getByTestId('slide-previous').click();
  await expect(stage).toHaveAttribute('data-slide', '1');
});

test('ink drawn by the presenter shows on the audience screen', async ({ page, context }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  await page.getByRole('tab', { name: 'Trình chiếu' }).click();
  const opened = context.waitForEvent('page');
  await page.locator('[data-command="show.audience"]').first().click();
  const audience = await opened;
  await expect(audience.getByTestId('show-stage')).toHaveAttribute('data-slide', '0', {
    timeout: 30_000,
  });
  await page.getByTestId('show-tool-pen').click();
  const box = (await page.getByTestId('show-surface').boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.3, box.y + box.height * 0.6);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.6, box.y + box.height * 0.7, { steps: 6 });
  await page.mouse.up();
  await expect(audience.getByTestId('show-ink')).toHaveAttribute('data-strokes', '1');
});

test('folded sections are folded again when the deck is opened', async ({ page }) => {
  await page.goto('/slide');
  await openDeck(page, corpus('slide-text-bullets.pptx'));
  const thumbs = page.locator('[data-testid^="thumb-"]');
  const all = await thumbs.count();
  await page.getByTestId('thumb-2').click();
  await runSlideCommand(page, 'section.add');
  await expect(page.getByTestId('section-header-2')).toBeVisible();
  await page.getByTestId('section-toggle-2').click();
  await expect(page.getByTestId('section-toggle-2')).toHaveAttribute('aria-expanded', 'false');
  await expect(thumbs).toHaveCount(1);

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const copy = join(tmpdir(), `bo-e2e-${Date.now()}-folded.pptx`);
  writeFileSync(copy, readFileSync(await (await download).path()));
  await openDeck(page, copy);
  await expect(page.getByTestId('section-toggle-2')).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByTestId('section-toggle-1')).toHaveAttribute('aria-expanded', 'true');
  await expect(thumbs).toHaveCount(1);
  await page.getByTestId('section-toggle-2').click();
  await expect(thumbs).toHaveCount(all);
});
