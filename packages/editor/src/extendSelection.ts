import type { EditResult, Pos } from '@blueoffice/platform';
import type { DocSteps } from './controller';

/** Steps of F8: on, the word, the sentence, the paragraph, the document. */
const LAST_STEP = 5;

type SelRange = EditResult['selection'];

const before = (a: Pos, b: Pos) => a.p < b.p || (a.p === b.p && a.o < b.o);

/**
 * Extending the selection from the keyboard (F8): while it is on, the caret keys, a click and a
 * typed character extend the selection; F8 again grows it (word, sentence, paragraph,
 * document), Shift+F8 takes the last growth back, Esc ends it.
 */
export class ExtendSelection {
  private step = 0;
  /** The selections before each growth. */
  private past: SelRange[] = [];

  constructor(private readonly onChange: (on: boolean) => void = () => {}) {}

  get on(): boolean {
    return this.step > 0;
  }

  end(): void {
    if (this.step === 0) return;
    this.step = 0;
    this.past = [];
    this.onChange(false);
  }

  /** F8. */
  async grow(steps: DocSteps): Promise<void> {
    this.step = Math.min(this.step + 1, LAST_STEP);
    if (this.step === 1) return this.onChange(true);
    const now = (await steps.run({ cmd: 'state' }))?.selection;
    if (now) this.past.push(now);
    await steps.run({ cmd: 'growSelection', step: this.step });
  }

  /** Shift+F8. */
  async shrink(steps: DocSteps): Promise<void> {
    const last = this.past.pop();
    if (!last) return;
    this.step = Math.max(1, this.step - 1);
    await steps.run({ cmd: 'setSelection', selection: last });
  }

  /** A typed character: the selection reaches to the next one like it. */
  async reach(steps: DocSteps, char: string): Promise<void> {
    const sel = (await steps.run({ cmd: 'state' }))?.selection;
    if (!sel) return;
    const query = char === '^' ? '^^' : char;
    const found = (await steps.query({ cmd: 'find', query, options: { matchCase: true } }))
      ?.matches;
    const next = found?.find((m) => !before({ p: m.p, o: m.start }, sel.focus));
    if (!next) return;
    const focus = { p: next.p, o: next.end };
    await steps.run({ cmd: 'setSelection', selection: { anchor: sel.anchor, focus } });
  }
}
