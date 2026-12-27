/**
 * Home › Paragraph › Sort: the selected paragraphs by up to three keys — the paragraph or one
 * of its fields —, with a heading paragraph, the separator, letter case and alphabet.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand } from '@blueoffice/platform';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
} from '@blueoffice/ui';
import { useState } from 'react';

type SortType = 'text' | 'number' | 'date';
interface Key {
  /** `none`, `all` (the paragraph) or a field number from 1. */
  what: string;
  by: SortType;
  descending: boolean;
}
type Separator = 'tab' | 'comma' | 'other';
interface Options {
  separator: Separator;
  other: string;
  caseSensitive: boolean;
  alphabet: 'vi' | 'en';
}

/** Fields offered: a list with more is a table. */
const FIELDS = ['1', '2', '3', '4', '5', '6', '7', '8', '9'] as const;

export function SortTextDialog({
  onSort,
  onClose,
}: {
  onSort: (cmd: EditCommand) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const [keys, setKeys] = useState<Key[]>([
    { what: 'all', by: 'text', descending: false },
    { what: 'none', by: 'text', descending: false },
    { what: 'none', by: 'text', descending: false },
  ]);
  const [header, setHeader] = useState(false);
  const [dayFirst, setDayFirst] = useState(true);
  const [options, setOptions] = useState<Options>({
    separator: 'tab',
    other: '-',
    caseSensitive: false,
    alphabet: i18n.language.startsWith('vi') ? 'vi' : 'en',
  });
  const [optionsOpen, setOptionsOpen] = useState(false);
  const used = keys.filter((k) => k.what !== 'none');
  const set = (i: number, patch: Partial<Key>) =>
    setKeys((all) => all.map((k, n) => (n === i ? { ...k, ...patch } : k)));

  const apply = () => {
    const { separator, other, caseSensitive, alphabet } = options;
    onSort({
      cmd: 'sortText',
      keys: used.map(({ what, by, descending }) => ({
        ...(what === 'all' ? {} : { field: Number(what) - 1 }),
        by,
        descending,
      })),
      separator: { tab: '\t', comma: ',', other: other || '\t' }[separator],
      header,
      caseSensitive,
      dayFirst,
      plainLetters: alphabet === 'en',
    });
    onClose();
  };

  return (
    <>
      <Dialog
        open
        dense
        onOpenChange={(o) => !o && onClose()}
        title={t('sortText.title')}
        width={480}
        testId="sort-text-dialog"
        footer={
          <DialogButtons onOk={apply} onCancel={onClose} testId="sort-text-ok">
            <DialogButton
              text={t('sortText.options')}
              testId="sort-text-options"
              onClick={() => setOptionsOpen(true)}
            />
          </DialogButtons>
        }
      >
        {keys.map((k, i) => {
          // The test ids of the first key are those of the dialog with one key.
          const id = (name: string) => `sort-text-${name}${i ? `-${i + 1}` : ''}`;
          const title = t(i ? 'sortText.thenBy' : 'sortText.sortBy');
          const off = k.what === 'none';
          return (
            <DialogGroup key={i} title={title}>
              <div style={{ display: 'flex', gap: 12, alignItems: 'center' }}>
                <select
                  aria-label={accelText(title)}
                  data-testid={id('by')}
                  data-autofocus={!i || undefined}
                  style={{ width: 130 }}
                  value={k.what}
                  onChange={(e) => set(i, { what: e.target.value })}
                >
                  {i > 0 && <option value="none">{t('sortText.none')}</option>}
                  <option value="all">{t('sortText.paragraphs')}</option>
                  {FIELDS.map((f) => (
                    <option key={f} value={f}>
                      {t('sortText.field', { n: f })}
                    </option>
                  ))}
                </select>
                <DialogField text={t('sortText.type')}>
                  <select
                    data-testid={id('type')}
                    disabled={off}
                    value={k.by}
                    onChange={(e) => set(i, { by: e.target.value as SortType })}
                  >
                    {(['text', 'number', 'date'] as const).map((b) => (
                      <option key={b} value={b}>
                        {t(`sortText.${b}`)}
                      </option>
                    ))}
                  </select>
                </DialogField>
                <div role="radiogroup" aria-label={t('sortText.order')}>
                  {(['ascending', 'descending'] as const).map((d) => (
                    <DialogField key={d} text={t(`sortText.${d}`)} reverse>
                      <input
                        type="radio"
                        name={`sort-order-${i}`}
                        data-testid={id(d)}
                        disabled={off}
                        checked={k.descending === (d === 'descending')}
                        onChange={() => set(i, { descending: d === 'descending' })}
                      />
                    </DialogField>
                  ))}
                </div>
              </div>
            </DialogGroup>
          );
        })}
        <DialogGroup title={t('sortText.list')}>
          <DialogCheck
            text={t('sortText.header')}
            checked={header}
            onChange={setHeader}
            testId="sort-text-header"
          />
          {used.some((k) => k.by === 'date') && (
            <DialogCheck
              text={t('sortText.dayFirst')}
              checked={dayFirst}
              onChange={setDayFirst}
              testId="sort-text-day-first"
            />
          )}
        </DialogGroup>
      </Dialog>
      {optionsOpen && (
        <SortOptionsDialog
          value={options}
          onOk={setOptions}
          onClose={() => setOptionsOpen(false)}
        />
      )}
    </>
  );
}

function SortOptionsDialog({
  value,
  onOk,
  onClose,
}: {
  value: Options;
  onOk: (o: Options) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [o, setO] = useState(value);
  return (
    <Dialog
      open
      dense
      onOpenChange={(v) => !v && onClose()}
      title={t('sortText.optionsTitle')}
      width={320}
      testId="sort-options-dialog"
      footer={
        <DialogButtons
          onOk={() => {
            onOk(o);
            onClose();
          }}
          onCancel={onClose}
          testId="sort-options-ok"
        />
      }
    >
      <DialogGroup title={t('sortText.separator')}>
        <div role="radiogroup" aria-label={accelText(t('sortText.separator'))}>
          {(['tab', 'comma', 'other'] as const).map((s) => (
            <DialogField key={s} text={t(`sortText.separators.${s}`)} reverse>
              <input
                type="radio"
                name="sort-separator"
                data-testid={`sort-separator-${s}`}
                checked={o.separator === s}
                onChange={() => setO({ ...o, separator: s })}
              />
            </DialogField>
          ))}
        </div>
        <input
          aria-label={t('sortText.otherText')}
          data-testid="sort-separator-text"
          maxLength={3}
          style={{ width: 48 }}
          value={o.other}
          onChange={(e) => setO({ ...o, separator: 'other', other: e.target.value })}
        />
      </DialogGroup>
      <DialogGroup title={t('sortText.sortOptions')}>
        <DialogCheck
          text={t('sortText.caseSensitive')}
          checked={o.caseSensitive}
          onChange={(caseSensitive) => setO({ ...o, caseSensitive })}
          testId="sort-case"
        />
        <DialogField text={t('sortText.language')} width={90}>
          <select
            data-testid="sort-language"
            value={o.alphabet}
            onChange={(e) => setO({ ...o, alphabet: e.target.value as Options['alphabet'] })}
          >
            <option value="vi">{t('sortText.languages.vi')}</option>
            <option value="en">{t('sortText.languages.en')}</option>
          </select>
        </DialogField>
      </DialogGroup>
    </Dialog>
  );
}
