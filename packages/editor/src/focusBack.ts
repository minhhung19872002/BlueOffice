/**
 * Gives the keyboard back to the document while `work` runs: what is typed next waits in the
 * queue behind it. Afterwards only when nothing has the focus (the control used has gone): a
 * window opened meanwhile keeps its keys.
 */
export async function focusBack<T>(work: Promise<T>, focus: () => void): Promise<T> {
  focus();
  const r = await work;
  const now = document.activeElement;
  if (!now || now === document.body) focus();
  return r;
}
