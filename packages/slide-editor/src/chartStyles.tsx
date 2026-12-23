/**
 * BlueSlide Chart Design (CORE-CHART-007; the tab is in `objectTabs.tsx`): the shared chart design controls of
 * `@blueoffice/editor` (`src/chart/chartDesign.tsx`) on the slide command channel. Edits are
 * `setChart` commands (one undo step each); previews are drawn with the deck's theme.
 */
import type { ChartGallery, SlideCommand, SlideEditResult } from '@blueoffice/platform';

export { SaveChartTemplateDialog, chartDesignLabels, layoutTexts } from '@blueoffice/editor';

/** Gallery of the selected chart through the slide command channel. */
export function slideGalleryLoader(
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null>,
): () => Promise<ChartGallery | null> {
  return async () =>
    (await run({ cmd: 'chartGallery', width: 100, height: 68 }))?.chartGallery ?? null;
}
