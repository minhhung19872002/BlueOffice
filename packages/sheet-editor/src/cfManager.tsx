/**
 * Conditional Formatting Rules Manager: the rules of the selection or of a sheet in the order
 * they are tried. Changes show on the grid at once; Cancel takes them back, OK makes them one
 * undo step.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { CfOp, CfRuleInfo, CfRuleSpec, SheetHost, SheetRange } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons, DialogField } from '@blueoffice/ui';
import { useCallback, useEffect, useRef, useState } from 'react';
import css from './cfRules.module.css';
import { FormatPreview } from './cfFormat';
import { BarPicture, IconPicture } from './cfPresets';
import { useIconPictures } from './cfMenu';
import { CfRuleDialog } from './cfRuleDialog';
import { infoText, overlaps, parseRanges } from './cfText';
import { RuleIcon } from './ruleIcons';
import { hexOf } from './themeColor';
import { PickButton, useRangePick, type PickRange } from './rangePick';

export function CfManagerDialog({
  host,
  sheet: firstSheet,
  sheets = [],
  selection,
  inPivot,
  pick,
  onClose,
  onDone,
  fail,
}: {
  host: SheetHost;
  sheet: number;
  /** Names of the sheets, to show the rules of another one. */
  sheets?: readonly string[];
  /** The selected ranges; left out: the rules of the sheet. */
  selection?: SheetRange[];
  inPivot?: boolean;
  pick?: PickRange;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  fail: (e: unknown) => void;
}) {
  const { t } = useTranslation();
  const [sheet, setSheet] = useState(firstSheet);
  const [onlySelection, setOnlySelection] = useState(false);
  const [all, setAll] = useState<CfRuleInfo[] | null>(null);
  const [selected, setSelected] = useState(0);
  const [asking, setAsking] = useState<'new' | 'edit' | null>(null);
  const [ranges, setRanges] = useState<Record<string, string>>({});
  /** Undo steps there were before the dialog, and those made in it. */
  const since = useRef<number | null>(null);
  const steps = useRef(0);
  const icons = useIconPictures(host);
  const { picking, start } = useRangePick(pick);

  const load = useCallback(async () => {
    const r = await host.exec<{ rules: CfRuleInfo[] }>({ cmd: 'listCf', sheet });
    setAll(r?.rules ?? []);
    setRanges({});
  }, [host, sheet]);

  useEffect(() => {
    void host
      .exec<{ history: number } | null>({ cmd: 'historyLen' })
      .then((h) => {
        since.current ??= typeof h?.history === 'number' ? h.history : null;
      })
      .catch(() => undefined);
  }, [host]);

  useEffect(() => {
    let live = true;
    host
      .exec<{ rules: CfRuleInfo[] }>({ cmd: 'listCf', sheet })
      .then((r) => live && setAll(r?.rules ?? []))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [host, sheet, fail]);

  const rules = (all ?? []).filter(
    (r) =>
      !onlySelection ||
      parseRanges(r.range).some((a) => (selection ?? []).some((b) => overlaps(a, b))),
  );
  const change = async (work: () => Promise<unknown>, select?: number) => {
    try {
      await work();
      steps.current += 1;
      await onDone();
      await load();
      if (select !== undefined) setSelected(select);
    } catch (e) {
      fail(e);
      await load().catch(fail);
    }
  };
  const run = (r: CfRuleInfo, op: CfOp, select?: number) =>
    change(() => host.exec({ cmd: 'editCf', sheet, block: r.block, rule: r.rule, op }), select);
  const add = (rule: CfRuleSpec, on: SheetRange[], pivot = false) => {
    const [range, ...more] = on;
    if (!range) return Promise.resolve();
    return change(
      () =>
        host.exec({
          cmd: 'addCf',
          sheet,
          range,
          ...(more.length ? { more } : {}),
          rule,
          pivot,
        }),
      0,
    );
  };
  const finish = async (keep: boolean) => {
    try {
      if (keep) {
        if (since.current !== null && steps.current > 1)
          await host.exec({ cmd: 'mergeHistory', since: since.current });
      } else if (steps.current > 0) {
        const now = await host.exec<{ history: number } | null>({ cmd: 'historyLen' });
        const n =
          since.current !== null && typeof now?.history === 'number'
            ? now.history - since.current
            : steps.current;
        for (let i = 0; i < n; i += 1) await host.undo();
        await onDone();
      }
    } catch (e) {
      fail(e);
    }
    onClose();
  };
  const current = rules[selected];
  const key = (r: CfRuleInfo) => `${r.block}:${r.rule}`;
  const setRange = (r: CfRuleInfo, v: string | undefined) => {
    if (v !== undefined && v.replace(/^=/, '') !== r.range)
      void run(r, { op: 'setRange', range: v.replace(/^=/, '') });
  };

  const look = (s: CfRuleSpec | null) => {
    if (!s) return null;
    if ('style' in s) return <FormatPreview style={s.style} />;
    if (s.kind === 'dataBar')
      return <BarPicture color={hexOf(s.color)} gradient={s.options?.gradient !== false} />;
    if (s.kind === 'colorScale')
      return (
        <span
          className={css.scale}
          style={{
            background: `linear-gradient(to right, ${[s.minColor, s.midColor, s.maxColor]
              .filter(Boolean)
              .map((c) => `#${hexOf(c ?? '')}`)
              .join(', ')})`,
          }}
        />
      );
    if (s.kind !== 'iconSet') return null;
    return (
      <span className={css.icons}>
        {[...(icons[s.set] ?? [])].reverse().map((shapes, i) => (
          <IconPicture key={i} shapes={shapes} />
        ))}
      </span>
    );
  };

  if (picking) return null;
  if (asking)
    return (
      <CfRuleDialog
        rule={asking === 'edit' ? (current?.spec ?? undefined) : undefined}
        inPivot={inPivot}
        pick={pick}
        onClose={() => setAsking(null)}
        onRule={(rule, pivot) => {
          setAsking(null);
          if (asking === 'edit' && current) void run(current, { op: 'replace', rule }, selected);
          else void add(rule, selection ?? [], pivot);
        }}
      />
    );
  return (
    <Dialog
      open
      dense
      onOpenChange={(o) => !o && void finish(false)}
      title={t('sheetDlg.cf.managerTitle')}
      width={680}
      testId="cf-manager"
      footer={
        <DialogButtons
          testId="cf-manager-ok"
          onOk={() => void finish(true)}
          onCancel={() => void finish(false)}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        />
      }
    >
      <DialogField text={t('sheetDlg.cf.showFor')}>
        <select
          className={css.scope}
          data-testid="cf-manager-scope"
          value={onlySelection ? 'selection' : String(sheet)}
          onChange={(e) => {
            const own = e.target.value === 'selection';
            setOnlySelection(own);
            setSheet(own ? firstSheet : Number(e.target.value));
            setSelected(0);
          }}
        >
          {selection && <option value="selection">{t('sheetDlg.cf.scopeSelection')}</option>}
          <option value={firstSheet}>{t('sheetDlg.cf.scopeSheet')}</option>
          {sheets.map((name, i) =>
            i === firstSheet ? null : (
              <option key={name} value={i}>
                {t('sheetDlg.cf.scopeOther', { name })}
              </option>
            ),
          )}
        </select>
      </DialogField>
      <div className={css.actions}>
        {selection && (
          <DialogButton
            text={t('sheetDlg.cf.new')}
            icon={<RuleIcon kind="new" />}
            testId="cf-new"
            disabled={sheet !== firstSheet}
            onClick={() => setAsking('new')}
          />
        )}
        <DialogButton
          text={t('sheetDlg.cf.edit')}
          icon={<RuleIcon kind="edit" />}
          testId="cf-edit"
          disabled={!current?.spec}
          onClick={() => setAsking('edit')}
        />
        <DialogButton
          text={t('sheetDlg.cf.delete')}
          icon={<RuleIcon kind="delete" />}
          testId="cf-delete"
          disabled={!current}
          onClick={() => current && void run(current, { op: 'delete' }, Math.max(0, selected - 1))}
        />
        <DialogButton
          text={t('sheetDlg.cf.duplicate')}
          icon={<RuleIcon kind="copy" />}
          testId="cf-duplicate"
          disabled={!current?.spec}
          onClick={() =>
            current?.spec && void add(current.spec, parseRanges(current.range), current.pivot)
          }
        />
        <DialogButton
          text={t('sheetDlg.cf.up')}
          iconOnly
          icon={<RuleIcon kind="up" />}
          testId="cf-move-up"
          disabled={!current || selected === 0}
          onClick={() => current && void run(current, { op: 'moveUp' }, selected - 1)}
        />
        <DialogButton
          text={t('sheetDlg.cf.down')}
          iconOnly
          icon={<RuleIcon kind="down" />}
          testId="cf-move-down"
          disabled={!current || selected >= rules.length - 1}
          onClick={() => current && void run(current, { op: 'moveDown' }, selected + 1)}
        />
      </div>
      {all !== null && rules.length === 0 ? (
        <p data-testid="cf-manager-empty">
          {t(onlySelection ? 'sheetDlg.cf.noneHere' : 'sheetEditor.cfm.empty')}
        </p>
      ) : (
        <div className={css.list}>
          <table className={css.table}>
            <thead>
              <tr>
                <th>{t('sheetDlg.cf.columns.rule')}</th>
                <th>{t('sheetDlg.cf.columns.format')}</th>
                <th>{t('sheetEditor.cfm.appliesTo')}</th>
                <th>{t('sheetEditor.cfm.stopIfTrue')}</th>
              </tr>
            </thead>
            <tbody>
              {rules.map((r, i) => (
                <tr
                  key={key(r)}
                  data-testid={`cf-rule-${i}`}
                  className={i === selected ? css.selected : undefined}
                  onClick={() => setSelected(i)}
                  onDoubleClick={(e) => {
                    setSelected(i);
                    if (r.spec && !(e.target instanceof HTMLInputElement)) setAsking('edit');
                  }}
                >
                  <td>
                    <button
                      type="button"
                      className={css.ruleName}
                      aria-pressed={i === selected}
                      onFocus={() => setSelected(i)}
                    >
                      {infoText(t, r)}
                    </button>
                    {r.pivot && <span className={css.tag}>{t('sheetEditor.cfm.pivotTag')}</span>}
                  </td>
                  <td>{look(r.spec)}</td>
                  <td>
                    <span className={css.reference}>
                      <input
                        aria-label={t('sheetEditor.cfm.appliesTo')}
                        value={ranges[key(r)] ?? r.range}
                        onChange={(e) => setRanges({ ...ranges, [key(r)]: e.target.value })}
                        onBlur={() => setRange(r, ranges[key(r)])}
                        onKeyDown={(e) => {
                          if (e.key !== 'Enter' || ranges[key(r)] === undefined) return;
                          e.preventDefault();
                          setRange(r, ranges[key(r)]);
                        }}
                      />
                      {pick && (
                        <PickButton
                          name={t('sheetEditor.cfm.appliesTo')}
                          onClick={() =>
                            void start(t('sheetEditor.cfm.appliesTo'), r.range, (v) =>
                              setRange(r, v),
                            )
                          }
                        />
                      )}
                    </span>
                  </td>
                  <td>
                    <input
                      type="checkbox"
                      data-testid={`cf-stop-${i}`}
                      aria-label={t('sheetEditor.cfm.stopIfTrue')}
                      checked={r.stopIfTrue}
                      onChange={(e) =>
                        void run(r, { op: 'stopIfTrue', value: e.target.checked }, i)
                      }
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Dialog>
  );
}
