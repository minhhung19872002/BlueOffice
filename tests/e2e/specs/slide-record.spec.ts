import { expect, test, type Page } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateRawSync } from 'node:zlib';
import { openPresentation, runSlideCommand } from './slideRibbon';

/**
 * SLIDE-REC-001: recording a slide show — narration and camera from Chromium's fake devices
 * (MediaRecorder through `Platform.media`), ink drawn while recording, the time of each slide —
 * saved into the deck, played back, then cleared.
 */

test.use({
  launchOptions: {
    args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'],
  },
  permissions: ['microphone', 'camera'],
});

const here = dirname(fileURLToPath(import.meta.url));
const bullets = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');

async function openDeck(page: Page, path: string) {
  await openPresentation(page, path);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \/ \d+$/);
  await expect(page.getByTestId('slide-overlay')).toBeVisible();
}

async function saveAndReopen(page: Page, name: string): Promise<Buffer> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  const bytes = readFileSync(await (await download).path());
  const copy = join(tmpdir(), `bo-e2e-${Date.now()}-${name}`);
  writeFileSync(copy, bytes);
  await openDeck(page, copy);
  await expect(page.getByTestId('status-modified')).toHaveCount(0);
  return bytes;
}

/** Names and text of the entries of a zip package. */
function zipEntries(zip: Buffer): Map<string, Buffer> {
  const out = new Map<string, Buffer>();
  let eocd = zip.length - 22;
  while (eocd >= 0 && zip.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  if (eocd < 0) return out;
  const entries = zip.readUInt16LE(eocd + 10);
  let p = zip.readUInt32LE(eocd + 16);
  for (let i = 0; i < entries; i++) {
    const method = zip.readUInt16LE(p + 10);
    const size = zip.readUInt32LE(p + 20);
    const nameLen = zip.readUInt16LE(p + 28);
    const extraLen = zip.readUInt16LE(p + 30);
    const commentLen = zip.readUInt16LE(p + 32);
    const local = zip.readUInt32LE(p + 42);
    const entry = zip.toString('utf8', p + 46, p + 46 + nameLen);
    const start = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28);
    const data = zip.subarray(start, start + size);
    out.set(entry, method === 8 ? inflateRawSync(data) : data);
    p += 46 + nameLen + extraLen + commentLen;
  }
  return out;
}

async function slideShowTab(page: Page) {
  await page.getByRole('tab', { name: 'Trình chiếu' }).click();
}

async function command(page: Page, id: string) {
  await runSlideCommand(page, id);
}

test('a recorded show keeps narration, camera, ink and timings, plays them and is cleared', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, bullets);

  // Record from the start with the camera in the top left corner.
  await slideShowTab(page);
  await command(page, 'show.recordFromStart');
  const setup = page.getByTestId('record-setup-dialog');
  await expect(setup).toBeVisible();
  await expect(page.getByTestId('record-narration')).toBeChecked();
  await page.getByTestId('record-camera').check();
  await page.getByTestId('record-corner').selectOption('topLeft');
  await page.getByTestId('record-start').click();

  const bar = page.getByTestId('recording-bar');
  await expect(bar).toBeVisible();
  await expect(bar).toHaveAttribute('data-state', 'recording');
  await expect(page.getByTestId('recording-notice')).toHaveCount(0);
  await expect(page.getByTestId('record-camera-preview')).toBeVisible();
  const stage = page.getByTestId('show-stage');
  await expect(stage).toHaveAttribute('data-slide', '0');

  // Ink on slide 1 while recording.
  await page.waitForTimeout(600);
  await page.getByTestId('show-tool-pen').click();
  const surface = page.getByTestId('show-surface');
  const box = (await surface.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.3, box.y + box.height * 0.6);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.7, { steps: 8 });
  await page.mouse.up();
  await expect(page.getByTestId('show-ink')).toHaveAttribute('data-strokes', '1');
  await page.waitForTimeout(700);
  await page.keyboard.press('ArrowRight');
  await expect(stage).toHaveAttribute('data-slide', '1');

  // Pause and resume on slide 2.
  await page.waitForTimeout(600);
  await page.getByTestId('recording-pause').click();
  await expect(bar).toHaveAttribute('data-state', 'paused');
  await page.getByTestId('recording-pause').click();
  await expect(bar).toHaveAttribute('data-state', 'recording');
  await page.waitForTimeout(600);
  await page.getByTestId('recording-stop').click();

  // Keep the recording.
  const end = page.getByTestId('end-show-dialog');
  await expect(end).toBeVisible({ timeout: 15_000 });
  await expect(page.getByTestId('end-keep-recording')).toBeChecked();
  await page.getByTestId('end-show-ok').click();
  await expect(end).toHaveCount(0);
  await expect(page.getByTestId('status-modified')).toBeVisible();

  const bytes = await saveAndReopen(page, 'recorded.pptx');
  const zip = zipEntries(bytes);
  const s1 = zip.get('ppt/slides/slide1.xml')!.toString('utf8');
  const s2 = zip.get('ppt/slides/slide2.xml')!.toString('utf8');
  for (const xml of [s1, s2]) {
    expect(xml).toContain('isNarration="1"');
    expect(xml).toContain('showWhenStopped="0"');
    expect(xml).toContain('<p:video');
    expect(Number(/advTm="(\d+)"/.exec(xml)?.[1] ?? 0)).toBeGreaterThanOrEqual(1000);
  }
  // The recorded ink is an InkML part with times.
  const inks = [...zip.keys()].filter((n) => n.startsWith('ppt/ink/'));
  expect(inks).toHaveLength(1);
  expect(zip.get(inks[0]!)!.toString('utf8')).toContain('name="T"');
  expect(s1).toContain('presetClass="entr"');
  // Narration and camera are media parts recorded by the browser.
  const media = [...zip.keys()].filter((n) => /^ppt\/media\/media\d+\.(webm|oga|m4a|mp4)$/.test(n));
  expect(media.length).toBeGreaterThanOrEqual(4);
  expect((zip.get('ppt/presProps.xml') ?? Buffer.from('')).toString('utf8')).toContain(
    'showNarration="1"',
  );
  await slideShowTab(page);
  await expect(page.locator('[data-command="show.playNarration"]').first()).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  // Played back: the narration and the camera clip of the slide load with it.
  await page.keyboard.press('F5');
  await expect(stage).toHaveAttribute('data-slide', '0');
  await expect(page.getByTestId('media-audio')).toHaveCount(1);
  await expect(page.getByTestId('media-video')).toHaveCount(1);
  await expect(page.getByTestId('media-audio')).toHaveAttribute('data-ready', 'true', {
    timeout: 15_000,
  });
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();

  // Clear the recordings and the timings of every slide.
  await slideShowTab(page);
  await command(page, 'show.clearRecordingAll');
  await command(page, 'show.clearTimingAll');
  const cleared = zipEntries(await saveAndReopen(page, 'cleared.pptx'));
  const c1 = cleared.get('ppt/slides/slide1.xml')!.toString('utf8');
  expect(c1).not.toContain('isNarration');
  expect(c1).not.toContain('advTm');
  expect([...cleared.keys()].filter((n) => n.startsWith('ppt/ink/'))).toHaveLength(0);
  expect(errors).toEqual([]);
});

