/** The five planes of an operation against the stock. A person drags a line, or edits its value at the right. */

import { useRef, useState } from 'react';
import type { Toolpath } from '../api/types';
import { AxisText, useWidth } from '../charts/Chart';
import { classes, num } from '../lib/format';
import { gesture } from '../lib/gesture';
import { act } from '../state/act';
import { drafts } from '../view/drafts';
import { NumberField } from '../ui/NumberField';
import type { Detail, HeightKey } from './detail';
import type { Params } from './params';

const PLANES: readonly { key: HeightKey; name: string; use: string }[] = [
  { key: 'clearance_z', name: 'Clearance', use: 'Rapid moves between cuts of different places run at this height.' },
  { key: 'retract_z', name: 'Retract', use: 'The tool lifts to this height between cuts.' },
  { key: 'feed_z', name: 'Feed', use: 'The tool changes from rapid to feed at this height.' },
  { key: 'top_z', name: 'Top', use: 'The cut starts at this height.' },
  { key: 'bottom_z', name: 'Bottom', use: 'The cut stops at this height.' },
];

const ROW = 32;
const VALUES = 178;

/** Keeps the order of the rows and gives each row its place. */
export function spread(wanted: readonly number[], gap: number, low: number, high: number): number[] {
  const y = [...wanted];
  for (let i = 0; i < y.length; i++) y[i] = Math.max(y[i] as number, i ? (y[i - 1] as number) + gap : low);
  let most = high;
  for (let i = y.length - 1; i >= 0; i--) {
    y[i] = Math.min(y[i] as number, most);
    most = (y[i] as number) - gap;
  }
  return y;
}

interface Props {
  t: Toolpath;
  p: Params;
  detail: Detail | null;
  /** The height of the stock bottom in the frame of the heights, or null when it is not known. */
  bottom: number | null;
  thick: number;
  height: number;
}

export function HeightsDrawing({ t, p, detail, bottom, thick, height }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const width = useWidth(box);
  const [draft, setDraft] = useState<{ key: HeightKey; z: number } | null>(null);
  const [hot, setHot] = useState<HeightKey | null>(null);
  const valueOf = (key: HeightKey) => (draft?.key === key ? draft.z : p.heights[key]);
  const planes = PLANES.map((q) => ({ ...q, z: valueOf(q.key) })).filter((q) => q.z !== null) as { key: HeightKey; name: string; use: string; z: number }[];
  const all = [...planes.map((q) => q.z), ...(bottom === null ? [] : [bottom, bottom + thick])];
  const span = Math.max(...all) - Math.min(...all) || 1;
  const high = Math.max(...all) + span * 0.06;
  const low = Math.min(...all) - span * 0.08;
  const Y = (z: number) => 10 + ((high - z) / (high - low)) * (height - 20);
  const wide = Math.max(110, width - VALUES - 32);
  const order = [...planes].sort((a, b) => b.z - a.z);
  const places = spread(order.map((q) => Y(q.z)), ROW, 17, height - 17);
  const usesFloor = p.heights.floor !== null;

  const show = (key: HeightKey | null, z: number | null) => {
    setHot(key);
    drafts.set({ planes: key && z !== null && bottom !== null ? [{ z: z - bottom, hot: true }] : [] });
  };
  const write = (key: HeightKey, z: number) => {
    void act('set_toolpath_heights', { toolpath_id: t.id, args: { [key]: z } }).then(() => setDraft(null));
  };

  return (
    <div className="hd" ref={box} style={{ height }} onPointerLeave={() => !draft && show(null, null)}>
      <div className="hbox">
        <svg className="cv" width={wide + 30} height={height} role="img" aria-label="Heights of the operation against the stock">
          {bottom !== null && (
            <>
              <rect className="h-stock" x={26} y={Y(bottom + thick)} width={wide - 52} height={Y(bottom) - Y(bottom + thick)} />
              <AxisText x={32} y={Y(bottom) - 6}>
                Stock
              </AxisText>
            </>
          )}
          {order.map((q, i) => {
            const fixed = q.key === 'bottom_z' && usesFloor;
            const line = `M8 ${Y(q.z)}H${wide}`;
            return (
              <g
                key={q.key}
                className={classes('hl', fixed && 'un', hot === q.key && 'hot')}
                data-tip={`${q.name}: Z ${num(q.z)}\n${fixed ? 'The floor sets this height.' : q.use}`}
                onPointerEnter={() => !draft && show(q.key, q.z)}
                onPointerDown={(e) => {
                  if (e.button !== 0 || fixed) return;
                  e.preventDefault();
                  const from = q.z;
                  let z = from;
                  gesture(e, {
                    min: 3,
                    axis: 'y',
                    cursor: 'ns-resize',
                    move: (m) => {
                      z = Math.round((from - ((m.clientY - e.clientY) * (high - low)) / (height - 20)) * 10) / 10;
                      setDraft({ key: q.key, z });
                      show(q.key, z);
                    },
                    end: (moved) => (moved && z !== from ? write(q.key, z) : setDraft(null)),
                    cancel: () => {
                      setDraft(null);
                      show(null, null);
                    },
                  });
                }}
              >
                <path className="hit-w" d={line} />
                <path d={`${line}L${wide + 22} ${places[i]}h6`} />
              </g>
            );
          })}
        </svg>
      </div>
      <div className="hrows" style={{ left: wide + 32, height }}>
        {order.map((q, i) => {
          const fixed = q.key === 'bottom_z' && usesFloor;
          const set = detail?.heights_set.includes(q.key);
          return (
            <div key={q.key} className={classes('hrow', 'two', fixed && 'un')} style={{ top: (places[i] ?? 0) - 14 }} onPointerEnter={() => !draft && show(q.key, q.z)}>
              <span className="lb">{q.name}</span>
              <NumberField
                name={q.key}
                label={`${q.name} height`}
                unit="mm"
                step={0.5}
                value={q.z}
                auto={set === false}
                disabled={fixed}
                onDraft={(z) => {
                  setDraft(z === null ? null : { key: q.key, z });
                  show(z === null ? null : q.key, z);
                }}
                onCommit={(z) => z !== null && write(q.key, z)}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}
