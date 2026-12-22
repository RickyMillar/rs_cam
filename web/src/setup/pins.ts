/** The words of the pin report. The engine makes each decision. */

import type { Tone } from '../ui/controls';
import type { PinReport } from './data';

export function pinVerdict(r: PinReport | null): { tone: Tone; word: string } {
  if (!r || r.pin_count === 0) return { tone: 'unk', word: 'No pins' };
  const n = `${r.pin_count} ${r.pin_count === 1 ? 'pin' : 'pins'}`;
  if (r.seats === false) return { tone: 'bad', word: `${n}, the part does not seat` };
  if (r.findings.length > 0) return { tone: 'warn', word: `${n}, ${r.findings.length} to look at` };
  if (r.seats === null) return { tone: 'unk', word: `${n}, no flip to check` };
  return r.keyed ? { tone: 'ok', word: `${n}, keyed` } : { tone: 'warn', word: `${n}, not keyed` };
}

export function findingText(f: PinReport['findings'][number]): string {
  return typeof f === 'string' ? f : (f.text ?? f.message ?? '');
}
