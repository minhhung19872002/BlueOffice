import { afterEach, describe, expect, it, vi } from 'vitest';
import { WebCodecsVideo } from '../src/webcodecs';

/** A browser with these WebCodecs encoders. */
function browser(video: string[], audio: string[]) {
  const encoder = (codecs: string[]) => ({
    isConfigSupported: async (c: { codec: string }) => ({
      supported: codecs.some((x) => c.codec.startsWith(x)),
    }),
  });
  vi.stubGlobal('VideoEncoder', encoder(video));
  vi.stubGlobal('VideoFrame', class {});
  vi.stubGlobal('AudioEncoder', encoder(audio));
  vi.stubGlobal('AudioData', class {});
}

afterEach(() => vi.unstubAllGlobals());

describe('choosing the video codec', () => {
  const sound = { sampleRate: 48_000, channels: 1 };
  const probe = async (withSound: boolean) =>
    (await new WebCodecsVideo().probe(480, 270, 24, withSound ? sound : undefined))?.codec;

  it('takes WebM for a video with sound where MP4 would lose it', async () => {
    browser(['avc1', 'vp09', 'vp8'], ['opus']);
    expect(await probe(false)).toBe('avc1.640028');
    expect(await probe(true)).toBe('vp09.00.40.08');
  });

  it('keeps MP4 with an AAC encoder, or when no container can carry the sound', async () => {
    browser(['avc1', 'vp8'], ['opus', 'mp4a']);
    expect(await probe(true)).toBe('avc1.640028');
    browser(['avc1', 'vp8'], []);
    expect(await probe(true)).toBe('avc1.640028');
    browser([], ['opus']);
    expect(await probe(true)).toBeUndefined();
  });
});
