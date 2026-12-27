import { useId, useState } from 'react';
import { useTranslation } from '@blueoffice/i18n';
import {
  setSeparatorsPref,
  useSeparatorsPref,
  validSeparators,
  type Separators,
} from '@blueoffice/ui';

/**
 * File › Options › Advanced: the number separators of the system, or the person's own ones. Own
 * separators take effect once both are usable.
 */
export function SeparatorOptions({ system }: { system: Separators }) {
  const { t } = useTranslation();
  const own = useSeparatorsPref();
  const [draft, setDraft] = useState<Separators | null>(null);
  const error = useId();
  const shown = draft ?? own ?? system;
  const bad = own !== null && draft !== null && !validSeparators(draft);

  const change = (part: Partial<Separators>) => {
    const next = { ...shown, ...part };
    if (validSeparators(next)) {
      setDraft(null);
      setSeparatorsPref(next);
    } else setDraft(next);
  };

  const field = (part: keyof Separators) => (
    <label>
      {t(`sheetEditor.separators.${part}`)}
      <input
        type="text"
        maxLength={1}
        size={2}
        data-testid={`separator-${part}`}
        disabled={own === null}
        aria-invalid={bad}
        aria-describedby={bad ? error : undefined}
        value={shown[part]}
        onFocus={(e) => e.target.select()}
        onChange={(e) => change({ [part]: e.target.value })}
      />
    </label>
  );

  return (
    <>
      <label>
        <input
          type="checkbox"
          data-testid="separators-system"
          checked={own === null}
          onChange={(e) => {
            setDraft(null);
            setSeparatorsPref(e.target.checked ? null : system);
          }}
        />
        {t('sheetEditor.separators.system')}
      </label>
      {field('decimal')}
      {field('thousands')}
      {bad && (
        <p id={error} role="alert">
          {t('sheetEditor.separators.invalid')}
        </p>
      )}
    </>
  );
}
