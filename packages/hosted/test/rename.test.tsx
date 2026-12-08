// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { HostedChrome, renameSession, type HostedSession } from '../src';

afterEach(cleanup);

describe('Rename from the editor (WOPI RenameFile)', () => {
  it('edits the name without its extension and shows the host refusal', async () => {
    const onRename = vi
      .fn<(name: string) => Promise<unknown>>()
      .mockRejectedValueOnce(new Error('A file with this name already exists.'))
      .mockResolvedValue(undefined);
    render(
      <HostedChrome
        ui={{ showRename: true }}
        appName="BlueDoc"
        fileName="Báo cáo.docx"
        language="en-US"
        theme="light"
        onRename={onRename}
      />,
    );
    fireEvent.click(screen.getByTestId('hosted-rename'));
    const input = screen.getByTestId('hosted-rename-input') as HTMLInputElement;
    expect(input.value).toBe('Báo cáo');
    fireEvent.change(input, { target: { value: 'Taken' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect((await screen.findByTestId('hosted-rename-error')).textContent).toContain(
      'already exists',
    );
    expect(onRename).toHaveBeenLastCalledWith('Taken.docx');

    fireEvent.change(input, { target: { value: 'Kế hoạch 2027' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(screen.queryByTestId('hosted-rename-input')).toBeNull());
    expect(onRename).toHaveBeenLastCalledWith('Kế hoạch 2027.docx');
    expect(screen.queryByTestId('hosted-rename-error')).toBeNull();
  });

  it('is not editable without permission', () => {
    render(
      <HostedChrome
        ui={{ brandName: 'BlueDrive' }}
        appName="BlueDoc"
        fileName="a.docx"
        language="en-US"
        theme="light"
      />,
    );
    expect(screen.queryByTestId('hosted-rename')).toBeNull();
  });

  it('posts the name with the session token and surfaces the server detail', async () => {
    const session = { sessionId: 's1', sessionToken: 't1' } as HostedSession;
    const fetchImpl = vi
      .fn()
      .mockResolvedValueOnce({ ok: true, status: 200, json: async () => ({ name: 'Plan.docx' }) })
      .mockResolvedValueOnce({
        ok: false,
        status: 400,
        json: async () => ({ detail: 'Name taken' }),
      });
    await expect(renameSession('https://api', session, 'Plan.docx', fetchImpl)).resolves.toBe(
      'Plan.docx',
    );
    expect(fetchImpl.mock.calls[0]![0]).toBe('https://api/api/sessions/s1/rename');
    expect(fetchImpl.mock.calls[0]![1]).toMatchObject({
      method: 'POST',
      headers: { 'x-session-token': 't1' },
      body: JSON.stringify({ name: 'Plan.docx' }),
    });
    await expect(renameSession('https://api', session, 'x.docx', fetchImpl)).rejects.toThrow(
      'Name taken',
    );
  });
});
