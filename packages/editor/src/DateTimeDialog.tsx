import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useMemo, useState } from 'react';
import styles from './Editor.module.css';

/** Date-time pictures offered per language (field switch \@, ECMA-376 Part 1, §17.16.4.1). */
export const DATE_TIME_PICTURES: Record<'en-US' | 'vi-VN', string[]> = {
  'en-US': [
    'M/d/yyyy',
    'dddd, MMMM d, yyyy',
    'MMMM d, yyyy',
    'M/d/yy',
    'yyyy-MM-dd',
    'd-MMM-yy',
    'M.d.yyyy',
    'MMM. d, yy',
    'd MMMM yyyy',
    'MMMM yy',
    'MMM-yy',
    'M/d/yyyy h:mm am/pm',
    'M/d/yyyy h:mm:ss am/pm',
    'h:mm am/pm',
    'h:mm:ss am/pm',
    'HH:mm',
    'HH:mm:ss',
  ],
  'vi-VN': [
    'dd/MM/yyyy',
    'd/M/yyyy',
    'dd/MM/yy',
    'yyyy-MM-dd',
    'dd.MM.yyyy',
    'MM/yyyy',
    'dd/MM/yyyy HH:mm',
    'dd/MM/yyyy HH:mm:ss',
    'HH:mm',
    'HH:mm:ss',
  ],
};

const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];
const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

/** Formats `d` with a date-time picture (the subset of §17.16.4.1 the dialog offers). */
export function formatDatePicture(d: Date, picture: string): string {
  const pad = (n: number, w = 2) => String(n).padStart(w, '0');
  const h12 = d.getHours() % 12 || 12;
  const tokens: [RegExp, () => string][] = [
    [/^yyyy/, () => String(d.getFullYear())],
    [/^yy/, () => pad(d.getFullYear() % 100)],
    [/^MMMM/, () => MONTHS[d.getMonth()] ?? ''],
    [/^MMM/, () => (MONTHS[d.getMonth()] ?? '').slice(0, 3)],
    [/^MM/, () => pad(d.getMonth() + 1)],
    [/^M/, () => String(d.getMonth() + 1)],
    [/^dddd/, () => DAYS[d.getDay()] ?? ''],
    [/^ddd/, () => (DAYS[d.getDay()] ?? '').slice(0, 3)],
    [/^dd/, () => pad(d.getDate())],
    [/^d/, () => String(d.getDate())],
    [/^HH/, () => pad(d.getHours())],
    [/^H/, () => String(d.getHours())],
    [/^hh/, () => pad(h12)],
    [/^h/, () => String(h12)],
    [/^mm/, () => pad(d.getMinutes())],
    [/^ss/, () => pad(d.getSeconds())],
    [/^am\/pm/i, () => (d.getHours() < 12 ? 'AM' : 'PM')],
  ];
  let out = '';
  let rest = picture;
  while (rest) {
    const hit = tokens.find(([re]) => re.test(rest));
    if (hit) {
      const m = hit[0].exec(rest)?.[0] ?? '';
      out += hit[1]();
      rest = rest.slice(m.length);
    } else {
      out += rest[0];
      rest = rest.slice(1);
    }
  }
  return out;
}

/**
 * Insert › Date & Time: the current date / time in a chosen format, as text or as a DATE
 * field that updates (§17.16.5.16 DATE, §17.16.5.68 TIME).
 */
export function DateTimeDialog({
  language,
  run,
  onClose,
  now = new Date(),
}: {
  language: string;
  run: (cmd: EditCommand) => Promise<unknown>;
  onClose: () => void;
  now?: Date;
}) {
  const { t } = useTranslation();
  const pictures = DATE_TIME_PICTURES[language === 'vi-VN' ? 'vi-VN' : 'en-US'];
  const [picked, setPicked] = useState(0);
  const [update, setUpdate] = useState(false);
  const samples = useMemo(() => pictures.map((p) => formatDatePicture(now, p)), [pictures, now]);
  const apply = async () => {
    const picture = pictures[picked] ?? pictures[0] ?? 'M/d/yyyy';
    if (update) {
      const timeOnly = !/[yMd]/.test(picture);
      await run({ cmd: 'insertField', instr: `${timeOnly ? 'TIME' : 'DATE'} \\@ "${picture}"` });
    } else {
      await run({ cmd: 'insertText', text: samples[picked] ?? '' });
    }
    onClose();
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dateTimeDialog.title')}
      testId="date-time-dialog"
      footer={
        <>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="date-time-ok"
            onClick={() => void apply()}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <label className={styles.field}>
        <span>{t('dateTimeDialog.formats')}</span>
      </label>
      <select
        size={Math.min(10, samples.length)}
        className={styles.dateTimeList}
        data-testid="date-time-formats"
        aria-label={t('dateTimeDialog.formats')}
        value={String(picked)}
        onChange={(e) => setPicked(Number(e.target.value))}
        onDoubleClick={() => void apply()}
      >
        {samples.map((s, i) => (
          <option key={pictures[i]} value={String(i)}>
            {s}
          </option>
        ))}
      </select>
      <label className={styles.field}>
        <input
          type="checkbox"
          data-testid="date-time-update"
          checked={update}
          onChange={(e) => setUpdate(e.target.checked)}
        />
        {t('dateTimeDialog.update')}
      </label>
    </Dialog>
  );
}
