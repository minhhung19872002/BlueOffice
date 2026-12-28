import { expect, test, type Download, type Page } from '../test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation, runSlideCommand } from './slideRibbon';

const here = dirname(fileURLToPath(import.meta.url));
const corpus = join(here, '..', '..', 'corpus', 'slide');
const bullets = join(corpus, 'slide-text-bullets.pptx');
const video = join(corpus, 'slide-media-video.pptx');
const outDir = join(here, '..', '..', 'fidelity', 'output');

/** The Animation Pane, from its button: no tab opens it. */
async function openPane(page: Page) {
  await page.getByRole('tab', { name: 'Hiệu ứng', exact: true }).click();
  if (!(await page.getByTestId('anim-pane').isVisible()))
    await page.getByRole('button', { name: 'Ngăn hiệu ứng' }).first().click();
  await expect(page.getByTestId('anim-pane')).toBeVisible();
}

async function openDeck(page: Page, path: string) {
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

/** Save with Ctrl+S and open the downloaded deck again. */
async function saveAndReopen(page: Page, name: string): Promise<string> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const saved = await (await download).path();
  const copy = join(tmpdir(), `bo-e2e-${Date.now()}-${name}`);
  writeFileSync(copy, readFileSync(saved));
  await openDeck(page, copy);
  await expect(page.getByTestId('status-modified')).toHaveCount(0);
  return copy;
}

async function clickSlide(page: Page, fx: number, fy: number) {
  const o = (await page.getByTestId('slide-overlay').boundingBox())!;
  await page.mouse.click(o.x + o.width * fx, o.y + o.height * fy);
}

async function bytesOf(d: Download): Promise<Buffer> {
  return readFileSync(await d.path());
}

/** A short mono 8 kHz PCM WAV tone (RIFF / WAVE, every browser decodes it). */
function wav(): Buffer {
  const rate = 8000;
  const n = rate / 2;
  const b = Buffer.alloc(44 + n * 2);
  b.write('RIFF', 0);
  b.writeUInt32LE(36 + n * 2, 4);
  b.write('WAVE', 8);
  b.write('fmt ', 12);
  b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20);
  b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24);
  b.writeUInt32LE(rate * 2, 28);
  b.writeUInt16LE(2, 32);
  b.writeUInt16LE(16, 34);
  b.write('data', 36);
  b.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) {
    b.writeInt16LE(Math.round(Math.sin((i / rate) * 2 * Math.PI * 440) * 8000), 44 + i * 2);
  }
  return b;
}

test('sets a transition and an effect, plays them in the show, saves and reopens', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);

  // Transition of slide 2: push up.
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \//);
  await page.getByRole('tab', { name: 'Chuyển trang' }).click();
  await page.getByRole('button', { name: 'Đẩy', exact: true }).click();
  await openPane(page);
  await expect(page.getByTestId('transition-kind')).toHaveValue('push');
  await page.getByTestId('transition-dir').selectOption('u');
  await expect(page.getByTestId('transition-dir')).toHaveValue('u');

  // Slide 1: the title flies in on click.
  await page.getByTestId('thumb-1').click();
  await clickSlide(page, 0.3, 0.15);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.getByRole('tab', { name: 'Hiệu ứng' }).click();
  await page.getByRole('button', { name: 'Bay vào', exact: true }).click();
  await expect(page.getByTestId('anim-item-0')).toBeVisible();
  await expect(page.getByTestId('anim-trigger-0')).toHaveValue('onClick');
  const dur = page.getByTestId('anim-duration-0');
  await dur.fill('0.8');
  await dur.blur();
  await expect(page.getByTestId('anim-duration-0')).toHaveValue('0.8');
  // Preview in the pane.
  await page.getByTestId('anim-preview').click();
  await expect(page.getByTestId('anim-pane').getByTestId('show-stage')).toBeVisible();

  await saveAndReopen(page, 'anim.pptx');
  await page.getByRole('tab', { name: 'Hiệu ứng' }).click();
  await expect(page.getByTestId('anim-item-0')).toBeVisible();
  await expect(page.getByTestId('anim-duration-0')).toHaveValue('0.8');
  await page.getByTestId('thumb-2').click();
  await expect(page.getByTestId('transition-kind')).toHaveValue('push');
  await expect(page.getByTestId('transition-dir')).toHaveValue('u');
  await page.getByTestId('thumb-1').click();

  // Slide show: the title is hidden until the click, then the push transition.
  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  await expect(stage).toHaveAttribute('data-slide', '0');
  await expect(stage).toHaveAttribute('data-clicks', '1');
  await expect(page.locator('[data-testid="show-layer"][data-visible="false"]')).toHaveCount(1);
  await page.keyboard.press('ArrowRight');
  await expect(stage).toHaveAttribute('data-click', '1');
  await expect(page.locator('[data-testid="show-layer"][data-visible="false"]')).toHaveCount(0);
  await page.keyboard.press('ArrowRight');
  await expect(stage).toHaveAttribute('data-slide', '1');
  await expect(stage).toHaveAttribute('data-transition', 'push');
  mkdirSync(outDir, { recursive: true });
  await page.screenshot({ path: join(outDir, 'web-slide-show-transition.png') });
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  expect(errors).toEqual([]);
});

