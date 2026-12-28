/**
 * Audio Format and Video Format: a clip is a picture on the slide, so its format tab is the
 * picture tab under the name of the media, followed by Playback. A video has the poster frame
 * where a picture has the commands on its file.
 */
import type { RibbonItem, RibbonTab } from '@blueoffice/ui';

/** Commands on a picture file that a film frame does not take. */
const NOT_FOR_VIDEO = new Set([
  'picture.removeBackground',
  'picture.artistic',
  'picture.transparency',
  'picture.compress',
  'picture.changeMenu',
  'picture.toDiagramMenu',
]);

export function withMediaTabs(tabs: RibbonTab[], media: RibbonTab[], video: boolean): RibbonTab[] {
  const own = media.find((x) => x.id === 'mediaFormat');
  const picture = tabs.find((x) => x.id === 'pictureFormat');
  if (!own || !picture) return [...tabs, ...media];
  const poster = own.groups.find((g) => g.id === 'mediaPoster');
  const posterMenu: RibbonItem[] = poster
    ? [
        {
          id: 'media.posterMenu',
          label: poster.label,
          iconName: 'media.posterFrame',
          size: 'large',
          menuOnly: true,
          onSelect: () => undefined,
          menu: poster.items,
        },
      ]
    : [];
  const format: RibbonTab = {
    ...own,
    groups: picture.groups.map((g) => {
      if (!video) return g;
      const items = g.items.filter((i) => !NOT_FOR_VIDEO.has(i.id));
      return { ...g, items: g.id === 'pictureAdjust' ? [...items, ...posterMenu] : items };
    }),
  };
  return [...tabs.filter((x) => x !== picture), format, ...media.filter((x) => x !== own)];
}
