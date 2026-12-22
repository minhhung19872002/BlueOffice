import { VIDEO_TYPES } from '../mediaCapture';
import type { ScreenRecorder } from '../types';

/**
 * Insert › Screenshot: one frame of a window or screen the person picks in the browser's
 * (or WebView2's) own share picker (`getDisplayMedia`), as PNG bytes. Nothing is
 * recorded: the stream stops as soon as the frame is drawn.
 */
export function canCaptureScreen(): boolean {
  return (
    typeof navigator !== 'undefined' &&
    typeof navigator.mediaDevices?.getDisplayMedia === 'function'
  );
}

/** The surface the person shares; null when they closed the picker. */
async function pick(options: DisplayMediaStreamOptions): Promise<MediaStream | null> {
  try {
    return await navigator.mediaDevices.getDisplayMedia(options);
  } catch (e) {
    // NotAllowedError / AbortError: the picker was closed.
    if (e instanceof DOMException && (e.name === 'NotAllowedError' || e.name === 'AbortError')) {
      return null;
    }
    throw e;
  }
}

/** PNG of the picked surface; null when the person cancelled the picker. */
export async function captureScreenPng(): Promise<Uint8Array | null> {
  if (!canCaptureScreen()) throw new Error('captureScreen.unsupported');
  const stream = await pick({ video: true, audio: false });
  if (!stream) return null;
  try {
    const video = document.createElement('video');
    video.muted = true;
    video.playsInline = true;
    video.srcObject = stream;
    await video.play();
    // The first frame may not be painted on `play`: wait for one.
    await new Promise<void>((resolve) => {
      const v = video as HTMLVideoElement & {
        requestVideoFrameCallback?: (cb: () => void) => number;
      };
      if (v.requestVideoFrameCallback) v.requestVideoFrameCallback(() => resolve());
      else requestAnimationFrame(() => resolve());
    });
    const canvas = document.createElement('canvas');
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    const ctx = canvas.getContext('2d');
    if (!ctx || !canvas.width || !canvas.height) throw new Error('captureScreen.empty');
    ctx.drawImage(video, 0, 0);
    video.srcObject = null;
    const blob = await new Promise<Blob | null>((r) => canvas.toBlob(r, 'image/png'));
    if (!blob) throw new Error('captureScreen.encode');
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    for (const track of stream.getTracks()) track.stop();
  }
}

export function canRecordScreen(): boolean {
  return canCaptureScreen() && typeof MediaRecorder === 'function';
}

/** Records the picked surface (with its sound when shared) through `MediaRecorder`. */
export async function recordScreenVideo(): Promise<ScreenRecorder | null> {
  const stream = await pick({ video: true, audio: true });
  if (!stream) return null;
  const type = VIDEO_TYPES.find((t) => MediaRecorder.isTypeSupported(t));
  const rec = new MediaRecorder(stream, type ? { mimeType: type } : undefined);
  const parts: Blob[] = [];
  let kept = true;
  rec.ondataavailable = (e) => {
    if (e.data.size > 0) parts.push(e.data);
  };
  const stop = () => {
    if (rec.state !== 'inactive') rec.stop();
  };
  const done = new Promise<{ bytes: Uint8Array; mime: string } | null>((resolve, reject) => {
    rec.onstop = () => {
      for (const track of stream.getTracks()) track.stop();
      if (!kept || !parts.length) return resolve(null);
      const mime = (rec.mimeType || type || 'video/webm').split(';')[0] ?? 'video/webm';
      new Blob(parts, { type: mime })
        .arrayBuffer()
        .then((b) => resolve({ bytes: new Uint8Array(b), mime }), reject);
    };
  });
  // The person can also end it with the browser's own "Stop sharing".
  stream.getVideoTracks()[0]?.addEventListener('ended', stop);
  rec.start(1000);
  return {
    stop,
    cancel: () => {
      kept = false;
      stop();
    },
    done,
  };
}
