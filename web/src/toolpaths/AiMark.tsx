/** A small mark for a change that the AI made. Undo takes it back while it is the last change. */

import type { Snapshot, Toolpath } from '../api/types';
import { undo } from '../state/project';
import { ui, useUi } from '../state/ui';
import { Icon } from '../ui/Icon';

export function AiMark({ snap, t }: { snap: Snapshot; t: Toolpath }) {
  const kept = useUi((s) => s.kept);
  const { steps } = snap.undo;
  const step = steps.findLast((s) => s.author === 'ai' && s.toolpath_id === t.id && !kept.includes(s.id));
  if (!step) return null;
  const last = steps.at(-1)?.id === step.id;
  return (
    <div className="aim">
      <Icon name="ai" />
      <span>{step.label}</span>
      {last && (
        <button type="button" onClick={undo}>
          Undo
        </button>
      )}
      <button type="button" onClick={() => ui.set({ kept: [...kept, step.id] })}>
        Keep
      </button>
    </div>
  );
}
