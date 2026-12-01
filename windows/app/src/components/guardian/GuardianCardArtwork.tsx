import { rankCssVars } from "@/state/guardianCatalog";

export function GuardianCardArtwork({ level }: { level: number }) {
  const vars = rankCssVars(level);
  return (
    <svg
      viewBox="0 0 320 200"
      preserveAspectRatio="none"
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 h-full w-full"
    >
      {level === 1 && (
        <g>
          <circle cx="252" cy="108" r="90" fill={vars.foil1} opacity="0.16" />
          <path d="M 0 162 Q 55 144, 110 170 T 210 158" fill="none" stroke={vars.rim} strokeOpacity="0.28" strokeWidth="1" />
          <rect x="6" y="6" width="308" height="188" rx="14" fill="none" stroke={vars.rim} strokeOpacity="0.45" strokeWidth="1.2" />
        </g>
      )}
      {level === 2 && (
        <g>
          <path d="M 0 150 Q 50 92, 118 145 Q 190 78, 258 135 Q 290 102, 320 125 L 320 200 L 0 200 Z" fill={vars.foil1} opacity="0.11" />
          <path d="M 40 200 Q 120 132, 195 166 Q 252 115, 320 154 L 320 200 Z" fill="var(--card-face-ink-dark)" opacity="0.52" />
          {[36, 74, 118, 168, 214, 258, 290].map((x, idx) => (
            <line
              key={x}
              x1={x}
              y1={14 + (idx % 3) * 26}
              x2={x - 10}
              y2={42 + (idx % 3) * 26}
              stroke={vars.foil1}
              strokeOpacity="0.18"
              strokeWidth="0.9"
            />
          ))}
        </g>
      )}
      {level === 3 && (
        <g>
          <circle cx="214" cy="40" r="22" fill="var(--card-face-ink-light)" opacity="0.55" />
          <path d="M 326 60 Q 268 48, 224 74 Q 196 86, 174 70" fill="none" stroke="var(--card-face-ink-dark)" strokeOpacity="0.62" strokeWidth="3" strokeLinecap="round" />
          <circle cx="212" cy="68" r="3.4" fill={vars.foil1} opacity="0.9" />
          <circle cx="242" cy="54" r="2.8" fill={vars.foil1} opacity="0.85" />
          <circle cx="274" cy="62" r="3.1" fill="var(--card-face-ink-light)" opacity="0.9" />
          <path d="M 130 160 Q 210 154, 320 162" fill="none" stroke="var(--card-face-ink-dark)" strokeOpacity="0.12" strokeWidth="1" />
        </g>
      )}
      {level === 4 && (
        <g>
          <circle cx="270" cy="14" r="110" fill="var(--card-face-ink-light)" opacity="0.34" />
          <path d="M 42 36 L 78 58 L 96 94 M 156 26 L 174 66 L 210 82 M 228 118 L 258 144 L 244 176 M 112 132 L 146 154 L 182 142" fill="none" stroke={vars.foil1} strokeOpacity="0.22" strokeWidth="0.9" />
        </g>
      )}
      {level === 5 && (
        <g>
          <circle cx="244" cy="108" r="108" fill={vars.bg2} stroke={vars.rim} strokeOpacity="0.38" strokeWidth="2" />
          {[
            [212, 84, 11],
            [248, 72, 9],
            [268, 114, 12],
            [222, 134, 10],
            [196, 110, 8],
          ].map(([cx, cy, r], i) => (
            <g key={i}>
              <circle cx={cx} cy={cy} r={r} fill={i % 2 === 0 ? vars.foil1 : vars.foil2} opacity="0.34" />
              <circle cx={cx} cy={cy} r={(r ?? 8) * 0.42} fill="var(--card-face-ink-dark)" opacity="0.78" />
            </g>
          ))}
        </g>
      )}
      {level === 6 && (
        <g>
          <path d="M 118 200 C 148 140, 162 54, 194 52 C 228 40, 268 42, 294 60 C 312 58, 314 96, 320 120 L 320 200 Z" fill="var(--card-face-ink-dark)" opacity="0.62" />
          <line x1="274" y1="74" x2="275" y2="128" stroke="var(--card-face-ink-light)" strokeOpacity="0.42" strokeWidth="1.5" />
          <rect x="0" y="122" width="320" height="32" fill={vars.foil1} opacity="0.09" />
        </g>
      )}
      {level === 7 && (
        <g>
          <circle cx="236" cy="42" r="20" fill={vars.foil1} opacity="0.9" />
          <circle cx="236" cy="42" r="54" fill={vars.foil1} opacity="0.16" />
          <path d="M 276 200 L 284 114 L 298 84 L 314 68 L 320 56 L 320 200 Z" fill={vars.foil2} opacity="0.58" />
          <path d="M 0 144 Q 40 136, 80 144 T 160 144 T 240 144 T 320 144" fill="none" stroke={vars.foil1} strokeOpacity="0.22" strokeWidth="1" />
          <path d="M 0 162 Q 45 154, 90 162 T 180 162 T 270 162" fill="none" stroke={vars.foil1} strokeOpacity="0.16" strokeWidth="1" />
        </g>
      )}
      {level === 8 && (
        <g>
          <path d="M 110 172 C 145 128, 166 78, 184 78 C 202 78, 224 128, 258 172 Z" fill={vars.foil1} opacity="0.28" />
          <path d="M 164 172 C 198 110, 214 38, 232 38 C 250 38, 272 110, 306 172 Z" fill={vars.foil1} opacity="0.42" />
          <rect x="0" y="168" width="320" height="32" fill={vars.bg2} opacity="0.82" />
          {[168, 206, 236, 268, 288].map((x, i) => (
            <circle key={x} cx={x} cy={58 + (i % 3) * 28} r="1.8" fill={vars.foil2} opacity="0.72" />
          ))}
        </g>
      )}
      {level >= 9 && (
        <g>
          <rect x="6" y="6" width="308" height="188" rx="14" fill="none" stroke={vars.foil1} strokeOpacity="0.52" strokeWidth="1.2" />
          {[
            [184, 52],
            [218, 40],
            [252, 56],
            [284, 46],
          ].map(([cx, cy], idx) => (
            <path
              key={idx}
              d={`M ${(cx ?? 200) - 10} ${(cy ?? 48) - 4} Q ${cx} ${(cy ?? 48) - 6}, ${(cx ?? 200) + 10} ${(cy ?? 48) - 5}`}
              fill="none"
              stroke="var(--card-face-ink-light)"
              strokeOpacity="0.88"
              strokeWidth="1.8"
              strokeLinecap="round"
            />
          ))}
          <path d="M 164 200 L 184 188 L 296 188 L 320 200 Z" fill="var(--card-face-ink-dark)" opacity="0.62" />
          <line x1="184" y1="188" x2="296" y2="188" stroke={vars.foil1} strokeOpacity="0.8" strokeWidth="1.8" />
        </g>
      )}
    </svg>
  );
}
