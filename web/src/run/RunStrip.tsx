/** The run order: one card for each toolpath, setup by setup, with the dependency lines above the cards. */

import { type KeyboardEvent, type PointerEvent, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Setup, Snapshot, Toolpath } from '../api/types';
import { classes, plural } from '../lib/format';
import { gesture } from '../lib/gesture';
import { edgeLine, STATE_WORDS, stateLine } from '../lib/words';
import { cancelRun, removeToolpath, reorder } from '../state/project';
import { follows, needs } from '../state/chain';
import { isBusy, placeOf, runOrder, toolpathOf, useSnap } from '../state/server';
import { select, toggleFold, ui, useUi } from '../state/ui';
import { State } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { type Anchor, anchorOf } from '../ui/Popover';
import { AddMenu } from '../toolpaths/AddMenu';
import { ToolpathMenu } from '../toolpaths/ToolpathMenu';
import { Thumb } from '../view/Thumb';
import { HoverCard } from './HoverCard';
import { dropPlace, type Line, linesOf, type Place } from './lines';

interface Hover {
  id: number;
  at: Element;
}

interface Sorting {
  id: number;
  to: number;
  dx: number;
  width: number;
  from: number;
}

function Progress({ snap }: { snap: Snapshot }) {
  const { plan, lanes } = snap.jobs;
  const lane = lanes.find((l) => l.active);
  if (!isBusy(snap)) return null;
  const at = toolpathOf(snap, plan?.toolpath_id ?? lane?.toolpath_id ?? null);
  const what = plan?.phase === 'simulating' ? 'Simulates' : 'Generates';
  return (
    <>
      <span className="stp">
        <span>
          {at ? `${what} ${placeOf(snap, at.id)} ${at.name}` : plan?.phase === 'simulating' ? 'Simulates the run' : (lane?.job ?? 'The engine works')}
          {lane?.phase ? `: ${lane.phase}` : ''}
        </span>
        {typeof lane?.elapsed_s === 'number' && <span className="mut">{`${lane.elapsed_s} s`}</span>}
      </span>
      <button type="button" className="quiet s" onClick={cancelRun}>
        Cancel
      </button>
    </>
  );
}

function Summary({ list }: { list: Toolpath[] }) {
  const count = new Map<string, Toolpath[]>();
  for (const t of list) count.set(t.state, [...(count.get(t.state) ?? []), t]);
  return (
    <span className="sum">
      {[...count.values()].map((q) => {
        const w = STATE_WORDS[(q[0] as Toolpath).state];
        return (
          <State key={w.word} tone={w.tone} icon={w.icon} tip={w.word}>
            {q.length}
          </State>
        );
      })}
    </span>
  );
}

function Card(props: {
  t: Toolpath;
  place: number;
  on: boolean;
  mark: string;
  style?: React.CSSProperties | undefined;
  lifted: boolean;
  onPress: (e: PointerEvent<HTMLDivElement>) => void;
  onKey: (e: KeyboardEvent<HTMLDivElement>) => void;
  onMenu: (at: Anchor) => void;
}) {
  const snap = useSnap();
  const { t, on } = props;
  const hidden = useUi((s) => s.hidden.includes(t.id));
  const w = STATE_WORDS[t.state];
  const works = t.state === 'generating' || t.state === 'waiting';
  return (
    <div
      className={classes('it', on && 'on', props.mark, !t.result_key && 'nores', !t.enabled && 'offop', works && 'works', props.lifted && 'lift')}
      style={props.style}
      data-id={t.id}
      role="option"
      tabIndex={on ? 0 : -1}
      aria-selected={on}
      aria-label={`${props.place} ${t.name}, ${stateLine(snap, t)}`}
      onPointerDown={props.onPress}
      onKeyDown={props.onKey}
      onContextMenu={(e) => {
        e.preventDefault();
        props.onMenu({ x: e.clientX, y: e.clientY, top: e.clientY });
      }}
    >
      <Thumb t={t} />
      {works && (
        <span className={`rv t-${w.tone}`}>
          <Icon name={w.icon} />
        </span>
      )}
      <i className="n">{props.place}</i>
      {hidden && (
        <span className="offm">
          <Icon name="eyeoff" />
        </span>
      )}
      <b>{t.name}</b>
      <State tone={w.tone} icon={w.icon}>
        {w.word}
      </State>
    </div>
  );
}

