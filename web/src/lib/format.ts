/** Numbers and times as text. */

export function clamp(v: number, low: number, high: number): number {
  return Math.min(high, Math.max(low, v));
}

/** A number with at most `decimals` decimals and no useless zeros. */
export function num(v: number, decimals = 3): string {
  if (!Number.isFinite(v)) return '–';
  const t = v.toFixed(decimals);
  const s = t.includes('.') ? t.replace(/\.?0+$/, '') : t;
  return (s === '-0' ? '0' : s).replace('-', '−');
}

/** A number with a fixed count of decimals. */
export function fixed(v: number | null | undefined, decimals: number): string {
  return v === null || v === undefined || !Number.isFinite(v) ? '–' : v.toFixed(decimals).replace('-', '−');
}

/** Reads a typed number. A comma is a decimal point. */
export function parseNumber(text: string): number | null {
  const t = text.trim().replace('−', '-').replace(',', '.');
  if (t === '') return null;
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
}

/** 3723 gives `1:02:03`, and 63 gives `1:03`. */
export function clock(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return '–';
  const s = Math.max(0, Math.round(seconds));
  const two = (n: number) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600);
  return h ? `${h}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

/** 3723 gives `1 h 2 min`. */
export function duration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return '–';
  const s = Math.max(0, seconds);
  if (s < 60) return `${num(s, s < 10 ? 1 : 0)} s`;
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** `depth_per_pass` gives `Depth per pass`. */
export function human(name: string): string {
  const t = name.replaceAll('_', ' ').trim();
  return t.charAt(0).toUpperCase() + t.slice(1);
}

export function upperFirst(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** 2, 3, 4, 7 gives `2 to 4, 7`. */
export function ranges(list: number[]): string {
  const out: [number, number][] = [];
  for (const n of [...list].sort((a, b) => a - b)) {
    const last = out.at(-1);
    if (last && n === last[1] + 1) last[1] = n;
    else out.push([n, n]);
  }
  return out.map(([a, z]) => (a === z ? `${a}` : z === a + 1 ? `${a}, ${z}` : `${a} to ${z}`)).join(', ');
}

export function fileName(path: string): string {
  return path.split('/').pop() ?? path;
}

export function classes(...names: (string | false | null | undefined)[]): string {
  return names.filter(Boolean).join(' ');
}
