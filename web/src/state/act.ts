/** The one way to change the project. A refusal of the host shows as one line. */

import { ApiError, callTool, type ToolCall } from '../api/client';
import { server } from './server';
import { say } from './ui';

export type Outcome<T> = { ok: true; result: T } | { ok: false; error: string };

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** The writes run one after the other, so that a later edit never arrives first. */
let queue: Promise<unknown> = Promise.resolve();

export async function attempt<T>(run: () => Promise<T>, quiet = false): Promise<Outcome<T>> {
  if (!server.get().online) {
    const error = 'There is no connection to the engine. The edit is not made.';
    if (!quiet) say(error, 'warn');
    return { ok: false, error };
  }
  const job = queue.then(run, run);
  queue = job.catch(() => undefined);
  try {
    return { ok: true, result: await job };
  } catch (e) {
    const lost = !(e instanceof ApiError);
    const error = lost ? 'The engine did not answer. The edit is not made.' : errorText(e);
    if (!quiet) say(error, 'bad');
    return { ok: false, error };
  }
}

export function act<T = unknown>(name: string, call: ToolCall = {}, quiet = false): Promise<Outcome<T>> {
  return attempt(() => callTool<T>(name, call), quiet);
}

/** Starts a long job. The state events give its progress. */
export function start(name: string, call: ToolCall = {}): Promise<Outcome<unknown>> {
  return act(name, { ...call, detach: true });
}