/** Follows the size and the place of the cards, and gives the lines between them. */
function useLines(bar: React.RefObject<HTMLDivElement | null>, snap: Snapshot, sorting: Sorting | null) {
  const [state, setState] = useState<{ lines: Line[]; width: number; height: number }>({ lines: [], width: 0, height: 0 });
  const folds = useUi((s) => s.folds);
  const measure = useCallback(() => {
    const e = bar.current;
    const cards = e?.querySelector('.its');
    if (!e || !cards) return setState({ lines: [], width: 0, height: 0 });
    const b = e.getBoundingClientRect();
    const base = cards.getBoundingClientRect().top - b.top + 25;
    const place = (id: number): Place | null => {
      const card = e.querySelector(`.it[data-id="${id}"]`);
      const box = card ?? e.querySelector(`.grp[data-setup="${toolpathOf(snap, id)?.setup_id}"]`);
      if (!box) return null;
      const r = box.getBoundingClientRect();
      return { left: r.left - b.left + e.scrollLeft, width: r.width, folded: !card };
    };
    const order = runOrder(snap).map((t) => t.id);
    setState({ lines: linesOf(snap.edges, order, place, base), width: e.scrollWidth, height: base + 2 });
  }, [snap]);
  useLayoutEffect(() => {
    measure();
    // The cards slide for a short time after a drag.
    const timer = setTimeout(measure, 180);
    return () => clearTimeout(timer);
  }, [measure, folds, sorting?.to, sorting === null]);
  useEffect(() => {
    if (!bar.current) return;
    const watch = new ResizeObserver(measure);
    watch.observe(bar.current);
    return () => watch.disconnect();
  }, [measure]);
  return state;
}

