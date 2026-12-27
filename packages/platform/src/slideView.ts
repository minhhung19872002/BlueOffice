/** Settings of the slide view kept in the file (ECMA-376 Part 1, §19.2.2 View Properties). */
export interface SlideViewProps {
  /** Points between two lines of the grid. */
  spacing: number;
  /** Objects snap to the grid. */
  snap: boolean;
  /** The drawing guides are shown. */
  showGuides: boolean;
  /** The guides, points; left out while the file has none. */
  guides?: { x: number[]; y: number[] };
}

/** What is left out stays. */
export type SetSlideViewProps = Partial<SlideViewProps>;
