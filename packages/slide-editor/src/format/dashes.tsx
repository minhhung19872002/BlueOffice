export const DASHES: readonly (readonly [string, string])[] = [
  ['solid', ''],
  ['sysDot', '2 2'],
  ['sysDash', '5 2'],
  ['dash', '7 5'],
  ['dashDot', '7 4 2 4'],
  ['lgDash', '12 5'],
  ['lgDashDot', '12 4 2 4'],
  ['lgDashDotDot', '12 3 2 3 2 3'],
];

export const dashFace = (dash: string, width = 64) => (
  <svg width={width} height="12" aria-hidden="true">
    <path
      d={`M2 6h${width - 4}`}
      stroke="currentColor"
      strokeWidth="2"
      strokeDasharray={dash || undefined}
    />
  </svg>
);
