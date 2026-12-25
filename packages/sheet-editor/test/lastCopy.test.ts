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
});
