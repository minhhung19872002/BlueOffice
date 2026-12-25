// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DirtyState, HostedBanner, HostedStatus, SessionMode } from '../src';

afterEach(cleanup);

function show(copy = true) {
  const mode = new SessionMode('edit');
  const status = new HostedStatus();
  const dirty = new DirtyState();
  const downloadCopy = vi.fn(() => Promise.resolve());
  render(
    <HostedBanner
      mode={mode}
      status={status}
      language="en-US"
      file={{ dirty, ...(copy ? { downloadCopy } : {}) }}
    />,
  );
  return { mode, status, dirty, downloadCopy };
}

describe('HostedBanner', () => {
  it('says that a save was refused until one succeeds, and offers a copy', () => {
    const { status, downloadCopy } = show();
    expect(screen.queryByTestId('hosted-banner')).toBeNull();
    act(() => status.setRefused('failed'));
    expect(screen.getByTestId('hosted-banner').textContent).toContain('Not saved');
    fireEvent.click(screen.getByTestId('hosted-download-copy'));
    expect(downloadCopy).toHaveBeenCalledTimes(1);
    act(() => status.setRefused(null));
    expect(screen.queryByTestId('hosted-banner')).toBeNull();
  });

  it('offers a copy after access was revoked only when edits are lost', () => {
    const { mode, dirty } = show();
    act(() => mode.set('revoked'));
    expect(screen.queryByTestId('hosted-download-copy')).toBeNull();
    act(() => dirty.set(true));
    expect(screen.getByTestId('hosted-banner').textContent).toContain('were not saved');
    expect(screen.getByTestId('hosted-download-copy')).toBeTruthy();
  });

  it('offers no copy when the host forbids them', () => {
    const { status } = show(false);
    act(() => status.setRefused('no-access'));
    expect(screen.getByTestId('hosted-banner').textContent).toContain('no longer have access');
    expect(screen.queryByTestId('hosted-download-copy')).toBeNull();
  });
});