const narrated = join(here, '..', '..', 'corpus', 'slide', 'slide-rec-narration.pptx');

test('the video export carries the recorded narration through the browser encoders', async ({
  page,
}) => {
  test.setTimeout(180_000);
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, narrated);
  await page.getByRole('tab', { name: 'Trang đầu' }).click();
  await command(page, 'file.exportVideo');
  await expect(page.getByTestId('export-video-dialog')).toBeVisible();
  await expect(page.getByTestId('export-video-checking')).toHaveCount(0, { timeout: 15_000 });
  const video = page.getByTestId('export-video-format-video');
  await expect(video).toBeEnabled();
  await video.check();
  await page.getByTestId('export-video-width').selectOption('480');
  await page.getByTestId('export-video-fps').selectOption('24');
  await expect(page.getByTestId('export-video-narration')).toBeChecked();
  const download = page.waitForEvent('download', { timeout: 150_000 });
  await page.getByTestId('export-video-ok').click();
  const bytes = readFileSync(await (await download).path());
  await expect(page.getByTestId('slide-status')).toHaveText('Đã xuất video');
  const text = bytes.toString('latin1');
  const mp4 = text.includes('ftyp');
  test.info().annotations.push({ type: 'container', description: mp4 ? 'mp4+aac' : 'webm+opus' });
  // MP4 with AAC, or WebM with Opus where the browser has no AAC encoder: never without sound.
  expect(text).toContain(mp4 ? 'mp4a' : 'A_OPUS');

  // The browser's own decoders read the file back: picture, length and voice.
  const played = await page.evaluate(
    async ({ b64, mime }) => {
      const data = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const el = document.createElement('video');
      el.muted = true;
      el.src = URL.createObjectURL(new Blob([data], { type: mime }));
      const event = (name: string) =>
        new Promise<void>((ok, no) => {
          el.addEventListener(name, () => ok(), { once: true });
          el.addEventListener('error', () => no(new Error(el.error?.message)), { once: true });
        });
      await event('loadeddata');
      const seeked = event('seeked');
      el.currentTime = 0.5;
      await seeked;
      const c = document.createElement('canvas');
      c.width = el.videoWidth;
      c.height = el.videoHeight;
      const ctx = c.getContext('2d')!;
      ctx.drawImage(el, 0, 0);
      const px = ctx.getImageData(0, 0, c.width, c.height).data;
      let light = 0;
      let dark = 0;
      for (let i = 0; i < px.length; i += 4) {
        const v = (px[i]! + px[i + 1]! + px[i + 2]!) / 3;
        if (v > 200) light++;
        else if (v < 120) dark++;
      }
      const audio = await new OfflineAudioContext(1, 48_000, 48_000).decodeAudioData(data.buffer);
      const pcm = audio.getChannelData(0);
      return {
        width: el.videoWidth,
        height: el.videoHeight,
        duration: el.duration,
        light,
        dark,
        sound: audio.duration,
        peak: pcm.reduce((a, v) => Math.max(a, Math.abs(v)), 0),
      };
    },
    { b64: bytes.toString('base64'), mime: mp4 ? 'video/mp4' : 'video/webm' },
  );
  test.info().annotations.push({ type: 'decoded', description: JSON.stringify(played) });
  expect([played.width, played.height]).toEqual([480, 270]);
  expect(played.duration).toBeGreaterThan(1);
  expect(Math.abs(played.sound - played.duration)).toBeLessThan(0.5);
  expect(played.peak).toBeGreaterThan(0.05);
  // The slide itself: a light page with something dark written on it.
  expect(played.light).toBeGreaterThan(played.dark);
  expect(played.dark).toBeGreaterThan(50);
  expect(errors).toEqual([]);
});