export function RunStrip() {
  const snap = useSnap();
  const sel = useUi((s) => s.sel);
  const folds = useUi((s) => s.folds);
  const bar = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<Hover | null>(null);
  const [sorting, setSorting] = useState<Sorting | null>(null);
  const [menu, setMenu] = useState<{ id: number; at: Anchor } | null>(null);
  const [adding, setAdding] = useState<Anchor | null>(null);
  const [ends, setEnds] = useState('');
  const timer = useRef(0);
  const muted = useRef<number | null>(null);
  const drawing = useLines(bar, snap, sorting);
  const order = runOrder(snap);
  const many = snap.setups.length > 1;
  const focus = hover?.id ?? sel;
  const up = focus === null ? new Set<number>() : needs(snap.edges, focus);
  const down = focus === null ? new Set<number>() : follows(snap.edges, focus);

  const show = (id: number, at: Element, now = false) => {
    clearTimeout(timer.current);
    if (hover || now) return setHover({ id, at });
    timer.current = window.setTimeout(() => at.isConnected && setHover({ id, at }), 220);
  };
  const hide = (now = false) => {
    clearTimeout(timer.current);
    if (now) return setHover(null);
    timer.current = window.setTimeout(() => setHover(null), 140);
  };

  const edges = () => {
    const e = bar.current;
    if (!e) return;
    setEnds(classes(e.scrollLeft > 4 && 'more-l', e.scrollLeft + e.clientWidth < e.scrollWidth - 4 && 'more-r'));
  };
  useLayoutEffect(edges, [snap.toolpaths.length, folds]);
  useEffect(() => {
    bar.current?.querySelector('.it.on')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    edges();
  }, [sel]);
  useEffect(() => {
    const e = bar.current;
    if (!e) return;
    const wheel = (w: WheelEvent) => {
      if (e.scrollWidth <= e.clientWidth || w.deltaX) return;
      w.preventDefault();
      e.scrollLeft += w.deltaY;
    };
    e.addEventListener('wheel', wheel, { passive: false });
    return () => e.removeEventListener('wheel', wheel);
  }, []);

  /** A card moves only inside its setup. */
  const press = (t: Toolpath, setup: Setup) => (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || (e.target instanceof Element && e.target.closest('button'))) return;
    const cards = [...(e.currentTarget.parentElement?.querySelectorAll('.it') ?? [])];
    const from = cards.indexOf(e.currentTarget);
    const boxes = cards.map((c) => {
      const r = c.getBoundingClientRect();
      return { left: r.left, width: r.width };
    });
    const mine = boxes[from];
    const first = boxes[0];
    const end = boxes.at(-1);
    if (!mine || !first || !end) return;
    const width = boxes[1] ? boxes[1].left - first.left : mine.width;
    let to = from;
    gesture(e, {
      min: 7,
      axis: 'x',
      cursor: 'grabbing',
      move: (m) => {
        hide(true);
        const dx = Math.max(first.left - mine.left - 7, Math.min(end.left - mine.left + 7, m.clientX - e.clientX));
        to = dropPlace(boxes, from, mine.left + mine.width / 2 + dx);
        setSorting({ id: t.id, from, to, dx, width });
      },
      end: (on) => {
        setSorting(null);
        muted.current = t.id;
        hide(true);
        if (!on) return select(t.id);
        const target = toolpathOf(snap, setup.toolpath_ids[to] ?? null);
        if (to !== from && target) reorder(t, target.index);
      },
      cancel: () => setSorting(null),
    });
  };

  const key = (t: Toolpath, setup: Setup) => (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.target !== e.currentTarget) return;
    const way = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!way && !['Enter', ' ', 'Delete', 'Escape'].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') return hide(true);
    if (e.key === 'Delete') return removeToolpath(t);
    if (!way) return select(t.id);
    if (e.altKey) {
      const target = toolpathOf(snap, setup.toolpath_ids[setup.toolpath_ids.indexOf(t.id) + way] ?? null);
      if (target) reorder(t, target.index);
      return;
    }
    const all = [...(bar.current?.querySelectorAll<HTMLElement>('.it') ?? [])];
    const next = all[all.indexOf(e.currentTarget) + way];
    next?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    next?.focus({ preventScroll: true });
    if (next) show(Number(next.dataset['id']), next, true);
  };

  const shift = (t: Toolpath, setup: Setup): React.CSSProperties | undefined => {
    if (!sorting) return undefined;
    if (t.id === sorting.id) return { transform: `translate(${sorting.dx}px,-6px)` };
    if (!setup.toolpath_ids.includes(sorting.id)) return undefined;
    const i = setup.toolpath_ids.indexOf(t.id);
    if (i > sorting.from && i <= sorting.to) return { transform: `translateX(${-sorting.width}px)` };
    if (i < sorting.from && i >= sorting.to) return { transform: `translateX(${sorting.width}px)` };
    return undefined;
  };

  const hovered = hover && !sorting ? toolpathOf(snap, hover.id) : null;
  return (
    <div id="runp" className="p">
      <div className="rh">
        <h2>Run order</h2>
        <div className="msgs" role="status">
          {sorting ? <span className="mut">Drop it at a new place, or press Esc</span> : <Progress snap={snap} />}
        </div>
      </div>
      <div
        className={classes('bar run', many && 'many', isBusy(snap) && 'running', sorting && 'sorting', ends)}
        id="run"
        ref={bar}
        onScroll={() => {
          edges();
          hide(true);
        }}
        onPointerOver={(e) => {
          const card = e.target instanceof Element ? e.target.closest('.it') : null;
          if (!card || sorting || e.buttons) return hide();
          const id = Number((card as HTMLElement).dataset['id']);
          if (id === muted.current) return;
          muted.current = null;
          show(id, card);
        }}
        onPointerLeave={() => {
          muted.current = null;
          hide();
        }}
      >
        <svg className="deps" width={drawing.width} height={drawing.height}>
          {drawing.lines.map((l) => {
            const { from, to, kind, state } = l.edge;
            const lit = from === focus || to === focus || up.has(from) || down.has(to);
            return (
              <g key={`${from}/${to}/${kind}`} className={classes('dl', state, kind === 'regions' && 'reg', lit && !sorting && 'hi')}>
                <path d={l.path} />
                <path className="ah" d={l.arrow} />
                {kind === 'regions' && (
                  <text x={l.middle} y={l.top + 4} textAnchor="middle">
                    Regions
                  </text>
                )}
                <path className="dh" d={l.path} data-tip={edgeLine(snap, l.edge)} onClick={() => select(to)} />
              </g>
            );
          })}
        </svg>
        {snap.setups.map((setup) => {
          const list = setup.toolpath_ids.map((id) => toolpathOf(snap, id)).filter((t) => t !== null);
          const folded = many && (folds[`run/${setup.id}`] ?? false);
          return (
            <div key={setup.id} className={classes('grp', folded && 'fold')} data-setup={setup.id}>
              {many && (
                <button type="button" className="gh" aria-expanded={!folded} onClick={() => toggleFold(`run/${setup.id}`)}>
                  <Icon name={folded ? 'right' : 'down'} />
                  <b>{setup.name}</b>
                  {folded && <span>{plural(list.length, 'toolpath')}</span>}
                  <Summary list={list} />
                </button>
              )}
              {!folded && (
                <div className="its" role="listbox" aria-label={`Run order, ${setup.name}`}>
                  {list.map((t) => (
                    <Card
                      key={t.id}
                      t={t}
                      place={order.indexOf(t) + 1}
                      on={t.id === sel}
                      mark={classes(hover && up.has(t.id) && 'up', hover && down.has(t.id) && 'dn', hover?.id === t.id && 'peek')}
                      lifted={sorting?.id === t.id}
                      style={shift(t, setup)}
                      onPress={press(t, setup)}
                      onKey={key(t, setup)}
                      onMenu={(at) => {
                        hide(true);
                        setMenu({ id: t.id, at });
                      }}
                    />
                  ))}
                </div>
              )}
            </div>
          );
        })}
        <button
          type="button"
          className="plus"
          aria-haspopup="dialog"
          aria-label="Add a toolpath"
          data-tip="Add a toolpath"
          onClick={(e) => setAdding(anchorOf(e.currentTarget))}
        >
          <Icon name="plus" />
        </button>
      </div>
      {hovered && hover && <HoverCard t={hovered} at={hover.at} onEnter={() => clearTimeout(timer.current)} onLeave={() => hide()} />}
      {menu && toolpathOf(snap, menu.id) && <ToolpathMenu t={toolpathOf(snap, menu.id) as Toolpath} at={menu.at} onClose={() => setMenu(null)} />}
      {adding && <AddMenu at={adding} onClose={() => setAdding(null)} />}
    </div>
  );
}

export function useSelection(): Toolpath | null {
  const snap = useSnap();
  const sel = useUi((s) => s.sel);
  const list = runOrder(snap);
  const now = toolpathOf(snap, sel) ?? list[0] ?? null;
  useEffect(() => {
    if (now && now.id !== sel) ui.set({ sel: now.id });
  }, [now?.id, sel]);
  return now;
}
