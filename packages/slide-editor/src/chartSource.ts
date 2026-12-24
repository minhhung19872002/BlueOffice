/** Switch Row/Column of a chart on a slide. */
import type { SlideChartData, SlideCommand, SlideEditResult } from '@blueoffice/platform';

interface Channel {
  query: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
}

/**
 * The same cells read the other way. A chart whose series come from several places has no range
 * to turn: its data is written turned (`turned`).
 */
export async function chartSwitch(ctrl: Channel, turned: () => SlideChartData): Promise<void> {
  const src = (await ctrl.query({ cmd: 'chartSource' }))?.chartSource;
  if (src?.range) await ctrl.run({ cmd: 'setChartSource', range: src.range, byRow: !src.byRow });
  else await ctrl.run({ cmd: 'setChart', data: turned() });
}
