/** The six faces of the stock, each as a small cube with the face that points up. */

import { classes, upperFirst } from '../lib/format';
import { type Face, FACES } from './words';

const P = { t: [22, 3], r: [38, 11], l: [6, 11], c: [22, 19], rb: [38, 28], lb: [6, 28], b: [22, 36] } as const;
const face = (...names: (keyof typeof P)[]) => `M${names.map((n) => P[n].join(' ')).join('L')}Z`;

/** The three faces that you see are the top, the front and the right. The others are drawn as if you see through. */
const SHAPE: Record<Face, { d: string; hidden: boolean }> = {
  top: { d: face('t', 'r', 'c', 'l'), hidden: false },
  front: { d: face('l', 'c', 'b', 'lb'), hidden: false },
  right: { d: face('c', 'r', 'rb', 'b'), hidden: false },
  bottom: { d: `M${P.lb.join(' ')}L22 20L${P.rb.join(' ')}L${P.b.join(' ')}Z`, hidden: true },
  back: { d: `M${P.t.join(' ')}L${P.r.join(' ')}L${P.rb.join(' ')}L22 20Z`, hidden: true },
  left: { d: `M${P.t.join(' ')}L${P.l.join(' ')}L${P.lb.join(' ')}L22 20Z`, hidden: true },
};

export function FacePicker({ value, onPick }: { value: string; onPick: (f: Face) => void }) {
  return (
    <div className="faces" role="radiogroup" aria-label="Face up">
      {FACES.map((f) => (
        <button type="button" key={f} role="radio" aria-checked={f === value} onClick={() => onPick(f)}>
          <svg width="44" height="39" aria-hidden="true">
            {!SHAPE[f].hidden && <path className="fk" d={face('t', 'r', 'rb', 'b', 'lb', 'l')} />}
            <path className={classes('fu', SHAPE[f].hidden && 'thr')} d={SHAPE[f].d} />
            <path className={classes('fl', SHAPE[f].hidden && 'see')} d={`${face('t', 'r', 'rb', 'b', 'lb', 'l')}M${P.l.join(' ')}L${P.c.join(' ')}L${P.r.join(' ')}M${P.c.join(' ')}L${P.b.join(' ')}`} />
          </svg>
          {upperFirst(f)}
        </button>
      ))}
    </div>
  );
}
