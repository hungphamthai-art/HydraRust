/** The user's rank: a shield with the level on it, in the color of the rank.
 * Drawn here, so that it is sharp at any size and belongs to nobody else. */

export interface Rank {
  name: string;
  /** From this level on. */
  from: number;
  /** Its frame, and what is said in its color. */
  glow: string;
  /** Inside the shield, and the bands at its sides. */
  fill: string;
  band: string;
}
export const RANKS: Rank[] = [
  { name: "Rookie", from: 1, glow: "#a9bdd6", fill: "#2c3a4d", band: "#64748a" },
  { name: "Vanguard", from: 5, glow: "#87b9f8", fill: "#2f4b73", band: "#8099bd" },
  { name: "Elite", from: 10, glow: "#7fe0d0", fill: "#20524f", band: "#5fa79c" },
  { name: "Veteran", from: 20, glow: "#f0c874", fill: "#5a4420", band: "#b8924c" },
  { name: "Master", from: 35, glow: "#c3a8ff", fill: "#453070", band: "#8a72bd" },
  { name: "Legend", from: 50, glow: "#ff9d8a", fill: "#6a2b2b", band: "#c06a5d" },
  { name: "Immortal", from: 75, glow: "#f4f7ff", fill: "#3a4c86", band: "#a9b8ec" },
];
const placeOf = (level: number) => RANKS.reduce((found, one, at) => (level >= one.from ? at : found), 0);
export const rankOf = (level: number): Rank => RANKS[placeOf(level)];
export const nextRank = (level: number): Rank | undefined => RANKS[placeOf(level) + 1];

/** `08` */
export const two = (level: number) => String(level).padStart(2, "0");

export function Emblem({ level, size = 72 }: { level: number; size?: number }) {
  const at = placeOf(level);
  const { glow, fill, band } = RANKS[at];
  const text = String(level);
  return (
    <svg width={size} height={size * 1.14} viewBox="-2 -2 194 224" style={{ display: "block", flex: "none", overflow: "visible" }}>
      <path d="M95 3 181 50v123l-86 44-86-44V50z" fill="#101826" stroke={glow} strokeWidth="6" />
      {/* the higher the rank, the more bands */}
      {(at >= 3 ? [0, 40] : [0]).map((down) => (
        <g key={down} fill={band} transform={`translate(0 ${down - (at >= 3 ? 14 : 0)})`}>
          <path d={at >= 3 ? "M0 82 34 101v30L0 112z" : "M0 80 34 100v47L0 127z"} />
          <path d={at >= 3 ? "M190 82 156 101v30l34-19z" : "M190 80 156 100v47l34-20z"} />
        </g>
      ))}
      <path d="M95 26 158 62v98l-63 34-63-34V62z" fill={fill} stroke={glow} strokeOpacity=".85" strokeWidth="2.500" />
      {at >= 5 && <path d="M67 20 71-2l13 11L95-6l11 15L119-2l4 22-28-14z" fill={glow} />}
      <text x="95" y={text.length > 2 ? 131 : 138} textAnchor="middle" fontSize={text.length > 2 ? 58 : 80} fontWeight="700" fill="#e9f2ff">
        {text}
      </text>
    </svg>
  );
}
