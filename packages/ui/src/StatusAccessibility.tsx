/**
 * State of the accessibility checker in the status bar, shared by the three apps: a mark and
 * "Good to go" or "Investigate"; a click opens the checker.
 */
import { useEffect, useRef, useState } from 'react';
import styles from './StatusBar.module.css';

/** `null`: not checked yet, nothing is shown. */
export type AccessibilityState = 'good' | 'investigate' | null;

/** What of a check report counts here (`InspectReport` fits). */
export interface AccessibilityReport {
  accessibility: readonly { severity: string }[];
}

/** Tips do not count, as in the reference: a workbook with a sheet named "Sheet1" is good. */
export function accessibilityState(report: AccessibilityReport | null): AccessibilityState {
  if (!report) return null;
  return report.accessibility.some((i) => i.severity !== 'tip') ? 'investigate' : 'good';
}

export interface AccessibilityCheckOptions {
  /** Runs the checker. The last one passed is used. */
  check: () => Promise<AccessibilityReport | null>;
  /** Changes with every edit. */
  revision: unknown;
  /** The document: with another one the old state is not shown any more. */
  document?: unknown;
  /** Off: nothing is checked and nothing shown (no document, item hidden by the user). */
  enabled: boolean;
  /** Quiet time after an edit before the check, in ms. */
  delay?: number;
}

/**
 * Checks the document in the background once editing pauses. A slow check makes the pause before
 * the next one longer, so that a large document does not spend its time being checked.
 */
export function useAccessibilityState({
  check,
  revision,
  document,
  enabled,
  delay = 1500,
}: AccessibilityCheckOptions): AccessibilityState {
  const [found, setFound] = useState<{ of: unknown; state: AccessibilityState }>({
    of: undefined,
    state: null,
  });
  const run = useRef(check);
  useEffect(() => {
    run.current = check;
  }, [check]);
  const cost = useRef(0);
  useEffect(() => {
    if (!enabled) return;
    let stale = false;
    const timer = setTimeout(
      () => {
        const from = performance.now();
        run
          .current()
          .then((report) => {
            cost.current = performance.now() - from;
            if (!stale) setFound({ of: document, state: accessibilityState(report) });
          })
          // A check that fails says nothing about the document.
          .catch(() => {
            if (!stale) setFound({ of: document, state: null });
          });
      },
      Math.max(delay, cost.current * 20),
    );
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [enabled, revision, document, delay]);
  return enabled && found.of === document ? found.state : null;
}

export interface StatusAccessibilityProps {
  state: AccessibilityState;
  /** The texts of both states; also the accessible name. */
  labels: { good: string; investigate: string };
  /** Opens the checker. */
  onOpen: () => void;
}

/** The item of the status bar. */
export function StatusAccessibility({ state, labels, onOpen }: StatusAccessibilityProps) {
  if (!state) return null;
  return (
    <button
      type="button"
      className={`${styles.button} ${styles.accessibility}`}
      data-testid="status-accessibility"
      data-state={state}
      onClick={onOpen}
    >
      {/* Own drawing: a figure with open arms in a ring, with a tick or a dot at its side. */}
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" fill="none">
        <g stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" strokeLinejoin="round">
          <path d="M9.2 14.4A6.5 6.5 0 1 1 14.4 9" />
          <path d="M4.6 6.6 8 7.4l3.4-.8M8 7.4v2.1l-1.5 3M8 9.5l1 1.9" />
          {state === 'good' && <path d="m10.8 12.9 1.5 1.5 2.6-3.2" strokeWidth="1.4" />}
        </g>
        <circle cx="8" cy="4.6" r="1.1" fill="currentColor" />
        {state === 'investigate' && (
          <>
            <path d="M13 10.4v2.4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
            <circle cx="13" cy="14.7" r="0.9" fill="currentColor" />
          </>
        )}
      </svg>
      {labels[state]}
    </button>
  );
}
