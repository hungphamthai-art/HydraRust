import type { ReactNode } from "react";

/** What stands behind the pages of a look: drawn here, one still picture. */

export type Scene = "cockpit" | "steel" | "ember" | "neon" | "noir" | "orbit" | "waves" | "aurora" | "frost" | "glow" | "titan" | "sunset";

/** The same city every time. */
const TOWERS = [18, 30, 22, 46, 34, 58, 26, 40, 66, 30, 50, 24, 38, 60, 28, 44, 20, 34];
function City({ color, light, y }: { color: string; light: string; y: number }) {
  let x = -6;
  return (
    <g>
      {TOWERS.map((height, i) => {
        const width = 14 + ((i * 7) % 11);
        const at = x;
        x += width + 2;
        return (
          <g key={i}>
            <path d={`M${at} ${y}V${y - height * 1.6}l${width * 0.4} -7h${width * 0.6}V${y}z`} fill={color} />
            {[0, 1, 2, 3].map((n) => (
              <rect key={n} x={at + 3 + ((i + n) % 3) * 3} y={y - height * 1.6 + 8 + n * 11} width="2" height="4" fill={light} opacity={(i + n) % 3 ? 0.55 : 0.15} />
            ))}
          </g>
        );
      })}
    </g>
  );
}
const Stripes = ({ x, y, color, count = 6 }: { x: number; y: number; color: string; count?: number }) => (
  <g fill={color}>
    {Array.from({ length: count }, (_, i) => (
      <path key={i} d={`M${x + i * 13} ${y}h7l-9 16h-7z`} />
    ))}
  </g>
);

