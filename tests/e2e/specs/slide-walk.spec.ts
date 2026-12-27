import { test, expect, type Page } from '../test';
import { appendFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation } from './slideRibbon';

// Pictures of every tab and every drop-down of BlueSlide, in English, with what is in them.
const here = dirname(fileURLToPath(import.meta.url));
const corpus = join(here, '..', '..', 'corpus', 'slide');
test.use({ viewport: { width: 1546, height: 882 } });
test.describe.configure({ retries: 0 });

const MAIN = ['Home', 'Insert', 'Draw', 'Design', 'Transitions', 'Animations', 'Slide Show', 'Record', 'Review', 'View', 'Help'];
const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, '');

async function walk(page: Page, only: (tab: string) => boolean, prefix = '') {
  const out = test.info().outputDir;
  mkdirSync(out, { recursive: true });
  const log = (s: string) => appendFileSync(join(out, 'inventory.txt'), `${s}\n`);
  const names = await page.locator('[role="tab"][data-tab]').allInnerTexts();
  log(`tabs: ${names.join(' | ')}`);
  for (const name of names.filter((n) => only(n.trim()))) {
    const tab = page.getByRole('tab', { name: name.trim(), exact: true }).first();
    await tab.click();
    await page.waitForTimeout(300);
    const id = prefix + slug(name);
    await page.screenshot({ path: join(out, `${id}.png`), animations: 'disabled' });
    log(`\n## ${name}`);
    log(
      await page.getByTestId('ribbon').evaluate((r) =>
        [...r.querySelectorAll('button, input, select, [role="group"]')]
          .map((e) => {
            const b = e.getBoundingClientRect();
            if (b.width === 0 || e.getAttribute('role') === 'tab') return '';
            const n = e.getAttribute('aria-label') ?? (e.textContent ?? '').slice(0, 40);
            const g = e.getAttribute('role') === 'group';
            const off = e.getAttribute('aria-disabled') === 'true' || (e as HTMLButtonElement).disabled;
            return `${g ? '\n[' : '  '}${n}${g ? ']' : ''} ${Math.round(b.width)}x${Math.round(b.height)}@${Math.round(b.x)},${Math.round(b.y)}${off ? ' off' : ''}${e.getAttribute('aria-pressed') === 'true' ? ' on' : ''}${e.getAttribute('aria-haspopup') ? ' menu' : ''}`;
          })
          .filter(Boolean)
          .join('\n'),
      ),
    );
    const drops = page.locator('[data-testid="ribbon"] button[aria-haspopup]:visible');
    const n = await drops.count();
    for (let i = 0; i < n; i++) {
      const d = drops.nth(i);
      if ((await d.getAttribute('aria-disabled')) === 'true') continue;
      const label = (await d.getAttribute('aria-label')) ?? `${i}`;
      if (/ribbon|share|account/i.test(label)) continue;
      try {
        await d.click({ timeout: 2000 });
        await page.waitForTimeout(350);
        const panel = page.locator('[data-bo-popover], [role="menu"], [role="dialog"]').last();
        if ((await panel.count()) === 0) continue;
        await page.screenshot({
          path: join(out, `${id}-${String(i).padStart(2, '0')}-${slug(label).slice(0, 24)}.png`),
          animations: 'disabled',
        });
        const box = await panel.boundingBox();
        log(`\n>> ${label} ${Math.round(box?.width ?? 0)}x${Math.round(box?.height ?? 0)}`);
        log((await panel.innerText({ timeout: 2000 })).replace(/\n+/g, ' | ').slice(0, 1500));
      } catch (e) {
        log(`!! ${label}: ${String(e).slice(0, 120)}`);
      }
      await page.keyboard.press('Escape');
      await page.waitForTimeout(60);
      if ((await page.locator('[role="dialog"]').count()) > 0) await page.keyboard.press('Escape');
    }
  }
}

async function open(page: Page, file: string) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/slide');
  await openPresentation(page, join(corpus, file));
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
}

for (const part of [0, 1]) {
  test(`main tabs ${part}`, async ({ page }) => {
    test.setTimeout(600_000);
    await open(page, 'slide-text-bullets.pptx');
    const mine = MAIN.filter((_, i) => i % 2 === part);
    await walk(page, (n) => mine.includes(n));
  });
}

for (const [file, prefix] of [
  ['slide-edit-arrange.pptx', 'shape-'],
  ['slide-images-crop.pptx', 'pic-'],
  ['slide-media-audio.pptx', 'audio-'],
  ['slide-media-video.pptx', 'video-'],
  ['slide-smartart-process.pptx', 'smart-'],
  ['slide-tables-basic.pptx', 'table-'],
] as const) {
  test(`context ${prefix}`, async ({ page }) => {
    test.setTimeout(600_000);
    await open(page, file);
    const stage = page.getByTestId('slide-overlay');
    const b = (await stage.boundingBox())!;
    await page.mouse.click(b.x + b.width - 4, b.y + b.height - 4);
    await page.keyboard.press('Tab');
    await page.waitForTimeout(500);
    await walk(page, (n) => !MAIN.includes(n) && n !== 'File', prefix);
  });
}