test('picks p14 / p15 transitions with variants and a sound, plays them, saves and reopens', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);

  // Slide 2: vortex downwards with a WAV sound; slide 3: origami from the right.
  await page.getByTestId('thumb-2').click();
  await page.getByRole('tab', { name: 'Chuyển trang' }).click();
  await page.getByRole('button', { name: 'Mờ dần', exact: true }).click();
  await openPane(page);
  await page.getByTestId('transition-kind').selectOption('vortex');
  await expect(page.getByTestId('transition-kind')).toHaveValue('vortex');
  await page.getByTestId('transition-dir').selectOption('d');
  await expect(page.getByTestId('transition-dir')).toHaveValue('d');
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('transition-sound').selectOption('file');
  await (await chooser).setFiles({ name: 'chuong.wav', mimeType: 'audio/wav', buffer: wav() });
  await expect(page.getByTestId('transition-sound')).toHaveValue('file');
  await expect(page.getByTestId('transition-sound').locator('option:checked')).toHaveText(
    'chuong.wav',
  );
  await page.getByTestId('thumb-3').click();
  await page.getByTestId('transition-kind').selectOption('origami');
  await page.getByTestId('transition-dir').selectOption('r');
  await expect(page.getByTestId('transition-dir')).toHaveValue('r');

  await saveAndReopen(page, 'transitions.pptx');
  await page.getByRole('tab', { name: 'Chuyển trang' }).click();
  await page.getByTestId('thumb-2').click();
  if (!(await page.getByTestId('anim-pane').isVisible())) {
    await page.getByRole('button', { name: 'Ngăn hiệu ứng' }).first().click();
  }
  await expect(page.getByTestId('transition-kind')).toHaveValue('vortex');
  await expect(page.getByTestId('transition-dir')).toHaveValue('d');
  await expect(page.getByTestId('transition-sound')).toHaveValue('file');
  await page.getByTestId('thumb-3').click();
  await expect(page.getByTestId('transition-kind')).toHaveValue('origami');
  await expect(page.getByTestId('transition-dir')).toHaveValue('r');

  // Slide show: each slide comes with its transition.
  await page.getByTestId('thumb-1').click();
  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  await expect(stage).toHaveAttribute('data-slide', '0');
  await page.keyboard.press('ArrowRight');
  await expect(stage).toHaveAttribute('data-slide', '1');
  await expect(stage).toHaveAttribute('data-transition', 'vortex');
  await page.keyboard.press('ArrowRight');
  await expect(stage).toHaveAttribute('data-slide', '2');
  await expect(stage).toHaveAttribute('data-transition', 'origami');
  await page.keyboard.press('Escape');
  expect(errors).toEqual([]);
});

