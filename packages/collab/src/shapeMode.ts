/**
 * When BlueSheet may merge shapes (bo_engine::sheet::collab::shapes). Everybody in the room has
 * to know how: builds that do say so in their presence (`caps`). One of them — the lowest client
 * id that may edit — moves the room between the two modes; this module decides when.
 */

/** Presence `caps`: this build merges shapes. */
export const CAP_SHAPES = 'shapes';
/** Presence `caps`: this participant may edit, and so can change the mode. */
export const CAP_EDIT = 'edit';

/** The room is quiet when nothing has changed for this long (ms). */
export const QUIET_MS = 4000;
/** An older build counts as present for this long after the last sign of it: presence lapses. */
export const OLD_MS = 40_000;

export interface ShapeModeOptions {
  /** This replica's client id. */
  me: number;
  /** The other participants, by client id, with their `caps`. */
  peers: () => { id: number; caps: readonly string[] }[];
  canEdit: () => boolean;
  /** `collabSync` of the engine; resolves to the count of entries written by older builds. */
  sync: (old: boolean, leader: boolean, settled: boolean) => Promise<number>;
  /** Queues {@link ShapeMode.run} behind the engine work under way. */
  run: () => void;
  now?: () => number;
}

export class ShapeMode {
  private readonly now: () => number;
  private online = true;
  /** When the room's state and presence began to come in. */
  private since: number | null = null;
  private changed = 0;
  private lastOld = -Infinity;
  private foreign = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private stopped = false;

  constructor(private readonly o: ShapeModeOptions) {
    this.now = o.now ?? Date.now;
  }

  /** The workbook is bound to the room. */
  join(): void {
    this.since ??= this.now();
  }

  /** Connected or not: nobody changes the mode of a room they cannot see. */
  setOnline(on: boolean): void {
    if (on === this.online) return;
    this.online = on;
    if (this.since !== null) this.since = this.now();
    this.plan();
  }

  /** Something was shared or came in. */
  touch(): void {
    this.changed = this.now();
  }

  dispose(): void {
    this.stopped = true;
    if (this.timer) clearTimeout(this.timer);
  }

  /** Looks at the room; call after sharing local edits and after remote changes. */
  async run(): Promise<void> {
    if (this.stopped || this.since === null) return;
    const t = this.now();
    const peers = this.o.peers();
    if (peers.some((p) => !p.caps.includes(CAP_SHAPES))) this.lastOld = t;
    const leader =
      this.online &&
      this.o.canEdit() &&
      !peers.some((p) => p.id < this.o.me && p.caps.includes(CAP_EDIT));
    const settled = t - Math.max(this.changed, this.since) >= QUIET_MS;
    const old = t - this.lastOld < OLD_MS;
    const seen = await this.o.sync(old, leader, settled);
    if (seen > this.foreign) this.lastOld = this.now();
    this.foreign = seen;
    this.plan();
  }

  /** The next look: when the room becomes quiet, or an older build has been gone long enough. */
  private plan(): void {
    if (this.stopped || this.since === null) return;
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    const t = this.now();
    const quiet = Math.max(this.changed, this.since) + QUIET_MS;
    const gone = this.lastOld + OLD_MS;
    const next = [quiet, gone].filter((x) => x > t);
    if (!next.length || !this.online) return;
    this.timer = setTimeout(this.o.run, Math.min(...next) - t + 20);
  }
}
