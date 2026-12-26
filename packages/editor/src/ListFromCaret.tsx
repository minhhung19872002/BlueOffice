/**
 * The multilevel list dialog filled from the document (DOC-LIST-001): the list at the caret,
 * which OK changes for all its paragraphs (or makes a new one), or a list style.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, ListDef } from '@blueoffice/platform';
import { useEffect, useState } from 'react';
import { DefineListDialog } from './ListDialogs';

type Send = (cmd: EditCommand) => Promise<EditResult | null>;

export interface ListFromCaretProps {
  query: Send;
  run: Send;
  /** Modify this list style instead of the list at the caret. */
  style?: string | undefined;
  /** Define a new list style (asks for its name). */
  newStyle?: boolean | undefined;
  onClose: () => void;
}

export function ListFromCaret({ query, run, style, newStyle, onClose }: ListFromCaretProps) {
  const { t } = useTranslation();
  const [def, setDef] = useState<ListDef | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'listDefinition', ...(style ? { style } : {}) }).then((r) => {
      if (live) setDef(r?.listDef ?? { level: 0, levels: [], styles: [] });
    });
    return () => {
      live = false;
    };
  }, [query, style]);
  if (!def) return null;
  const inList = def.levels.length > 0;
  const styleName = def.styles.find((s) => s.id === style)?.name ?? style ?? '';
  return (
    <DefineListDialog
      initial={inList ? def.levels : undefined}
      initialLevel={def.level}
      canChange={inList && !style && !newStyle}
      askName={!!newStyle}
      fixed={!!style}
      title={
        style
          ? t('listDialog.modifyStyleTitle', { name: styleName })
          : newStyle
            ? t('listDialog.newStyleTitle')
            : undefined
      }
      error={error}
      onClose={onClose}
      onApply={(levels, apply, how) => {
        const cmd: EditCommand = style
          ? { cmd: 'changeList', style, levels }
          : newStyle
            ? { cmd: 'defineListStyle', name: how.name, levels, apply }
            : how.change
              ? { cmd: 'changeList', levels }
              : { cmd: 'defineList', levels, apply };
        void run(cmd).then((r) => {
          if (r?.error && newStyle) setError(t(`docStyles.errors.${r.error}`));
          else onClose();
        });
      }}
    />
  );
}
