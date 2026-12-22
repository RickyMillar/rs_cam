import { host } from '../api/client';
import type { Toolpath } from '../api/types';
import { attempt } from '../state/act';
import { edit } from '../state/edits';
import { generate, removeToolpath, setEnabled } from '../state/project';
import { isBusy, useSnap } from '../state/server';
import { select, toggleHidden, ui, useUi } from '../state/ui';
import { type Anchor, Menu, type MenuItem } from '../ui/Popover';

export function ToolpathMenu({ t, at, onClose }: { t: Toolpath; at: Anchor; onClose: () => void }) {
  const snap = useSnap();
  const hidden = useUi((s) => s.hidden.includes(t.id));
  const flags = (f: { locked?: boolean; auto_regen?: boolean }) => () => void attempt(() => host.flags(t.id, f));
  const others = snap.setups.filter((s) => s.id !== t.setup_id);
  const items: (MenuItem | 'line')[] = [
    { label: t.result_key ? 'Regenerate' : 'Generate', icon: 'play', keys: 'G', run: () => generate(t), disabled: isBusy(snap) || !t.enabled },
    { label: 'Generate after each edit', checked: t.auto_regen, run: flags({ auto_regen: !t.auto_regen }) },
    { label: 'Lock the result', checked: t.locked, note: 'A locked toolpath keeps its result.', run: flags({ locked: !t.locked }) },
    'line',
    { label: hidden ? 'Show' : 'Hide', icon: hidden ? 'eye' : 'eyeoff', keys: 'V', run: () => toggleHidden(t.id) },
    { label: t.enabled ? 'Turn off' : 'Turn on', icon: 'power', keys: 'O', run: () => setEnabled(t, !t.enabled) },
    'line',
    {
      label: 'Rename',
      keys: 'F2',
      run: () => {
        select(t.id);
        ui.set({ ws: 'toolpaths' });
        setTimeout(() => document.querySelector<HTMLInputElement>('[data-field="toolpath-name"]')?.select(), 60);
      },
    },
    { label: 'Duplicate', icon: 'plus', run: () => void edit({ edit: 'duplicate_toolpath', id: t.id }) },
    ...others.map((s) => ({
      label: `Move to ${s.name}`,
      run: () => void edit.tool('move_toolpath_to_setup', { toolpath_index: t.index, target_setup_index: s.index }),
    })),
    'line',
    { label: 'Delete', icon: 'x', keys: 'Delete', danger: true, run: () => removeToolpath(t) },
  ];
  return <Menu at={at} items={items} label={t.name} onClose={onClose} />;
}
