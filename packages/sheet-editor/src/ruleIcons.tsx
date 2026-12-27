/** Pictures of the rules manager's buttons: a small table with what is done to a rule. */
const sheet = (
  <>
    <rect x="1.5" y="2.5" width="11" height="10" fill="var(--bo-ic-page)" />
    <path d="M1.5 5.5h11M1.5 9h11M5 2.5v10" />
    <rect x="1.5" y="2.5" width="11" height="10" />
  </>
);
const accent = 'var(--bo-ic-orange)';
const PICTURES = {
  new: (
    <>
      {sheet}
      <path d="M12 8.5v6M9 11.5h6" stroke={accent} strokeWidth="2" />
    </>
  ),
  edit: (
    <>
      {sheet}
      <path d="M7.5 14.5l.8-2.6 5-5 1.8 1.8-5 5z" fill={accent} stroke="var(--bo-ic-ink)" />
    </>
  ),
  delete: <path d="M3 3l10 10M13 3L3 13" strokeWidth="2" />,
  copy: (
    <>
      <rect x="1.5" y="1.5" width="9" height="9" fill="var(--bo-ic-page)" />
      <rect x="5.5" y="5.5" width="9" height="9" fill="var(--bo-ic-page)" stroke={accent} />
    </>
  ),
  up: <path d="M3 10.5l5-5 5 5z" fill="var(--bo-ic-ink)" />,
  down: <path d="M3 5.5l5 5 5-5z" fill="var(--bo-ic-ink)" />,
} as const;

export function RuleIcon({ kind }: { kind: keyof typeof PICTURES }) {
  return (
    <svg
      className="bo-icon-color"
      viewBox="0 0 16 16"
      width="16"
      height="16"
      fill="none"
      stroke="var(--bo-ic-ink)"
      aria-hidden="true"
    >
      {PICTURES[kind]}
    </svg>
  );
}
