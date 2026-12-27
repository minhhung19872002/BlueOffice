import type { EngineHost, SlideMediaInfo } from '@blueoffice/platform';
import { useEffect, useState } from 'react';

/** Can this browser / webview decode the clip's type? (`maybe` counts.) */
export function canPlay(mime: string | null, kind: 'video' | 'audio'): boolean {
  if (!mime || typeof document === 'undefined') return false;
  const el = document.createElement(kind);
  return typeof el.canPlayType === 'function' && el.canPlayType(mime) !== '';
}

/** Object URL of an embedded clip, revoked when the component goes away. */
export function useClipUrl(
  engine: EngineHost,
  clip: SlideMediaInfo,
  enabled: boolean,
): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!enabled || !clip.part || typeof URL.createObjectURL !== 'function') return;
    let cancelled = false;
    let made: string | null = null;
    void engine
      .getMedia(clip.part)
      .then((bytes) => {
        if (cancelled) return;
        const copy = new Uint8Array(bytes.byteLength);
        copy.set(bytes);
        made = URL.createObjectURL(new Blob([copy.buffer], { type: clip.mime ?? '' }));
        setUrl(made);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      if (made) URL.revokeObjectURL(made);
    };
  }, [engine, clip.part, clip.mime, enabled]);
  return url;
}
