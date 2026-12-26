import * as RD from '@radix-ui/react-dialog';
import { useLayoutEffect, useRef, type PointerEvent, type ReactNode } from 'react';
import styles from './Dialog.module.css';
import { dialogKeyDown, useDialogLabels } from './DialogParts';

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  /** Buttons at the bottom (OK / Cancel …). */
  footer?: ReactNode;
  children?: ReactNode;
  /** Width in px (default 420). */
  width?: number;
  /** `data-testid` of the dialog content. */
  testId?: string;
  /** Rows and margins of a desktop settings dialog: small text, pages on a grey ground. */
  dense?: boolean;
  /** Stays open beside the page, which goes on working; Esc closes it only from inside. */
  modeless?: boolean;
}

/** Dragging the title moves the dialog; its title always stays within reach. */
function moveDialog(e: PointerEvent<HTMLElement>): void {
  const el = e.currentTarget.parentElement;
  if (!el || e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
  const box = el.getBoundingClientRect();
  const dx = e.clientX - (Number.parseFloat(el.style.marginLeft) || 0);
  const dy = e.clientY - (Number.parseFloat(el.style.marginTop) || 0);
  const [startX, startY] = [e.clientX, e.clientY];
  const within = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  const move = (m: globalThis.PointerEvent) => {
    const x = within(
      m.clientX,
      startX + 80 - box.right,
      startX + window.innerWidth - 80 - box.left,
    );
    const y = within(m.clientY, startY - box.top, startY + window.innerHeight - 32 - box.top);
    el.style.marginLeft = `${x - dx}px`;
    el.style.marginTop = `${y - dy}px`;
  };
  const up = () => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', up);
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', up);
}

/** Dialog (Radix Dialog), modal unless `modeless`: focus trap, Escape to close, labelled title. */
export function Dialog({
  open,
  onOpenChange,
  title,
  footer,
  children,
  width,
  testId,
  dense,
  modeless,
}: DialogProps) {
  const labels = useDialogLabels();
  // WCAG 2.4.3: when the dialog goes away, the keyboard goes back to what had focus when it
  // opened. Radix does this when the element is still focusable at that moment; editors
  // that unmount the dialog while re-rendering left the focus on <body>.
  const opener = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    if (!open) return undefined;
    const a = document.activeElement;
    opener.current = a instanceof HTMLElement && a !== document.body ? a : null;
    return () => {
      const el = opener.current;
      requestAnimationFrame(() => {
        const now = document.activeElement;
        if (el?.isConnected && (!now || now === document.body)) el.focus();
      });
    };
  }, [open]);
  return (
    <RD.Root open={open} onOpenChange={onOpenChange} modal={!modeless}>
      <RD.Portal>
        {!modeless && <RD.Overlay className={styles.overlay} />}
        <RD.Content
          className={modeless ? `${styles.content} ${styles.modeless}` : styles.content}
          style={{ width: width ?? 420 }}
          data-testid={testId}
          data-dense={dense || undefined}
          aria-describedby={undefined}
          data-f6-region={modeless ? 'window' : undefined}
          onKeyDown={dialogKeyDown}
          onInteractOutside={modeless ? (e) => e.preventDefault() : undefined}
          onEscapeKeyDown={(e) => {
            const within = e.target instanceof Element && e.target.closest('[role="dialog"]');
            if (modeless && !within) e.preventDefault();
          }}
          onOpenAutoFocus={(e) => {
            // The first field, its text selected, when the dialog names one.
            const el = (e.currentTarget as HTMLElement | null)?.querySelector<HTMLElement>(
              '[data-autofocus]',
            );
            if (!el) return;
            e.preventDefault();
            el.focus();
            if (el instanceof HTMLInputElement && el.type === 'text') el.select();
          }}
        >
          <div className={styles.titleBar} onPointerDown={moveDialog}>
            <RD.Title className={styles.title}>{title}</RD.Title>
            {/* For the mouse: the keyboard has Esc. */}
            <RD.Close className={styles.close} tabIndex={-1} aria-label={labels.close}>
              <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true">
                <path d="m.5.5 9 9m0-9-9 9" stroke="currentColor" fill="none" />
              </svg>
            </RD.Close>
          </div>
          <div className={styles.body}>{children}</div>
          {footer && <div className={styles.footer}>{footer}</div>}
        </RD.Content>
      </RD.Portal>
    </RD.Root>
  );
}
