/** Home › Conditional Formatting: ready rules, galleries, new rule, clear and manage. */
import { useTranslation } from '@blueoffice/i18n';
import type { CfRuleSpec, SheetCommand, SheetHost } from '@blueoffice/platform';
import { useEffect, useState, type ReactNode } from 'react';
import {
  BAR_COLORS,
  BarPicture,
  barRule,
  HIGHLIGHT_RULES,
  ICON_GROUPS,
  IconPicture,
  RANK_RULES,
  SCALES,
  ScalePicture,
  scaleRule,
  type QuickRule,
} from './cfPresets';
import { defaultIconOptions, iconCount } from './cfRules';
import styles from './flyMenu.module.css';
import { FlyMenu, type FlyCommand, type FlyLine } from './flyMenu';

export type IconPictures = Record<string, string[]>;

/** The drawings of the icon sets, the ones of the grid. */
export function useIconPictures(host: SheetHost | null): IconPictures {
  const [pictures, setPictures] = useState<IconPictures>({});
  useEffect(() => {
    let live = true;
    host
      ?.exec<IconPictures | null>({ cmd: 'iconPictures' })
      .then((p) => {
        if (live && p) setPictures(p);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host]);
  return pictures;
}

/** Where the rules are removed from. */
export type ClearScope = 'selection' | 'sheet' | 'table' | 'pivot';

/** Marks of the quick rules: a cell in colour with a sign. */
const SIGNS: Record<QuickRule, string> = {
  greater: '>',
  less: '<',
  between: '↔',
  equal: '=',
  text: 'ab',
  date: '31',
  duplicate: '2×',
  top: '10',
  topPercent: '%',
  bottom: '10',
  bottomPercent: '%',
  above: 'x̄',
  below: 'x̄',
};
const LOW: readonly QuickRule[] = ['less', 'bottom', 'bottomPercent', 'below'];

const Sign = ({ id }: { id: QuickRule }) => (
  <svg viewBox="0 0 20 20" width="20" height="20">
    <rect
      x="1.5"
      y="3.5"
      width="17"
      height="13"
      rx="1.5"
      fill={LOW.includes(id) ? '#dbe9f7' : '#fadbd8'}
      stroke={LOW.includes(id) ? '#4a7bb7' : '#c0564f'}
    />
    <text x="10" y="13.6" textAnchor="middle" fontSize="9.5" fontWeight="600" fill="#1b1b1b">
      {SIGNS[id]}
    </text>
  </svg>
);

const small = (picture: ReactNode) => (
  <span style={{ zoom: 0.68, display: 'grid' }}>{picture}</span>
);

export function CfMenu({
  host,
  close,
  inTable,
  inPivot,
  onQuick,
  onRule,
  preview,
  onNew,
  onClear,
  onManage,
}: {
  host: SheetHost | null;
  close: () => void;
  inTable: boolean;
  inPivot: boolean;
  /** Asks for the values and the format of a rule. */
  onQuick: (rule: QuickRule) => void;
  /** Applies a finished rule. */
  onRule: (rule: CfRuleSpec) => void;
  /** The command that applies it, for the live preview. */
  preview?: (rule: CfRuleSpec) => SheetCommand;
  onNew: (start?: CfRuleSpec) => void;
  onClear: (scope: ClearScope) => void;
  onManage: () => void;
}) {
  const { t } = useTranslation();
  const icons = useIconPictures(host);
  const quick = (id: QuickRule): FlyCommand => ({
    id: `cf-${id}`,
    label: t(`sheetDlg.cf.quick.${id}`),
    icon: <Sign id={id} />,
    run: () => onQuick(id),
  });
  const more = (start?: CfRuleSpec): FlyLine[] => [
    'separator',
    { id: 'cf-more', label: t('sheetDlg.cf.moreRules'), run: () => onNew(start) },
  ];
  /** A finished rule of a gallery. */
  const ready = (rule: CfRuleSpec) => ({ preview: preview?.(rule), run: () => onRule(rule) });
  const bars = (gradient: boolean) => ({
    title: t(`sheetDlg.cf.${gradient ? 'gradientFill' : 'solidFill'}`),
    columns: 3,
    cells: Object.entries(BAR_COLORS).map(([id, color]) => ({
      id: `cf-bar-${id}-${gradient ? 'gradient' : 'solid'}`,
      label: t('sheetDlg.cf.barName', { color: t(`sheetDlg.cf.colors.${id}`) }),
      picture: <BarPicture color={color} gradient={gradient} />,
      ...ready(barRule(color, gradient)),
    })),
  });
  const iconRule = (set: string): CfRuleSpec => ({
    kind: 'iconSet',
    set,
    options: defaultIconOptions(iconCount(set)),
  });
  const clear = (scope: ClearScope, enabled = true): FlyCommand => ({
    id: `cf-clear-${scope}`,
    label: t(`sheetDlg.cf.clear.${scope}`),
    enabled,
    run: () => onClear(scope),
  });
  const lines: FlyLine[] = [
    {
      id: 'cf-highlight',
      label: t('sheetDlg.cf.highlight'),
      icon: <Sign id="greater" />,
      items: [
        ...HIGHLIGHT_RULES.map(quick),
        ...more({ kind: 'cellIs', operator: 'between', formula1: '', formula2: '', style: {} }),
      ],
    },
    {
      id: 'cf-rank',
      label: t('sheetDlg.cf.rank'),
      icon: <Sign id="top" />,
      items: [...RANK_RULES.map(quick), ...more({ kind: 'top10', rank: 10, style: {} })],
    },
    'separator',
    {
      id: 'cf-bars',
      label: t('sheetDlg.cf.bars'),
      icon: small(<BarPicture color={BAR_COLORS.blue} gradient={false} />),
      galleries: [bars(true), bars(false)],
      items: more(barRule(BAR_COLORS.blue, true)),
    },
    {
      id: 'cf-scales',
      label: t('sheetDlg.cf.scales'),
      icon: small(<ScalePicture id="gyr" />),
      galleries: [
        {
          title: t('sheetDlg.cf.scales'),
          columns: 4,
          cells: Object.keys(SCALES).map((id) => ({
            id: `cf-scale-${id}`,
            label: t(`sheetDlg.cf.scaleNames.${id}`),
            picture: <ScalePicture id={id} />,
            ...ready(scaleRule(id)),
          })),
        },
      ],
      items: more(scaleRule('gyr')),
    },
    {
      id: 'cf-icons',
      label: t('sheetDlg.cf.icons'),
      icon: icons['3TrafficLights1']?.[2] ? (
        <IconPicture shapes={icons['3TrafficLights1'][2]} />
      ) : null,
      galleries: Object.entries(ICON_GROUPS).map(([group, sets]) => ({
        title: t(`sheetDlg.cf.iconGroups.${group}`),
        columns: 2,
        cells: sets.map((set) => ({
          id: `cf-icons-${set}`,
          label: t(`sheetEditor.cf.icons.${set}`),
          picture: (
            <span className={styles.icons}>
              {[...(icons[set] ?? [])].reverse().map((shapes, i) => (
                <IconPicture key={i} shapes={shapes} />
              ))}
            </span>
          ),
          ...ready(iconRule(set)),
        })),
      })),
      items: more(iconRule('3TrafficLights1')),
    },
    'separator',
    { id: 'cf-new', label: t('sheetDlg.cf.newRule'), run: () => onNew() },
    {
      id: 'cf-clear',
      label: t('sheetDlg.cf.clearRules'),
      items: [clear('selection'), clear('sheet'), clear('table', inTable), clear('pivot', inPivot)],
    },
    { id: 'cf-manage', label: t('sheetDlg.cf.manage'), run: onManage },
  ];
  return <FlyMenu lines={lines} close={close} label={t('sheetDlg.cf.menu')} testId="cf-menu" />;
}
