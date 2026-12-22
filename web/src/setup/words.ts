/** The words of the Setup workspace. */

import { num } from '../lib/format';
import type { ChangeShape, Obstacle, StockChange } from './data';

export const FACES = ['top', 'bottom', 'front', 'back', 'left', 'right'] as const;
export type Face = (typeof FACES)[number];

export const ZERO_XY = [
  { value: 'corner_fl', label: 'Front-left corner' },
  { value: 'corner_fr', label: 'Front-right corner' },
  { value: 'corner_bl', label: 'Back-left corner' },
  { value: 'corner_br', label: 'Back-right corner' },
  { value: 'center', label: 'Center of the stock' },
  { value: 'pins', label: 'Alignment pins' },
  { value: 'manual', label: 'Manual' },
] as const;

export const ZERO_Z = [
  { value: 'stock_top', label: 'Stock top' },
  { value: 'table', label: 'Machine table' },
  { value: 'offset', label: 'Fixed offset' },
  { value: 'manual', label: 'Manual' },
] as const;

export function shapeWord(kind: Obstacle['geometry']['kind'] | ChangeShape['kind']): string {
  return { box: 'box', model: 'model', outline_extrude: 'extruded outline', outline_fill: 'filled outline' }[kind];
}

export function obstacleLine(o: Obstacle): string {
  return `${o.geometry.kind === 'box' ? '' : `${shapeWord(o.geometry.kind)}, `}clearance ${num(o.clearance, 1)} mm`;
}

export function changeLine(c: StockChange): string {
  return `${c.op === 'add' ? 'add' : 'remove'}${c.op === 'add' && c.material ? ` ${c.material}` : ''}${c.volume_label ? `, ${c.volume_label}` : ''}`;
}
