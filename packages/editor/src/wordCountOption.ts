/** "Include textboxes, footnotes and endnotes" of Word Count: on until it is turned off. */
const KEY = 'bo.doc.countNotes';

export function savedCountNotes(): boolean {
  try {
    return localStorage.getItem(KEY) !== '0';
  } catch {
    return true;
  }
}

export function keepCountNotes(on: boolean): void {
  try {
    localStorage.setItem(KEY, on ? '1' : '0');
  } catch {
    // Storage unavailable: the choice lasts for this session.
  }
}