test('adds emphasis, motion-path and exit effects from the pane, changes them, saves and reopens', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);
  await clickSlide(page, 0.3, 0.15);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await openPane(page);
  await page.getByRole('button', { name: 'Bay vào', exact: true }).click();
  await expect(page.getByTestId('anim-item-0')).toBeVisible();
  // Emphasis: spin, then grow 200 %; a motion path; the title leaves with a checkerboard.
  await page.getByTestId('anim-add').selectOption('emph:spin');
  await expect(page.getByTestId('anim-effect-1')).toHaveValue('spin');
  await page.getByTestId('anim-effect-1').selectOption('growShrink');
  await page.getByTestId('anim-dir-1').selectOption('200');
  await expect(page.getByTestId('anim-dir-1')).toHaveValue('200');
  await page.getByTestId('anim-add').selectOption('path:arcUp');
  await page.getByTestId('anim-add').selectOption('exit:checkerboard');
  await page.getByTestId('anim-dir-3').selectOption('down');
  await expect(page.getByTestId('anim-effect-3')).toHaveValue('checkerboard');

  await saveAndReopen(page, 'effects.pptx');
  await openPane(page);
  await expect(page.getByTestId('anim-effect-0')).toHaveValue('flyIn');
  await expect(page.getByTestId('anim-effect-1')).toHaveValue('growShrink');
  await expect(page.getByTestId('anim-dir-1')).toHaveValue('200');
  await expect(page.getByTestId('anim-effect-2')).toHaveValue('arcUp');
  await expect(page.getByTestId('anim-effect-3')).toHaveValue('checkerboard');
  await expect(page.getByTestId('anim-dir-3')).toHaveValue('down');

  // The show plays the four clicks.
  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  await expect(stage).toHaveAttribute('data-clicks', '4');
  for (let k = 1; k <= 4; k++) {
    await page.keyboard.press('ArrowRight');
    await expect(stage).toHaveAttribute('data-click', String(k));
  }
  await page.keyboard.press('Escape');
  expect(errors).toEqual([]);
});

test('repeats an effect, starts one from a trigger shape, copies effects with the painter', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);
  await openPane(page);
  // The title flies in twice.
  await clickSlide(page, 0.3, 0.15);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.getByRole('button', { name: 'Bay vào', exact: true }).click();
  await page.getByTestId('anim-repeat-0').selectOption('2');
  await expect(page.getByTestId('anim-repeat-0')).toHaveValue('2');
  // Painter: the title's fly-in copied onto the body, in place of what the body had.
  await clickSlide(page, 0.3, 360 / 540);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.getByTestId('anim-add').selectOption('emph:spin');
  await expect(page.getByTestId('anim-effect-1')).toHaveValue('spin');
  await clickSlide(page, 0.3, 0.15);
  await page.getByTestId('anim-painter').click();
  await clickSlide(page, 0.3, 360 / 540);
  await expect(page.getByTestId('anim-effect-1')).toHaveValue('flyIn');
  await expect(page.getByTestId('anim-item-2')).toHaveCount(0);
  // The body spins when the title is clicked.
  await page.getByTestId('anim-add').selectOption('emph:spin');
  await expect(page.getByTestId('anim-item-2')).toBeVisible();
  await page.getByTestId('anim-trigger-shape-2').selectOption({ index: 1 });
  await expect(page.getByTestId('anim-trigger-shape-2')).not.toHaveValue('0');

  await saveAndReopen(page, 'triggers.pptx');
  await openPane(page);
  await expect(page.getByTestId('anim-repeat-0')).toHaveValue('2');
  await expect(page.getByTestId('anim-effect-2')).toHaveValue('spin');
  await expect(page.getByTestId('anim-trigger-shape-2')).not.toHaveValue('0');

  // The show: the trigger plays its spin without advancing.
  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  await expect(stage).toHaveAttribute('data-clicks', '2');
  const trigger = page.locator('[data-testid^="show-trigger-"]');
  await expect(trigger).toHaveCount(1);
  await trigger.click();
  await expect(stage).toHaveAttribute('data-click', '0');
  await expect(stage).toHaveAttribute('data-slide', '0');
  await page.keyboard.press('Escape');
  expect(errors).toEqual([]);
});