const animated = join(here, '..', '..', 'corpus', 'slide', 'slide-edit-animations.pptx');

/** The effect starts of slide 1, as written in the file. */
function starts(xml: string): string[] {
  return [...xml.matchAll(/nodeType="(clickEffect|withEffect|afterEffect)"/g)].map((m) => m[1]!);
}

test('one slide is recorded again with its clicks, its ink is drawn again, clearing gives the clicks back', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/slide');
  await openDeck(page, animated);
  const original = starts(
    zipEntries(readFileSync(animated)).get('ppt/slides/slide1.xml')!.toString('utf8'),
  );
  expect(original).toContain('clickEffect');
  const stage = page.getByTestId('show-stage');

  const recordSlide = async (strokeAt: number) => {
    await slideShowTab(page);
    await command(page, 'show.recordSlide');
    await expect(page.getByTestId('record-setup-dialog')).toBeVisible();
    await page.getByTestId('record-narration').uncheck();
    await page.getByTestId('record-start').click();
    await expect(stage).toHaveAttribute('data-slide', '0');
    // The effects wait for their clicks, also when the slide was recorded before.
    await expect(stage).toHaveAttribute('data-clicks', '3');
    await page.getByTestId('show-tool-pen').click();
    const box = (await page.getByTestId('show-surface').boundingBox())!;
    await page.mouse.move(box.x + box.width * 0.3, box.y + box.height * strokeAt);
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) {
      await page.mouse.move(box.x + box.width * (0.3 + 0.03 * i), box.y + box.height * strokeAt);
      await page.waitForTimeout(80);
    }
    await page.mouse.up();
    for (const n of ['1', '2', '3']) {
      await page.keyboard.press('ArrowRight');
      await expect(stage).toHaveAttribute('data-click', n);
      await page.waitForTimeout(150);
    }
    // Only this slide: the end screen comes next, not slide 2.
    await page.keyboard.press('ArrowRight');
    await expect(stage).toHaveCount(0);
    await page.keyboard.press('ArrowRight');
    await expect(page.getByTestId('end-show-dialog')).toBeVisible();
    await page.getByTestId('end-show-ok').click();
    await expect(page.getByTestId('slide-overlay')).toBeVisible();
  };
  await recordSlide(0.9);
  await recordSlide(0.95);

  let zip = zipEntries(await saveAndReopen(page, 'one-slide.pptx'));
  const slide = (n: number) => zip.get(`ppt/slides/slide${n}.xml`)!.toString('utf8');
  expect(slide(1)).toContain('advTm=');
  expect(starts(slide(1))).not.toContain('clickEffect');
  expect([...zip.keys()].filter((n) => n.startsWith('ppt/ink/'))).toHaveLength(1);
  expect(zip.has('ppt/slides/slide2.xml') ? slide(2) : '').not.toContain('advTm');

  // Played: the ink grows point by point while the finished drawing is hidden.
  await page.keyboard.press('F5');
  await expect(stage).toHaveAttribute('data-clicks', '0');
  const ink = page.getByTestId('show-recorded-ink');
  await expect(ink).toHaveAttribute('data-points', /^[1-9]/);
  const first = Number(await ink.getAttribute('data-points'));
  await expect
    .poll(async () => Number((await ink.getAttribute('data-points')) ?? 0), { intervals: [50] })
    .toBeGreaterThan(first);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('slide-overlay')).toBeVisible();

  await slideShowTab(page);
  await command(page, 'show.clearRecordingAll');
  await command(page, 'show.clearTimingAll');
  zip = zipEntries(await saveAndReopen(page, 'one-slide-cleared.pptx'));
  expect(slide(1)).not.toContain('advTm');
  expect(starts(slide(1))).toEqual(original);
  expect(errors).toEqual([]);
});
