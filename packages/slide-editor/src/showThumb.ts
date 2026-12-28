import { useEffect, type RefObject } from 'react';

/**
 * The list of thumbnails follows the current slide (Find, keys, links): it moves as little as it
 * takes to show the slide wholly, and not at all when it is in view. `index`: the current slide;
 * `view`: the list may be a new one after another view.
 */
export function useShowThumb(list: RefObject<HTMLElement | null>, index: number, view: string) {
  useEffect(() => {
    const thumb = list.current?.querySelector(`[data-testid="thumb-${index + 1}"]`);
    thumb?.scrollIntoView({ block: 'nearest' });
  }, [list, index, view]);
}