const SCENES: Partial<Record<Scene, () => ReactNode>> = {
  // the inside of a machine: struts, a horizon and warning marks
  cockpit: () => (
    <>
      <rect width="310" height="900" fill="#0b0820" />
      <path d="M0 0h310v360L0 520z" fill="#1b1250" opacity=".75" />
      <path d="M310 60 120 470h190z" fill="#34208f" opacity=".45" />
      <path d="M210 0h58L70 420H12z" fill="#6a4dff" opacity=".10" />
      <path d="M268 0h14L84 420H70z" fill="#ff2f45" opacity=".32" />
      <circle cx="235" cy="250" r="86" fill="none" stroke="#7c62ff" strokeOpacity=".28" />
      <circle cx="235" cy="250" r="64" fill="none" stroke="#ff2f45" strokeOpacity=".35" strokeDasharray="30 14" />
      <path d="M235 150v200M135 250h200" stroke="#7c62ff" strokeOpacity=".2" />
      <City color="#100a2c" light="#8f7bff" y={560} />
      <path d="M0 0h70L52 18H18v60L0 96z" fill="#ff2f45" opacity=".8" />
      <path d="M310 900h-90l18-18h54v-70l18-18z" fill="#ff2f45" opacity=".8" />
      <Stripes x={16} y={600} color="#ff2f45" />
      <path d="M0 640h120l22 22h168" fill="none" stroke="#6a55d8" strokeOpacity=".6" />
    </>
  ),
  steel: () => (
    <>
      <rect width="310" height="900" fill="#07111b" />
      <path d="M0 0h310v300L0 470z" fill="#0e2a40" />
      <path d="M310 120 60 560h250z" fill="#0f4a68" opacity=".45" />
      {[0, 1, 2, 3, 4, 5, 6].map((n) => (
        <path key={n} d={`M${-40 + n * 60} 0 ${-190 + n * 60} 520`} stroke="#4fd8ff" strokeOpacity=".10" />
      ))}
      <path d="M155 90l70 40v80l-70 40-70-40v-80z" fill="none" stroke="#4fd8ff" strokeOpacity=".32" />
      <path d="M155 116l48 27v54l-48 27-48-27v-54z" fill="none" stroke="#4fd8ff" strokeOpacity=".5" strokeDasharray="22 10" />
      <City color="#06101a" light="#4fd8ff" y={540} />
      <path d="M0 0h96l-12 12H12v72L0 96z" fill="#35d0ff" opacity=".65" />
    </>
  ),
  ember: () => (
    <>
      <rect width="310" height="900" fill="#0d0807" />
      <path d="M0 330C60 280 110 370 170 320s90-10 140-60v640H0z" fill="#3a1207" />
      <path d="M0 400c70-40 110 30 180-10s80 0 130-40v550H0z" fill="#6d1f08" opacity=".7" />
      <path d="M0 470c60-30 120 26 190-6s80 6 120-26v462H0z" fill="#170a06" />
      {[30, 74, 118, 160, 204, 246, 286].map((x, i) => (
        <circle key={x} cx={x} cy={90 + ((i * 67) % 260)} r={1 + (i % 3)} fill="#ff8a2a" opacity={0.35 + (i % 3) * 0.2} />
      ))}
      <path d="M200 0 90 330l46-10-40 110 120-190-52 14L262 0z" fill="#ff7a1a" opacity=".16" />
      <Stripes x={200} y={20} color="#ff7a1a" count={5} />
    </>
  ),
  neon: () => (
    <>
      <rect width="310" height="900" fill="#0a0614" />
      <circle cx="212" cy="170" r="92" fill="#ff3ea5" opacity=".34" />
      {[0, 1, 2, 3, 4].map((n) => (
        <rect key={n} x="110" y={150 + n * 24} width="210" height={3 + n * 2.6} fill="#0a0614" />
      ))}
      <City color="#120a26" light="#22e6d3" y={330} />
      <path d="M0 330h310" stroke="#22e6d3" strokeOpacity=".7" />
      {[-4, -3, -2, -1, 0, 1, 2, 3, 4].map((n) => (
        <path key={n} d={`M${155 + n * 26} 330 ${155 + n * 120} 640`} stroke="#ff3ea5" strokeOpacity=".28" />
      ))}
      {[350, 378, 416, 468, 540].map((y) => (
        <path key={y} d={`M0 ${y}h310`} stroke="#ff3ea5" strokeOpacity=".24" />
      ))}
    </>
  ),
  noir: () => (
    <>
      <rect width="310" height="900" fill="#0b0b0d" />
      <path d="M0 0h310v420z" fill="#17161a" />
      <path d="M310 0v300L60 900H0V520z" fill="#121114" />
      <path d="M-20 300 330 20M-20 330 330 50" stroke="#e8b84a" strokeOpacity=".28" />
      <path d="M155 60l12 34 36 1-28 22 10 35-30-20-30 20 10-35-28-22 36-1z" fill="#e8b84a" opacity=".10" />
    </>
  ),
  orbit: () => (
    <>
      <defs>
        <radialGradient id="gh-orbit" cx=".7" cy=".12" r=".9">
          <stop stopColor="#1f5fd0" />
          <stop offset=".45" stopColor="#0c2b6b" />
          <stop offset="1" stopColor="#060d20" />
        </radialGradient>
      </defs>
      <rect width="310" height="900" fill="url(#gh-orbit)" />
      <ellipse cx="230" cy="90" rx="220" ry="70" fill="none" stroke="#9cc4ff" strokeOpacity=".16" transform="rotate(-18 230 90)" />
      <ellipse cx="230" cy="90" rx="300" ry="110" fill="none" stroke="#9cc4ff" strokeOpacity=".10" transform="rotate(-18 230 90)" />
    </>
  ),
};

