import { state } from "./data";

/** Sounds of an achievement, made here: no files, and nobody else's. */
export type Sound = "chime" | "bell" | "game" | "deep" | "off";
export const SOUNDS: [Sound, string][] = [
  ["chime", "Ngân nga"],
  ["bell", "Chuông"],
  ["game", "Máy chơi game"],
  ["deep", "Trầm ấm"],
  ["off", "Tắt"],
];

interface Note {
  /** In hertz. */
  high: number;
  at: number;
  long: number;
  loud: number;
}
const LISTS: Record<Exclude<Sound, "off">, { shape: OscillatorType; notes: Note[] }> = {
  chime: {
    shape: "sine",
    notes: [
      { high: 659.25, at: 0, long: 0.7, loud: 0.5 },
      { high: 987.77, at: 0.11, long: 0.9, loud: 0.45 },
      { high: 1318.5, at: 0.24, long: 1.3, loud: 0.35 },
    ],
  },
  bell: {
    shape: "triangle",
    notes: [
      { high: 1046.5, at: 0, long: 1.4, loud: 0.45 },
      { high: 2093, at: 0, long: 0.7, loud: 0.12 },
      { high: 1568, at: 0.02, long: 1, loud: 0.16 },
    ],
  },
  game: {
    shape: "square",
    notes: [
      { high: 523.25, at: 0, long: 0.1, loud: 0.16 },
      { high: 783.99, at: 0.09, long: 0.1, loud: 0.16 },
      { high: 1046.5, at: 0.18, long: 0.34, loud: 0.16 },
    ],
  },
  deep: {
    shape: "sine",
    notes: [
      { high: 196, at: 0, long: 0.9, loud: 0.6 },
      { high: 293.66, at: 0.08, long: 1, loud: 0.45 },
      { high: 440, at: 0.18, long: 1.3, loud: 0.3 },
    ],
  },
};

let context: AudioContext | undefined;

/** `rare`: one more, higher, for those few players have. */
export function play(sound: Sound = state.settings.sound ?? "chime", rare = false): void {
  if (sound === "off") return;
  try {
    context ??= new AudioContext();
    if (context.state === "suspended") context.resume();
    const { shape, notes } = LISTS[sound] ?? LISTS.chime;
    const last = notes[notes.length - 1];
    const all = rare ? [...notes, { ...last, high: last.high * 1.5, at: last.at + 0.16 }] : notes;
    const whole = (state.settings.volume ?? 60) / 100;
    const start = context.currentTime + 0.02;
    for (const note of all) {
      const voice = context.createOscillator();
      const gain = context.createGain();
      voice.type = shape;
      voice.frequency.value = note.high;
      gain.gain.setValueAtTime(0.0001, start + note.at);
      gain.gain.exponentialRampToValueAtTime(Math.max(0.0002, note.loud * whole), start + note.at + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, start + note.at + note.long);
      voice.connect(gain).connect(context.destination);
      voice.start(start + note.at);
      voice.stop(start + note.at + note.long + 0.05);
    }
  } catch {
    // a popup without a sound is still one
  }
}
