import styles from './browseShow.module.css';
import { SlideScroller } from './SlideScroller';

/** Room the bar takes at the right of the slide (px). */
export const BROWSE_BAR_WIDTH = 20;

/**
 * Scroll bar of a show browsed by one person in a window (ECMA-376 Part 1, §19.2.1.3
 * browse@showScrollbar): through the slides of the playing order (custom shows and ranges
 * included), at the right edge of the window.
 */
export function BrowseScrollbar({
  at,
  count,
  onGo,
  labels,
}: {
  /** Place in the playing order (`count`: the end screen). */
  at: number;
  /** Slides of the playing order. */
  count: number;
  onGo: (at: number) => void;
  labels: { previous: string; next: string };
}) {
  return (
    <div
      className={styles.bar}
      data-testid="browse-scrollbar"
      data-at={at}
      style={{ width: BROWSE_BAR_WIDTH }}
      // The bar moves the show itself: a click on it is not a click on the slide.
      onClick={(e) => e.stopPropagation()}
    >
      <SlideScroller
        current={Math.max(0, Math.min(at, count - 1))}
        count={count}
        onSlide={onGo}
        labels={labels}
      />
    </div>
  );
}
