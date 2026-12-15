import { describe, expect, it } from 'vitest';
import { videoUrl } from '../src/OnlineVideoDialog';

describe('online video', () => {
  it('accepts http(s) addresses only', () => {
    expect(videoUrl(' https://video.example.com/watch/42 ')).toBe(
      'https://video.example.com/watch/42',
    );
    expect(videoUrl('javascript:alert(1)')).toBeNull();
    expect(videoUrl('file:///c:/x.mp4')).toBeNull();
    expect(videoUrl('not a url')).toBeNull();
  });
});