test('inserts a chart, edits its data, saves and reopens it editable', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);
  await page.keyboard.press('Control+m');
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \//);
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.getByRole('button', { name: 'Biểu đồ', exact: true }).click();
  const dialog = page.getByTestId('chart-dialog');
  await expect(dialog).toBeVisible();
  await page.getByTestId('chart-ok').click();
  await page.getByTestId('chart-title').fill('Doanh thu 2026');
  await page.getByTestId('chart-cell-0-0').fill('12,5');
  await page.getByTestId('chart-add-row').click();
  await page.getByTestId('chart-cat-4').fill('Quý 5');
  await page.getByTestId('chart-cell-4-1').fill('9');
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('chart-data-dialog')).toHaveCount(0);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  // The chart tab changes the type of the selected chart.
  await page.getByRole('tab', { name: 'Thiết kế biểu đồ' }).click();
  await page.locator('[data-command="chart.changeType"]').click();
  await page.getByTestId('chart-group-line').check();
  await page.getByTestId('chart-ok').click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId('status-modified')).toBeVisible();

  await saveAndReopen(page, 'chart.pptx');
  await page.getByTestId('thumb-2').click();
  await clickSlide(page, 0.5, 0.5);
  await expect(page.getByTestId('selection-box')).toHaveCount(1);
  await page.getByRole('tab', { name: 'Thiết kế biểu đồ' }).click();
  await page.locator('[data-command="chart.edit"]').click();
  await expect(page.getByTestId('chart-data-dialog')).toBeVisible();
  await expect(page.getByTestId('chart-title')).toHaveValue('Doanh thu 2026');
  await expect(page.getByTestId('chart-cell-0-0')).toHaveValue('12.5');
  await expect(page.getByTestId('chart-cat-4')).toHaveValue('Quý 5');
  await expect(page.getByTestId('chart-cell-4-1')).toHaveValue('9');
  await page.getByTestId('chart-legend').selectOption('none');
  await page.getByTestId('chart-data-ok').click();
  await expect(page.getByTestId('status-modified')).toBeVisible();
  expect(errors).toEqual([]);
});

test('plays embedded media, shows the poster otherwise, inserts audio and keeps it', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  // The corpus clip is not a real stream: the poster frame stays, marked as not playable.
  await openDeck(page, video);
  await page.getByTestId('media-play-4').click();
  await expect(page.getByTestId('media-video')).toHaveAttribute('data-playable', 'false');

  // Insert a real (PCM) audio clip: it plays in normal view and in the show.
  const file = join(tmpdir(), `bo-e2e-${Date.now()}-tieng.wav`);
  writeFileSync(file, wav());
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await page.getByTestId('insert.audioMenu-menu').click();
  await page.locator('[data-command="insert.audio"]').last().click();
  await (await chooser).setFiles(file);
  await expect(page.locator('[data-testid^="media-play-"]')).toHaveCount(2);
  await page.locator('[data-testid^="media-play-"]').last().click();
  await expect(page.getByTestId('media-audio')).toHaveAttribute('data-ready', 'true');
  await page.locator('[data-testid^="media-play-"]').last().click();
  await expect(page.getByTestId('media-audio')).toHaveCount(0);

  // The player under the selected clip: a step forward, a bookmark there, chosen and removed.
  const bar = page.getByTestId('media-bar');
  await bar.getByTestId('media-bar-position').fill('0');
  await bar.getByTestId('media-bar-forward').click();
  await expect(bar.getByTestId('media-bar-clock')).toHaveText(/^0:00\.[23]$/);
  await page.getByRole('tab', { name: 'Phát lại' }).click();
  const remove = page.locator('[data-command="media.bookmarkRemove"]');
  await expect(remove).toBeDisabled();
  await page.locator('[data-command="media.bookmarkAdd"]').click();
  const mark = bar.getByTestId('media-bar-bookmark');
  await expect(mark).toHaveAttribute('aria-pressed', 'true');
  await test
    .info()
    .attach('media-bar', { body: await page.screenshot(), contentType: 'image/png' });
  await bar.getByTestId('media-bar-back').click();
  await expect(remove).toBeDisabled();
  await mark.click();
  await remove.click();
  await expect(mark).toHaveCount(0);

  await page.keyboard.press('F5');
  const stage = page.getByTestId('show-stage');
  await expect(stage.getByTestId('media-audio')).toHaveAttribute('data-ready', 'true');
  await expect(stage.getByTestId('media-video')).toHaveAttribute('data-playable', 'false');
  await page.keyboard.press('Escape');

  await saveAndReopen(page, 'media.pptx');
  await expect(page.locator('[data-testid^="media-play-"]')).toHaveCount(2);
  expect(errors).toEqual([]);
});

