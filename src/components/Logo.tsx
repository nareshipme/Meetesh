/** The Meetesh mark: a sound wave whose outline is an M, with a dot for "listening". Takes its colour from the text. */
export default function Logo({ size = 22 }: { size?: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="236 270 580 580" role="img" aria-label="Meetesh logo">
      <g fill="currentColor">
        <rect x="260" y="412" width="76" height="300" rx="38" />
        <rect x="374" y="292" width="76" height="540" rx="38" />
        <rect x="488" y="452" width="76" height="260" rx="38" />
        <rect x="602" y="292" width="76" height="540" rx="38" />
        <rect x="716" y="412" width="76" height="300" rx="38" />
      </g>
      <circle cx="526" cy="352" r="34" fill="#22d3ee" />
    </svg>
  );
}
