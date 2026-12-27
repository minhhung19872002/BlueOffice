import { useEffect, useState } from 'react';

const LOCKS = ['CapsLock', 'NumLock', 'ScrollLock'] as const;
type Locks = Record<(typeof LOCKS)[number], boolean>;
const OFF: Locks = { CapsLock: false, NumLock: false, ScrollLock: false };

/** Which lock keys are on, as the last key showed; nothing is watched while `wanted` is false. */
export function useLockKeys(wanted: boolean): Locks {
  const [locks, setLocks] = useState(OFF);
  useEffect(() => {
    if (!wanted) return;
    const onKey = (e: KeyboardEvent) => {
      const now = (k: keyof Locks) => e.getModifierState?.(k) ?? false;
      setLocks((was) =>
        LOCKS.every((k) => was[k] === now(k))
          ? was
          : { CapsLock: now('CapsLock'), NumLock: now('NumLock'), ScrollLock: now('ScrollLock') },
      );
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('keyup', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('keyup', onKey);
    };
  }, [wanted]);
  return locks;
}