test('exports PNG pictures, reorders slides in the sorter and reads in reading view', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);
  const total = Number(
    /\/ (\d+)$/.exec((await page.getByTestId('slide-status').textContent()) ?? '')?.[1],
  );
  expect(total).toBeGreaterThanOrEqual(3);

  // PNG of the current slide, then of every slide (one .zip).
  await runSlideCommand(page, 'file.exportPng');
  await expect(page.getByTestId('export-png-dialog')).toBeVisible();
  let download = page.waitForEvent('download');
  await page.getByTestId('export-png-ok').click();
  let d = await download;
  expect(d.suggestedFilename()).toBe('slide-text-bullets-1.png');
  const png = await bytesOf(d);
  expect(png.subarray(0, 8)).toEqual(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]));
  // 2 px per point by default: 1920 px wide for a 960 pt slide.
  expect(png.readUInt32BE(16)).toBe(1920);
  await runSlideCommand(page, 'file.exportPng');
  await page.getByTestId('export-png-all').check();
  await page.getByTestId('export-png-scale').selectOption('1');
  download = page.waitForEvent('download');
  await page.getByTestId('export-png-ok').click();
  d = await download;
  expect(d.suggestedFilename()).toBe('slide-text-bullets-png.zip');
  const zip = await bytesOf(d);
  expect(zip.readUInt32LE(0)).toBe(0x04034b50);
  expect(zip.readUInt16LE(zip.length - 22 + 10)).toBe(total);

  // Mark slide 1 by its notes, then drag it to the third place in the sorter.
  const notes = page.getByTestId('notes-editor');
  await notes.fill('Slide đầu tiên');
  await page.getByTestId('thumb-2').click();
  await page.getByRole('tab', { name: 'Xem', exact: true }).click();
  await page.getByRole('button', { name: 'Sắp xếp slide' }).click();
  await page.getByTestId('sorter-1').dragTo(page.getByTestId('sorter-3'));
  await expect(page.getByTestId('status-modified')).toBeVisible();
  await page.getByRole('button', { name: 'Thường' }).click();
  await page.getByTestId('thumb-3').click();
  await expect(page.getByTestId('notes-editor')).toHaveValue('Slide đầu tiên');
  await page.getByTestId('thumb-1').click();
  await expect(page.getByTestId('notes-editor')).not.toHaveValue('Slide đầu tiên');

  // Reading view: slides in the window, buttons and keys move through them.
  await page.getByRole('tab', { name: 'Xem', exact: true }).click();
  await page.getByRole('button', { name: 'Chế độ đọc' }).click();
  await expect(page.getByTestId('reading-view')).toBeVisible();
  await expect(page.getByTestId('reading-status')).toHaveText(`Slide 1 / ${total}`);
  await expect(page.getByTestId('show-stage')).toBeVisible();
  await page.getByTestId('reading-next').click();
  await expect(page.getByTestId('reading-status')).toHaveText(`Slide 2 / ${total}`);
  await page.keyboard.press('ArrowRight');
  await expect(page.getByTestId('reading-status')).toHaveText(`Slide 3 / ${total}`);
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByTestId('reading-status')).toHaveText(`Slide 2 / ${total}`);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
  await expect(page.getByTestId('thumb-2')).toHaveAttribute('aria-current', 'true');
  expect(errors).toEqual([]);
});
