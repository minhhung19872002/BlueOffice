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

/** PNG of the picked surface; null when the person cancelled the picker. */
export async function captureScreenPng(): Promise<Uint8Array | null> {
  if (!canCaptureScreen()) throw new Error('captureScreen.unsupported');
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getDisplayMedia({ video: true, audio: false });
  } catch (e) {
    // NotAllowedError / AbortError: the picker was closed.
    if (e instanceof DOMException && (e.name === 'NotAllowedError' || e.name === 'AbortError')) {
      return null;
    }
    throw e;
  }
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
