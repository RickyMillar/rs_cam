import { num } from '../lib/format';
import type { ParamValue, Params } from './params';
import { choiceLabel, labelOf, unitOf } from './vocab';

const FIRST = ['stepover', 'depth_per_pass', 'depth', 'scallop_height', 'stock_to_leave_axial', 'stock_to_leave', 'feed_rate', 'spindle_rpm'];
const ROWS = 5;

export function textOf(name: string, value: ParamValue | undefined): string {
  if (value === null || value === undefined) return 'Not set';
  if (typeof value === 'number') return `${num(value)} ${unitOf(name)}`.trim();
  if (typeof value === 'boolean') return value ? 'On' : 'Off';
  return typeof value === 'string' ? choiceLabel(value) : 'Set';
}

/** The main values of an operation, for the hover card. */
export function rowsOfCard(p: Params): { label: string; text: string }[] {
  const { params } = p.operation;
  return FIRST.filter((name) => params[name] !== undefined && params[name] !== null)
    .slice(0, ROWS)
    .map((name) => ({ label: labelOf(name), text: textOf(name, params[name]) }));
}
