/** All calls to the host. No other module calls `fetch`. */

import { type Bulk, parseBulk } from './bulk';
import type { Detail } from '../toolpaths/detail';
import type { ExportOptions, ExportView, FileKind, FileList, SaveResult, SimRun, Snapshot } from './types';

export class ApiError extends Error {
  readonly status: number;

  constructor(message: string, status: number) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

async function failure(response: Response): Promise<ApiError> {
  const text = await response.text();
  try {
    const body = JSON.parse(text) as { error?: unknown };
    if (typeof body.error === 'string') return new ApiError(body.error, response.status);
  } catch {
    // The answer is not JSON. The text below is the best that we have.
  }
  return new ApiError(text.slice(0, 300) || `The host answered ${response.status}.`, response.status);
}

export async function getJson<T>(path: string): Promise<T> {
  const response = await fetch(path);
  if (!response.ok) throw await failure(response);
  return (await response.json()) as T;
}

export async function getText(path: string): Promise<string> {
  const response = await fetch(path);
  if (!response.ok) throw await failure(response);
  return response.text();
}

export async function postJson<T>(path: string, body: unknown = {}): Promise<T> {
  const response = await fetch(path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw await failure(response);
  const text = await response.text();
  return (text ? JSON.parse(text) : null) as T;
}

export interface ToolCall {
  args?: Record<string, unknown>;
  toolpath_id?: number;
  /** Writes with the same text are one undo step. */
  gesture?: string;
  /** The host answers at once. The end comes in the state events. */
  detach?: boolean;
}

interface ToolAnswer<T> {
  ok: boolean;
  result?: T;
  error?: string;
}

/** Some tools put a refusal in a good answer, as `{error: "…"}`. */
function refusalOf(result: unknown): string | null {
  if (typeof result !== 'object' || result === null) return null;
  const { error, ok, summary } = result as { error?: unknown; ok?: unknown; summary?: unknown };
  if (typeof error === 'string' && error !== '') return error;
  if (ok !== false) return null;
  return typeof summary === 'string' ? summary.replace(/^Error: (Invalid parameter: )?/, '') : 'The engine refused the change.';
}

const BUSY_WAIT_MS = 300;
const BUSY_TRIES = 100;

/**
 * True when the engine was busy and the answer is an earlier copy, or no copy. An earlier copy can miss the last
 * edit, so the page does not show it.
 */
function isBusyAnswer(result: unknown): boolean {
  return typeof result === 'object' && result !== null && 'served_from' in result;
}

async function askTool<T>(name: string, call: ToolCall): Promise<ToolAnswer<T> | null> {
  for (let i = 0; i < BUSY_TRIES; i++) {
    const answer = await postJson<ToolAnswer<T> | null>(`/api/tool/${name}`, call);
    if (!isBusyAnswer(answer?.result)) return answer;
    await new Promise((r) => setTimeout(r, BUSY_WAIT_MS));
  }
  throw new ApiError('The engine is busy and did not answer.', 503);
}

export async function callTool<T>(name: string, call: ToolCall = {}): Promise<T> {
  const answer = await askTool<T>(name, call);
  if (answer === null) return undefined as T;
  if (!answer.ok) throw new ApiError(answer.error ?? `${name} refused.`, 200);
  const refusal = refusalOf(answer.result);
  if (refusal !== null) throw new ApiError(refusal, 200);
  return answer.result as T;
}

async function getBulk(path: string, init?: RequestInit): Promise<Bulk> {
  const response = await fetch(path, init);
  if (!response.ok) throw await failure(response);
  return parseBulk(await response.arrayBuffer());
}

/** How fine a stock mesh is: for the 3D view, or for a small picture. */
export type Fineness = 'view' | 'picture';

export const host = {
  state: () => getJson<Snapshot>('/api/state'),
  toolpath: (id: number) => getJson<Detail>(`/api/toolpath/${id}`),
  undo: () => postJson<{ label: string }>('/api/undo'),
  redo: () => postJson<{ label: string }>('/api/redo'),
  confirm: (accept: boolean) => postJson('/api/confirm', { accept }),
  dismiss: (id: number) => postJson(`/api/notice/${id}/dismiss`),
  flags: (id: number, flags: { locked?: boolean; auto_regen?: boolean }) =>
    postJson(`/api/toolpath/${id}/flags`, flags),
  edit: (e: object) => postJson('/api/edit', e),
  newProject: (discard: boolean) => postJson('/api/project/new', { discard }),
  files: (kind: FileKind, dir?: string) =>
    getJson<FileList>(`/api/files?kind=${kind}${dir ? `&dir=${encodeURIComponent(dir)}` : ''}`),
  recent: () => getJson<string[]>('/api/recent'),
  run: () => getJson<SimRun>('/api/sim/run'),
  exported: () => getJson<ExportView>('/api/export'),
  exportOptions: (options: ExportOptions) => postJson<ExportView>('/api/export', options),
  exportText: (key: string, at: number) => getText(`/api/export/text/${at}?key=${key}`),
  exportSave: (save: { key: string; folder: string; replace: boolean; run_book: boolean }) =>
    postJson<SaveResult>('/api/export/save', save),
  model: (id: number, setup: number) => getBulk(`/api/bulk/model/${id}?setup=${setup}`),
  drawing: (id: number, setup: number) => getBulk(`/api/bulk/drawing/${id}?setup=${setup}`),
  path: (id: number) => getBulk(`/api/bulk/path/${id}`),
  stock: (which: 'start' | 'final', setup: number, fineness: Fineness) => getBulk(`/api/bulk/stock/${which}?setup=${setup}&fineness=${fineness}`),
  stockAfter: (id: number, fineness: Fineness) => getBulk(`/api/bulk/stock/after/${id}?fineness=${fineness}`),
  times: () => getBulk('/api/bulk/time'),
  load: (id: number, buckets: number) => getBulk(`/api/bulk/load/${id}?buckets=${buckets}`),
  /** With `moving` the host gives a fast top surface. */
  playback: (move: number, moving: boolean) =>
    getBulk('/api/playback', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ move, moving }),
    }),
};

/** Opens the event stream. The browser connects again by itself after a loss. */
export function listen(onState: (s: Snapshot) => void, onLink: (online: boolean) => void): () => void {
  const source = new EventSource('/api/events');
  source.addEventListener('state', (e) => {
    onLink(true);
    onState(JSON.parse((e as MessageEvent<string>).data) as Snapshot);
  });
  source.onerror = () => onLink(false);
  return () => source.close();
}