/** Drawn in the look's own colors. */
export interface Tint {
  accent: string;
  accent2: string;
  ground: string;
}
const TINTED: Partial<Record<Scene, (tint: Tint) => ReactNode>> = {
  waves: ({ accent, accent2, ground }) => (
    <>
      <rect width="310" height="900" fill={ground} />
      {[0, 1, 2, 3, 4].map((n) => (
        <path key={n} d={`M0 ${120 + n * 74}c60 -34 110 30 165 4s90 -30 145 -2V900H0z`} fill={n % 2 ? accent : accent2} opacity={0.07 + n * 0.02} />
      ))}
      <path d="M120 0 40 420h60L200 0z" fill={accent2} opacity=".07" />
      <path d="M230 0 190 380h34L284 0z" fill={accent2} opacity=".06" />
    </>
  ),
  aurora: ({ accent, accent2, ground }) => (
    <>
      <defs>
        <linearGradient id="gh-aurora" x1="0" y1="0" x2="0" y2="1">
          <stop stopColor={accent2} stopOpacity="0" />
          <stop offset=".45" stopColor={accent2} stopOpacity=".5" />
          <stop offset="1" stopColor={accent} stopOpacity="0" />
        </linearGradient>
      </defs>
      <rect width="310" height="900" fill={ground} />
      <path d="M-20 90C60 20 90 180 160 110s90 -60 170 10v220c-80 -70 -110 20 -170 60S50 240 -20 330z" fill="url(#gh-aurora)" />
      <path d="M-20 190c90 -40 110 60 190 20s90 -20 160 20v170c-90 -40 -100 30 -170 40S60 340 -20 400z" fill="url(#gh-aurora)" opacity=".6" />
      {[24, 71, 118, 166, 214, 262, 296].map((x, i) => (
        <circle key={x} cx={x} cy={16 + ((i * 53) % 90)} r={i % 2 ? 0.9 : 1.4} fill="#fff" opacity=".6" />
      ))}
    </>
  ),
  frost: ({ accent, accent2, ground }) => (
    <>
      <rect width="310" height="900" fill={ground} />
      <path d="M310 0v260L210 90zM310 0H130l80 90zM0 0h130L60 130zM0 0l60 130L0 260zM210 90l100 170-120 40zM60 130 0 260l90 60z" fill={accent2} opacity=".08" />
      <path d="M130 0l80 90-70 90-80 -50zM140 180l50 120-100 20-30 -190z" fill={accent} opacity=".10" />
      <path d="M130 0l80 90-70 90-80-50zM210 90l100 170M210 90l-20 210M140 180l50 120M60 130l30 190M140 180 90 320" fill="none" stroke={accent2} strokeOpacity=".22" />
    </>
  ),
  glow: ({ accent, accent2, ground }) => (
    <>
      <defs>
        <radialGradient id="gh-glow1" cx=".85" cy=".08" r=".6">
          <stop stopColor={accent} stopOpacity=".55" />
          <stop offset="1" stopColor={accent} stopOpacity="0" />
        </radialGradient>
        <radialGradient id="gh-glow2" cx=".05" cy=".42" r=".5">
          <stop stopColor={accent2} stopOpacity=".28" />
          <stop offset="1" stopColor={accent2} stopOpacity="0" />
        </radialGradient>
      </defs>
      <rect width="310" height="900" fill={ground} />
      <rect width="310" height="900" fill="url(#gh-glow1)" />
      <rect width="310" height="900" fill="url(#gh-glow2)" />
    </>
  ),
  titan: ({ accent, ground }) => (
    <>
      <rect width="310" height="900" fill={ground} />
      {Array.from({ length: 26 }, (_, n) => (
        <path key={n} d={`M0 ${n * 18}h310`} stroke={accent} strokeOpacity={0.03 + (n % 3) * 0.015} />
      ))}
      <path d="M0 0h310v120L0 300z" fill={accent} opacity=".10" />
      <path d="M310 160 0 340v14l310-180z" fill={accent} opacity=".16" />
    </>
  ),
  sunset: ({ accent, accent2, ground }) => (
    <>
      <defs>
        <linearGradient id="gh-dusk" x1="0" y1="0" x2="0" y2="1">
          <stop stopColor="#3a1650" />
          <stop offset=".22" stopColor={accent} />
          <stop offset=".36" stopColor={accent2} />
          <stop offset=".42" stopColor={ground} />
        </linearGradient>
      </defs>
      <rect width="310" height="900" fill="url(#gh-dusk)" opacity=".8" />
      <circle cx="205" cy="270" r="46" fill="#ffe2b0" opacity=".75" />
      <path d="M0 330l50-60 40 34 60-76 64 84 40-38 56 60v566H0z" fill={ground} opacity=".88" />
      <path d="M0 380l70-46 60 34 80-52 100 60v524H0z" fill={ground} />
    </>
  ),
};

export function Backdrop({ scene, tint }: { scene: Scene; tint?: Tint }) {
  return (
    <svg viewBox="0 0 310 900" preserveAspectRatio="xMidYMin slice" style={{ position: "absolute", left: 0, top: 0, width: "100%", height: "900px" }}>
      {tint && TINTED[scene] ? TINTED[scene]!(tint) : SCENES[scene]?.()}
    </svg>
  );
}
