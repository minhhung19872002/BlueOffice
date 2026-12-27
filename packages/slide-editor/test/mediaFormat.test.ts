import type { RibbonItem, RibbonTab } from '@blueoffice/ui';
import { describe, expect, it } from 'vitest';
import { withMediaTabs } from '../src/mediaFormat';

const item = (id: string): RibbonItem => ({ id, label: id, onSelect: () => undefined });
const tab = (id: string, groups: [string, string[]][]): RibbonTab => ({
  id,
  label: id,
  groups: groups.map(([g, items]) => ({ id: g, label: g, items: items.map(item) })),
});
const picture = tab('pictureFormat', [
  ['pictureAdjust', ['picture.removeBackground', 'picture.corrections', 'picture.color']],
  ['pictureSize', ['size']],
]);
const media = (poster: boolean) => [
  tab('mediaPlayback', []),
  tab('mediaFormat', poster ? [['mediaPoster', ['media.posterFrame', 'media.posterFile']]] : []),
];
const ids = (t: RibbonTab | undefined) => t?.groups.map((g) => g.items.map((i) => i.id));

describe('format tabs of a clip', () => {
  it('gives a sound the picture tab under its own name, before Playback', () => {
    const out = withMediaTabs([tab('home', []), picture], media(false), false);
    expect(out.map((t) => t.id)).toEqual(['home', 'mediaFormat', 'mediaPlayback']);
    expect(ids(out[1])).toEqual(ids(picture));
  });

  it('gives a video its poster frame instead of the commands on a picture file', () => {
    const format = withMediaTabs([picture], media(true), true)[0];
    expect(ids(format)).toEqual([
      ['picture.corrections', 'picture.color', 'media.posterMenu'],
      ['size'],
    ]);
    expect(format?.groups[0]?.items[2]?.menu?.map((i) => i.id)).toEqual([
      'media.posterFrame',
      'media.posterFile',
    ]);
  });

  it('leaves a picture alone', () => {
    expect(withMediaTabs([picture], [], false)).toEqual([picture]);
  });
});
