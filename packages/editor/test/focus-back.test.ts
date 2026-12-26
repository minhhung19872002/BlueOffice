// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest';
import { focusBack } from '../src/focusBack';

describe('focusBack', () => {
  afterEach(() => document.body.replaceChildren());

  function boxes() {
    const text = document.createElement('textarea');
    const other = document.createElement('input');
    document.body.append(text, other);
    other.focus();
    let answer: () => void = () => undefined;
    const work = new Promise<void>((r) => (answer = r));
    return { text, other, done: focusBack(work, () => text.focus()), answer: () => answer() };
  }

  it('the document has the keyboard before the command is answered', async () => {
    const { text, done, answer } = boxes();
    expect(document.activeElement).toBe(text);
    answer();
    await done;
    expect(document.activeElement).toBe(text);
  });

  it('a window opened meanwhile keeps it', async () => {
    const { other, done, answer } = boxes();
    other.focus();
    answer();
    await done;
    expect(document.activeElement).toBe(other);
  });

  it('comes back when what had it is gone', async () => {
    const { text, other, done, answer } = boxes();
    other.focus();
    other.remove();
    answer();
    await done;
    expect(document.activeElement).toBe(text);
  });
});
