// The large buttons of the File screen (Info, Print), merged into COLOR_ICONS (color.tsx has the
// drawing rules). Drawn from scratch; nothing is traced or adapted from another product.
import type { ReactNode } from 'react';
import type { IconDrawingProps, IconSpec } from './types';

const PAGE = 'var(--bo-ic-page)';
const INK = 'var(--bo-ic-ink)';
const BLUE = 'var(--bo-ic-blue)';
const GREEN = 'var(--bo-ic-green)';
const ORANGE = 'var(--bo-ic-orange)';
const SOFT = 'var(--bo-ic-soft)';

function own(label: string, children: ReactNode): IconSpec {
  const Drawing = ({ size = 24, strokeWidth = 1.2, ...rest }: IconDrawingProps) => (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      stroke={INK}
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      {...rest}
      className={['bo-icon-color', rest.className].filter(Boolean).join(' ')}
    >
      {children}
    </svg>
  );
  Drawing.displayName = `ColorFile${label}`;
  return { svg: Drawing, source: 'bluestar', weight: 1.2 };
}

const fill = (d: string, color: string) => <path d={d} fill={color} />;
/** A page with a folded corner and lines of text. */
const page = (
  <>
    {fill('M5 3h13l5 5v21H5z', PAGE)}
    <path d="M18 3v5h5" />
    <path d="M9 12h10M9 16h10M9 20h6" stroke={SOFT} />
  </>
);
const padlock = (
  <>
    <path d="M10.5 14V9.5a5.5 5.5 0 0 1 11 0V14" strokeWidth={2} />
    {fill('M7 14h18v14H7z', ORANGE)}
    <path d="M16 19.5v3.5" stroke={PAGE} strokeWidth={2.4} />
  </>
);

/** The icons, by the name the File screen asks for. */
export const FILE_COLOR_ICONS: Readonly<Record<string, IconSpec>> = {
  'info.protect': own('Protect', padlock),
  'info.restrict': own(
    'Restrict',
    <>
      {page}
      <path d="M18.5 21v-1.8a3.2 3.2 0 0 1 6.4 0V21" strokeWidth={1.6} />
      {fill('M16.5 21h10.4v8H16.5z', ORANGE)}
    </>,
  ),
  'info.password': own(
    'Password',
    <>
      {fill('M3 11h26v11H3z', PAGE)}
      <path d="M8 16.5h.01M13 16.5h.01M18 16.5h.01" stroke={BLUE} strokeWidth={3.4} />
      <path d="M23 13.5v6" stroke={ORANGE} strokeWidth={2} />
    </>,
  ),
  'info.sign': own(
    'Sign',
    <>
      {page}
      {fill('M25 11l3.5 3.5L18 25l-4.6 1.1L14.5 21.5z', BLUE)}
      <path d="M9 26c1.4-1.6 2.4-1.6 3.2-.4" stroke={BLUE} />
    </>,
  ),
  'info.verify': own(
    'Verify',
    <>
      {fill('M16 3l11 4v8c0 7-5 11.5-11 14C10 26.5 5 22 5 15V7z', PAGE)}
      <path d="M10.5 15.5l4 4 7.5-8" stroke={GREEN} strokeWidth={2.6} />
    </>,
  ),
  'info.check': own(
    'Check',
    <>
      {page}
      <circle cx="21" cy="21" r="8" fill={PAGE} />
      <path d="M17 21l3 3 5.2-6" stroke={GREEN} strokeWidth={2.4} />
    </>,
  ),
  'info.accessibility': own(
    'Accessibility',
    <>
      <circle cx="16" cy="16" r="13" fill={PAGE} />
      <circle cx="16" cy="9" r="1.8" fill={BLUE} stroke={BLUE} />
      <path
        d="M9 13.5l7 1.5 7-1.5M16 15v4M16 19l-3.5 6M16 19l3.5 6"
        stroke={BLUE}
        strokeWidth={2}
      />
    </>,
  ),
  'info.compatibility': own(
    'Compatibility',
    <>
      {fill('M4 4h13v17H4z', SOFT)}
      {fill('M13 10h15v19H13z', PAGE)}
      <path d="M17 19h7M21 16l3 3-3 3" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'info.manage': own(
    'Manage',
    <>
      {fill('M4 9h13v18H4z', SOFT)}
      {fill('M9 4h14v20H9z', PAGE)}
      <circle cx="22" cy="21" r="7.5" fill={PAGE} />
      <path d="M22 17v4.2l3 2" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'info.recover': own(
    'Recover',
    <>
      {page}
      <path d="M27 22a6 6 0 1 1-2-4.5M25.5 13.5v4.5h-4.5" stroke={BLUE} strokeWidth={2} />
    </>,
  ),
  'info.print': own(
    'Print',
    <>
      {fill('M9 13V4h14v9z', BLUE)}
      {fill('M4 13h24v11H4z', SOFT)}
      {fill('M9 19h14v9H9z', PAGE)}
      <path d="M12 22h8M12 25h8" stroke={SOFT} />
      <path d="M24.5 16h.01" stroke={GREEN} strokeWidth={2.4} />
    </>,
  ),
};
