/**
 * The chart windows of BlueSlide. The data window stays open beside the slide: whatever is done
 * outside it (another slide, saving, a show) first writes what it holds (`SlideController.watchTyped`).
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
  idle: () => Promise<unknown>;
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
    locked: c.locked,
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

  private held() {
    const { now, read } = this;
    if (now?.mode !== 'edit' || now.chart === undefined || !read) return null;
    const initial = read();
    const changed = changedFields(initial, now.initial);
    return changed && { now, initial, changed };
  }

  /** The open data window holds something its chart has not. */
  readonly pending = (): boolean => this.held() !== null;

  /** What the open data window holds and its chart has not: given once, the window stays. */
  readonly typed = (): SlideCommand | null => {
    const held = this.held();
    if (!held) return null;
    const { now, initial, changed } = held;
    this.now = { ...now, initial };
    this.set((was) =>
      was?.mode === 'edit' && was.chart === now.chart ? { ...was, initial } : was,
    );
    return { cmd: 'setChart', id: now.chart, ...changed };
  };

  /**
   * The chart as a command left it: what its cells show otherwise than typed (results of formulas)
   * the window shows as well.
   */
  settle(chart: SlideChartInfo | null | undefined): void {
    const now = this.now;
    if (now?.mode !== 'edit' || !chart || chart.id !== now.chart) return;
    const [was, data] = [now.initial.data, chart.data];
    if (
      was.categories.length !== data.categories.length ||
      was.series.length !== data.series.length ||
      JSON.stringify(was) === JSON.stringify(data)
    )
      return;
    const initial = { ...now.initial, data };
    this.now = { ...now, initial };
    this.set((w) => (w?.mode === 'edit' && w.chart === chart.id ? { ...w, initial } : w));
  }

  /** Opens a window about the selected chart. */
  async open(mode: ChartDialogMode = 'edit'): Promise<void> {
    await this.ctrl.idle();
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
    await this.ctrl.idle();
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
