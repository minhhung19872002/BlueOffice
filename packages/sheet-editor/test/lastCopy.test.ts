import { describe, expect, it } from 'vitest';
import { LastCopy } from '../src/lastCopy';

describe('LastCopy', () => {
  it('a paste waits for the copy under way, also when that fails', async () => {
    const last = new LastCopy();
    last.setCells('old');
    let end = () => {};
    void last.track(
      new Promise<void>((resolve) => {
        end = () => {
          last.setShapes({ data: '{}', text: 'Chart 1' });
          resolve();
        };
      }),
    );
    const paste = last.settled();
    end();
    expect(await paste).toEqual({ shapes: { data: '{}', text: 'Chart 1' }, cells: null });
    const failed = last.track(Promise.reject(new Error('no clipboard')));
    await expect(failed).rejects.toThrow('no clipboard');
    last.setCells('new');
    expect(await last.settled()).toEqual({ shapes: null, cells: 'new' });
  });

  it('knows the text a failed copy left on the clipboard', async () => {
    const last = new LastCopy();
    last.fail();
    expect(last.isStale('')).toBe(false);
    last.setCells('1\t2\r\n3\t4');
    expect(last.isStale('1\t2\n3\t4\n')).toBe(false);
    last.fail();
    expect(await last.settled()).toEqual({ shapes: null, cells: null });
    last.fail();
    expect(last.isStale('1\t2\n3\t4\n')).toBe(true);
    expect(last.isStale('from elsewhere')).toBe(false);
    last.setCells('new');
    expect(last.isStale('1\t2\n3\t4')).toBe(false);
  });
});
