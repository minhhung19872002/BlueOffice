/**
 * Document properties of the Info page: read as plain text; one that can be changed turns into a
 * field under the pointer and with the focus. Typed values are kept on leaving or with Enter,
 * Escape puts the old one back.
 */
import { useId, useState, type ReactNode } from 'react';
import styles from './BackstageProperties.module.css';

/** One property. */
export interface BackstageField {
  id: string;
  label: string;
  value: string;
  /** Shown as text (size, dates, last saved by). */
  readOnly?: boolean;
  multiline?: boolean;
  /** Shown in place of a missing value. */
  placeholder?: string;
  /** A person: shown with the initials. */
  person?: boolean;
}

export interface BackstageFieldGroup {
  id: string;
  title: string;
  fields: readonly BackstageField[];
  /** Below the fields. */
  more?: ReactNode;
}

export function BackstageProperties({
  groups,
  onChange,
  disabled,
}: {
  groups: readonly BackstageFieldGroup[];
  onChange: (id: string, value: string) => void;
  disabled?: boolean;
}) {
  return (
    <>
      {groups.map((g) => (
        <section key={g.id} className={styles.group} aria-label={g.title}>
          <h2>{g.title}</h2>
          {g.fields.length > 0 && (
            <dl>
              {g.fields.map((f) => (
                <Property key={f.id} field={f} onChange={onChange} disabled={disabled} />
              ))}
            </dl>
          )}
          {g.more}
        </section>
      ))}
    </>
  );
}

/** First letters of the first and the last name. */
export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const of = (w: string | undefined) => Array.from(w ?? '')[0] ?? '';
  return (of(words[0]) + (words.length > 1 ? of(words.at(-1)) : '')).toLocaleUpperCase();
}

function Property({
  field,
  onChange,
  disabled,
}: {
  field: BackstageField;
  onChange: (id: string, value: string) => void;
  disabled?: boolean;
}) {
  const [draft, setDraft] = useState(field.value);
  // A new value from the engine replaces the draft.
  const [shown, setShown] = useState(field.value);
  if (shown !== field.value) {
    setShown(field.value);
    setDraft(field.value);
  }
  const id = useId();
  const commit = () => {
    if (draft !== field.value) onChange(field.id, draft);
  };
  const common = {
    id,
    className: styles.input,
    value: draft,
    disabled,
    placeholder: field.placeholder,
    'data-testid': `prop-${field.id}`,
    onChange: (e: { target: { value: string } }) => setDraft(e.target.value),
    onBlur: commit,
    onKeyDown: (e: React.KeyboardEvent) => {
      if (e.key === 'Enter' && !field.multiline) {
        e.preventDefault();
        commit();
      } else if (e.key === 'Escape' && draft !== field.value) {
        e.preventDefault();
        e.stopPropagation();
        setDraft(field.value);
      }
    },
  };
  const person = field.person && field.value.trim() && (
    <span className={styles.person} aria-hidden="true">
      {initials(field.value)}
    </span>
  );
  return (
    <>
      <dt>{field.readOnly ? field.label : <label htmlFor={id}>{field.label}</label>}</dt>
      {field.readOnly ? (
        <dd>
          {person}
          <span data-testid={`prop-${field.id}`}>{field.value || '—'}</span>
        </dd>
      ) : (
        <dd>
          {person}
          {field.multiline ? <textarea {...common} rows={2} /> : <input {...common} type="text" />}
        </dd>
      )}
    </>
  );
}
