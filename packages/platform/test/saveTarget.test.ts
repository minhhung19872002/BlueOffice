import { describe, expect, it, vi } from 'vitest';
import {
  FileAccessStorage,
  FileSaveError,
  SaveFile,
  sameType,
  savedMessage,
  withFileCalls,
  type FileAccess,
} from '../src';
import { DesktopFileAccess } from '../src/desktop';
import type { ReplaceResult } from '../src';

const bytes = new Uint8Array([1]);

function access(answer: ReplaceResult, dialog: string | null = 'C:\\d\\typed.docx') {
  return {
    openFile: vi.fn(async () => ({ name: 'a.docx', path: 'C:\\d\\a.docx', bytes })),
    saveFile: vi.fn(async () => dialog),
    replaceFile: vi.fn(async () => answer),
  } satisfies FileAccess;
}

describe('save to the open file', () => {
  it('writes in place without asking', async () => {
    const files = access('saved');
    const f = new SaveFile();
    f.opened('C:\\d\\a.docx');
    expect(await f.save(files, bytes, 'a.docx', '')).toEqual({
      path: 'C:\\d\\a.docx',
      name: 'a.docx',
    });
    expect(files.saveFile).not.toHaveBeenCalled();
  });

  it('asks for a new document once, then keeps the name typed there', async () => {
    const files = access('saved');
    const f = new SaveFile();
    f.opened(null);
    expect((await f.save(files, bytes, 'Untitled.docx', ''))?.name).toBe('typed.docx');
    await f.save(files, bytes, 'typed.docx', '');
    expect(files.saveFile).toHaveBeenCalledTimes(1);
    expect(files.replaceFile).toHaveBeenCalledWith('C:\\d\\typed.docx', bytes);
  });

  it('asks for Save As and for another file type', async () => {
    const files = access('saved');
    const f = new SaveFile();
    f.opened('C:\\d\\a.xls');
    await f.save(files, bytes, 'a.xlsx', '');
    f.opened('C:\\d\\a.docx');
    await f.save(files, bytes, 'a.docx', '', { as: true });
    expect(files.replaceFile).not.toHaveBeenCalled();
    expect(files.saveFile).toHaveBeenCalledTimes(2);
    expect(sameType('A.DOCX', 'b.docx')).toBe(true);
  });

  it('tells when the file could only be written in place', async () => {
    const files = access('inPlace');
    const f = new SaveFile();
    f.opened('C:\\d\\a.docx');
    const saved = await f.save(files, bytes, 'a.docx', '');
    expect(saved).toEqual({ path: 'C:\\d\\a.docx', name: 'a.docx', inPlace: true });
    expect(savedMessage(saved!, 'status.saved')).toBe('fileVariants.savedInPlace');
    expect(savedMessage({}, 'status.saved')).toBe('status.saved');
    const storage = new FileAccessStorage(files);
    const doc = await storage.save((await storage.open())!, bytes);
    expect(doc.inPlace).toBe(true);
    expect(files.saveFile).not.toHaveBeenCalled();
  });

  it('says why when the file cannot be replaced, and a cancel is not a save', async () => {
    const files = access('changed', null);
    const f = new SaveFile();
    f.opened('C:\\d\\a.docx');
    const notify = vi.fn();
    expect(await f.save(files, bytes, 'a.docx', '', { notify })).toBeNull();
    expect(notify).toHaveBeenCalledWith('changed');
  });

  it('downloads each time on the web', async () => {
    const saveFile = vi.fn(async () => 'a.docx');
    const f = new SaveFile();
    f.opened(undefined);
    const files: FileAccess = { openFile: async () => null, saveFile };
    await f.save(files, bytes, 'a.docx', '');
    expect(await f.save(files, bytes, 'a.docx', '')).toEqual({ path: 'a.docx', name: 'a.docx' });
    expect(saveFile).toHaveBeenCalledTimes(2);
  });
});

describe('the file access of the desktop shell', () => {
  it('still saves in place when some of its calls are answered by the shell', async () => {
    const call = vi.fn(async (_cmd: string) => 'saved');
    const files = withFileCalls(
      new DesktopFileAccess(call as unknown as ConstructorParameters<typeof DesktopFileAccess>[0]),
      { openFile: async () => null },
    );
    const f = new SaveFile();
    f.opened('C:\\d\\a.xlsx');
    expect(await f.save(files, bytes, 'a.xlsx', '')).toEqual({
      path: 'C:\\d\\a.xlsx',
      name: 'a.xlsx',
    });
    expect(call.mock.calls.map((c) => c[0])).toEqual(['replace_file']);
    expect(await files.openFile([])).toBeNull();
  });
});

describe('document storage over files', () => {
  it('saves a file handed over by the system in its place', async () => {
    const files = access('saved');
    const s = new FileAccessStorage(files);
    const doc = s.adopt({ name: 'a.docx', path: 'C:\\d\\a.docx', bytes })!;
    expect((await s.save(doc, bytes)).ref.id).toBe('C:\\d\\a.docx');
    expect(files.saveFile).not.toHaveBeenCalled();
    expect(s.adopt({ name: 'a.docx', bytes })).toBeNull();
    expect((await s.saveAs('x.docx', bytes))?.ref.name).toBe('typed.docx');
  });

  it('never reports a save that did not happen', async () => {
    const doc = { name: 'a.docx', path: 'C:\\d\\a.docx', bytes };
    const changed = new FileAccessStorage(access('changed'));
    await expect(changed.save(changed.adopt(doc)!, bytes)).rejects.toMatchObject({
      reason: 'changed',
    });
    const web = new FileAccessStorage({ openFile: async () => null, saveFile: async () => null });
    await expect(web.save(web.adopt(doc)!, bytes)).rejects.toBeInstanceOf(FileSaveError);
  });
});
