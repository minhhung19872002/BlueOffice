/**
 * The chart windows of BlueSlide. The data window stays open beside the slide: the commands on its
 * cells (Switch Row/Column, Refresh Data) and another chart window first write what it holds.
 */
import type { SlideChartInfo, SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { changedFields, type ChartDialogMode, type ChartDraft } from './ChartDialog';

export interface ChartWindow {
  mode: ChartDialogMode;
  initial: ChartDraft;
  /** The empty placeholder a new chart goes into. */
  placeholder?: number;
  /** The chart it is about, and its slide. */
  chart?: number;
  slide?: number;
  /** Counts the times its data was read afresh. */
  load?: number;
}

interface Channel {
  last: SlideEditResult | null;
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
}

type SetWindow = (next: (now: ChartWindow | null) => ChartWindow | null) => void;

/** Dialog fields of an existing chart. */
export function chartDraftOf(c: SlideChartInfo): ChartDraft {
  return {
    kind: c.kind === 'other' ? 'column' : c.kind,
    combo: c.combo,
    title: c.title ?? '',
    legend: c.legend ?? 'none',
    data: c.data,
  };
}

export class ChartWindows {
  private read: (() => ChartDraft) | null = null;
  private now: ChartWindow | null = null;

  constructor(
    private readonly ctrl: Channel,
    private readonly set: SetWindow,
  ) {}

  /** The data window tells how to read what it holds. */
  readonly onDraft = (read: (() => ChartDraft) | null): void => {
    this.read = read;
  };

  /** The window shown at the moment. */
  shown(now: ChartWindow | null): void {
    this.now = now;
  }

  /** What the open data window holds goes into its chart. */
  private async write(): Promise<void> {
    const { now, read } = this;
    if (now?.mode !== 'edit' || now.chart === undefined || !read) return;
    const changed = changedFields(read(), now.initial);
    if (changed) await this.ctrl.run({ cmd: 'setChart', id: now.chart, ...changed });
  }

  /** What the open data window holds goes into its chart; the window stays as it is. */
  async flush(): Promise<void> {
    const initial = this.read?.();
    await this.write();
    if (!initial) return;
    this.set((was) => (was?.mode === 'edit' ? { ...was, initial } : was));
  }

  /** Opens a window about the selected chart. */
  async open(mode: ChartDialogMode = 'edit'): Promise<void> {
    await this.write();
    const last = this.ctrl.last;
    const c = last?.chart;
    if (!c) return;
    this.set((was) => ({
      mode,
      initial: chartDraftOf(c),
      chart: c.id,
      slide: last.slide,
      load: (was?.load ?? 0) + 1,
    }));
  }

  /** Runs a command on the cells of the open data window, which then shows them afresh. */
  async onCells(work: (c: SlideChartInfo) => Promise<unknown>): Promise<void> {
    await this.write();
    const chart = this.ctrl.last?.chart;
    if (!chart) return;
    await work(chart);
    const c = this.ctrl.last?.chart;
    if (!c) return;
    this.set((was) =>
      was?.mode === 'edit' && was.chart === c.id
        ? { ...was, initial: chartDraftOf(c), load: (was.load ?? 0) + 1 }
        : was,
    );
  }
}
