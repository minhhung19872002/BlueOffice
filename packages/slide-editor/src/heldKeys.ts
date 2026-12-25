/**
 * Keys typed right after a click in a text, while the engine still finds where the click put the
 * caret (or which word a double-click chose): they wait and go there, not to the caret before.
 */
export class HeldKeys {
  private waiting = 0;
  private keys = '';

  /** A click asks the engine for its place. */
  wait(): void {
    this.waiting += 1;
  }

  /** The engine answered one of them. */
  answered(): void {
    this.waiting = Math.max(0, this.waiting - 1);
  }

  /** Keeps a typed character; `false`: nothing is awaited, it goes the usual way. */
  hold(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): boolean {
    if (this.waiting === 0 || e.key.length !== 1 || e.ctrlKey || e.metaKey || e.altKey)
      return false;
    this.keys += e.key;
    return true;
  }

  /** What was typed, once every click has its place. */
  take(): string {
    if (this.waiting > 0) return '';
    const keys = this.keys;
    this.keys = '';
    return keys;
  }

  /** The text was left. */
  clear(): void {
    this.waiting = 0;
    this.keys = '';
  }
}
