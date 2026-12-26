/**
 * Text typed into a field of the window that the engine gets when the field loses the focus
 * (speaker notes, the outline). Save, print, export and closing need it before that.
 */
import { useLayoutEffect, useRef } from 'react';

interface TypedPart {
  /** The field holds text the engine has not got. */
  pending: () => boolean;
  /** Sends it; the field keeps its text and the focus. */
  send: () => void;
}

export class TypedText {
  private readonly parts = new Set<TypedPart>();

  add(part: TypedPart): () => void {
    this.parts.add(part);
    return () => this.parts.delete(part);
  }

  get pending(): boolean {
    return [...this.parts].some((p) => p.pending());
  }

  send(): void {
    for (const p of this.parts) if (p.pending()) p.send();
  }
}

/** Registers a field; the functions of the latest render are used. */
export function useTypedPart(typed: TypedText | undefined, part: TypedPart): void {
  const latest = useRef(part);
  useLayoutEffect(() => {
    latest.current = part;
  });
  useLayoutEffect(
    () =>
      typed?.add({
        pending: () => latest.current.pending(),
        send: () => latest.current.send(),
      }),
    [typed],
  );
}
