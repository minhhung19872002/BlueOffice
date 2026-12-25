// @vitest-environment happy-dom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  accessibilityState,
  StatusAccessibility,
  useAccessibilityState,
  type AccessibilityReport,
} from '../src';

const labels = { good: 'Accessibility: Good to go', investigate: 'Accessibility: Investigate' };
const report = (...severities: string[]): AccessibilityReport => ({
  accessibility: severities.map((severity) => ({ severity })),
});

function Probe(p: {
  check: () => Promise<AccessibilityReport | null>;
  revision: number;
  document?: string;
  enabled?: boolean;
}) {
  const state = useAccessibilityState({ enabled: true, delay: 100, ...p });
  return <StatusAccessibility state={state} labels={labels} onOpen={() => {}} />;
}

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
const item = () => screen.queryByTestId('status-accessibility')?.textContent ?? null;

describe('accessibility in the status bar', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it('counts errors and warnings, not tips', () => {
    expect(accessibilityState(null)).toBeNull();
    expect(accessibilityState(report())).toBe('good');
    expect(accessibilityState(report('tip'))).toBe('good');
    expect(accessibilityState(report('tip', 'warning'))).toBe('investigate');
  });

  it('opens the checker', () => {
    const open = vi.fn();
    render(<StatusAccessibility state="investigate" labels={labels} onOpen={open} />);
    fireEvent.click(screen.getByRole('button', { name: labels.investigate }));
    expect(open).toHaveBeenCalledOnce();
  });

  it('checks once after a row of edits', async () => {
    const check = vi.fn(async () => report('error'));
    const { rerender } = render(<Probe check={check} revision={0} />);
    await wait(60);
    rerender(<Probe check={check} revision={1} />);
    await wait(60);
    expect(check).not.toHaveBeenCalled();
    expect(item()).toBeNull();
    await wait(60);
    expect(check).toHaveBeenCalledOnce();
    expect(item()).toBe(labels.investigate);
    // The state stays while the next check is waited for.
    const good = vi.fn(async () => report());
    rerender(<Probe check={good} revision={2} />);
    expect(item()).toBe(labels.investigate);
    await wait(120);
    expect(item()).toBe(labels.good);
  });

  it('shows nothing of the document before, or when it is off', async () => {
    const check = async () => report('error');
    const { rerender } = render(<Probe check={check} revision={0} document="a" />);
    await wait(120);
    expect(item()).toBe(labels.investigate);
    rerender(<Probe check={check} revision={0} document="b" />);
    expect(item()).toBeNull();
    await wait(120);
    rerender(<Probe check={check} revision={0} document="b" enabled={false} />);
    expect(item()).toBeNull();
  });

  it('says nothing when the check fails', async () => {
    render(<Probe check={() => Promise.reject(new Error('closed'))} revision={0} />);
    await wait(120);
    expect(item()).toBeNull();
  });
});
