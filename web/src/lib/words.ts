/** The words and marks of the states. The state itself comes from the host. */

import type { Edge, NextAction, Snapshot, Toolpath, ToolpathState } from '../api/types';
import type { Tone } from '../ui/controls';
import type { IconName } from '../ui/Icon';
import { placeOf } from '../state/server';
import { ranges } from './format';

interface StateWord {
  tone: Tone;
  icon: IconName;
  word: string;
}

export const STATE_WORDS: Record<ToolpathState, StateWord> = {
  disabled: { tone: 'mut', icon: 'power', word: 'Off' },
  not_ready: { tone: 'warn', icon: 'warn', word: 'Not ready' },
  ready: { tone: 'unk', icon: 'unk', word: 'No toolpath' },
  generating: { tone: 'busy', icon: 'busy', word: 'Generating' },
  done: { tone: 'ok', icon: 'ok', word: 'Current' },
  out_of_date: { tone: 'warn', icon: 'warn', word: 'Out of date' },
  failed: { tone: 'bad', icon: 'x', word: 'Failed' },
  waiting: { tone: 'busy', icon: 'clock', word: 'Waiting' },
};

export const ACTION_WORDS: Record<NextAction, string> = {
  none: 'Regenerate',
  choose_tool: 'Choose a tool',
  fix_inputs: 'Fix the inputs',
  generate: 'Generate',
  regenerate: 'Regenerate',
  retry: 'Try again',
};

/** The full line of a state, with its cause. */
/** The text of the engine without the parts that are for an agent or a job file. */
export function plain(text: string): string {
  const short = text.replaceAll(' — generation will fail.', '').replace(/ \(field `[^]*\)$/, '.');
  return short.charAt(0).toUpperCase() + short.slice(1);
}

export function stateLine(snap: Snapshot, t: Toolpath): string {
  const word = STATE_WORDS[t.state].word;
  if (t.waits_on.length) return `Waits for ${ranges(t.waits_on.map((id) => placeOf(snap, id)))}`;
  // The state word already says that the run cannot start.
  return t.reason ? `${word}: ${plain(t.reason)}` : word;
}

export function edgeLine(snap: Snapshot, e: Edge): string {
  const name = (id: number) => {
    const t = snap.toolpaths.find((q) => q.id === id);
    return t ? `${placeOf(snap, id)} ${t.name}` : 'a missing toolpath';
  };
  const what = e.kind === 'stock' ? 'starts from the stock after' : 'reads the rest regions of';
  const state = { ready: '', pending: '\nThe source has no current result.', broken: '\nThe source cannot give it.' }[e.state];
  return `${name(e.from)} ${what} ${name(e.to)}.${state}`;
}

export const SIM_WORDS: Record<Snapshot['sim']['status'], StateWord> = {
  no_run: { tone: 'unk', icon: 'unk', word: 'Not simulated' },
  running: { tone: 'busy', icon: 'busy', word: 'Simulation runs' },
  released: { tone: 'unk', icon: 'unk', word: 'Simulation result released' },
  current: { tone: 'ok', icon: 'ok', word: 'Simulation done' },
  out_of_date: { tone: 'warn', icon: 'warn', word: 'Simulation out of date' },
  not_generated: { tone: 'unk', icon: 'unk', word: 'Simulation not complete' },
};
