/** The export: each choice with its present value, its fields, and the program that the save writes. */

import { type ReactNode, useEffect, useState } from 'react';
import type { ExportOptions, ExportView, Layout, Snapshot } from '../api/types';
import { toActOn, useDiagnostics } from '../findings/diagnostics';
import { clock, num, plural } from '../lib/format';
import { isBusy, useSnap } from '../state/server';
import { openDialog } from '../state/ui';
import { Cell, Cells, IconButton, Message, Rows, Segments, Select, Switch } from '../ui/controls';
import { Icon } from '../ui/Icon';
import { NumberField, TextField } from '../ui/NumberField';
import { CodeView } from './CodeView';
import { dropTexts, editProject, setOptions, toolChanges, useExport, useText } from './data';

type Part = 'post' | 'files' | 'coords' | 'tools' | 'pauses';

const LAYOUTS: readonly { value: Layout; label: string }[] = [
  { value: 'one', label: 'One file' },
  { value: 'setup', label: 'Per setup' },
  { value: 'toolpath', label: 'Per toolpath' },
];
const LAYOUT_WORDS: Record<Layout, string> = { one: 'one file', setup: 'per setup', toolpath: 'per toolpath' };
const CHANGE_WORDS = { pause: 'M0 pause', m6: 'M6', suppress: 'Bare M0' } as const;
const FAMILY = 'grblhal';

const MESSAGES: readonly [string, string][] = [
  ['Controller default', ''],
  ['Set the zero again', 'Flip stock and re-zero, then Resume'],
  ['Z probe macro', 'Run Z Probe macro, then Resume'],
  ['Corner probe macro', 'Run XYZ Corner Probe macro, then Resume'],
  ['Home, then set the zero', 'Home all axes, re-zero, then Resume'],
];

function summaries(view: ExportView): readonly [Part, string, string][] {
  const { options: o, project: p, files, layout } = view;
  const stops = layout === 'one' ? p.pauses.length : 0;
  return [
    ['post', 'Controller', p.posts.find((q) => q.value === p.post)?.label ?? p.post],
    ['files', 'Files', files.length > 1 ? `${files.length}, ${LAYOUT_WORDS[layout]}` : (files[0]?.name ?? 'none')],
    ['coords', 'Coordinates', `${o.wcs ?? 'G54'}, ${o.dry_run ? 'dry run' : `safe Z ${num(o.safe_z ?? p.safe_z, 1)}`}`],
    ['tools', 'Tool change', `${o.tool_change ? CHANGE_WORDS[o.tool_change] : 'Controller default'}${o.warmup_s ? `, ${o.warmup_s} s wait` : ''}`],
    ['pauses', 'Setup pauses', p.setups < 2 ? 'none, one setup' : stops ? plural(stops, 'stop') : 'none, one file each'],
  ];
}

interface PartProps {
  view: ExportView;
  set: (change: Partial<ExportOptions>) => void;
}

/** A choice that can also come from the machine profile. */
function FromMachine({ label, tip, option, value }: { label: string; tip: string; option: string; value: boolean | null }) {
  const write = (v: string) => editProject({ edit: 'controller_option', option, value: v === '' ? null : v === 'yes' });
  return (
    <Cell label={label} tip={tip}>
      <Select
        label={label}
        value={value === null ? '' : value ? 'yes' : 'no'}
        choices={[
          { value: '', label: 'From the machine' },
          { value: 'yes', label: 'Yes' },
          { value: 'no', label: 'No' },
        ]}
        onChange={write}
      />
    </Cell>
  );
}

function PostPart({ view }: PartProps) {
  const p = view.project;
  return (
    <Cells one>
      <Cell label="Controller">
        <Select label="Controller" value={p.post} choices={p.posts} onChange={(format) => editProject({ edit: 'post', format })} />
      </Cell>
      {p.post === FAMILY && (
        <>
          <FromMachine label="Waits for the spindle" tip="The controller waits after M3, so the program has no pause." option="waits_for_spindle" value={p.waits_for_spindle} />
          <FromMachine label="Mist output, M7" tip="Without the output, the controller refuses M7." option="mist_output" value={p.mist_output} />
          <Cell label="Drill cycles, G81 to G83" tip="The simulation shows the long form of the moves.">
            <Switch
              label="Drill cycles of the controller"
              on={p.native_drill_cycles === true}
              onChange={(on) => editProject({ edit: 'controller_option', option: 'native_drill_cycles', value: on })}
            />
          </Cell>
        </>
      )}
    </Cells>
  );
}

function FilesPart({ view, set, at, onFile }: PartProps & { at: number; onFile: (at: number) => void }) {
  const snap = useSnap();
  const { options: o, files } = view;
  const left = snap.toolpaths.filter((t) => t.enabled && (t.state !== 'done' || t.next_action !== 'none'));
  const add = (word: string) => {
    if (!o.name.includes(word)) set({ name: o.name.includes('.') ? o.name.replace(/(\.[^.]*)$/, `_${word}$1`) : `${o.name}_${word}` });
  };
  return (
    <>
      <Segments label="Files of the export" value={view.layout} choices={LAYOUTS} onChange={(layout) => set({ layout })} />
      <Cell label="Name">
        <TextField label="Name of the files" value={o.name} onCommit={(name) => name && set({ name })} />
      </Cell>
      <div className="tk">
        {['{job}', '{setup}', '{toolpath}'].map((w) => (
          <button type="button" className="quiet s" key={w} data-tip="Put it in the name" onClick={() => add(w)}>
            {w}
          </button>
        ))}
      </div>
      {files.map((f, i) => (
        <button type="button" className="fli" key={f.name} aria-pressed={i === at} data-tip={f.name} onClick={() => onFile(i)}>
          <span>{f.name}</span>
          <span>{plural(f.lines, 'line').replace(/\B(?=(\d{3})+ )/g, ' ')}</span>
        </button>
      ))}
      <Rows
        className="sm1"
        rows={[
          ['Cycle time', snap.sim.status === 'current' ? clock(snap.sim.total_s) : 'not simulated'],
          ['Tool changes', toolChanges(snap)],
        ]}
      />
      {left.length > 0 && <Message tone="warn">{`Not in the files: ${left.map((t) => t.name).join(', ')}`}</Message>}
    </>
  );
}

function CoordsPart({ view, set }: PartProps) {
  const { options: o, project: p } = view;
  const zeros = ['G54', 'G55', 'G56', 'G57', 'G58', 'G59'].map((g) => ({ value: g, label: g }));
  return (
    <>
      <Cells one>
        <Cell label="Work zero">
          <Select label="Work zero" value={o.wcs ?? ''} choices={[{ value: '', label: 'Controller default' }, ...zeros]} onChange={(g) => set({ wcs: g || null })} />
        </Cell>
        <Cell label="Safe Z of the project">
          <NumberField label="Safe Z of the project" unit="mm" value={p.safe_z} min={0} openMin onCommit={(v) => v !== null && editProject({ edit: 'post', safe_z: v })} />
        </Cell>
        <Cell label="Safe Z of this export" tip="Empty takes the safe Z of the project.">
          <NumberField label="Safe Z of this export" unit="mm" value={o.safe_z} empty="As the project" clearable min={0} openMin onCommit={(v) => set({ safe_z: v })} />
        </Cell>
        <Cell label="Dry run" tip="Each cutting move stays at the safe Z.">
          <Switch label="Dry run" on={o.dry_run} onChange={(dry_run) => set({ dry_run })} />
        </Cell>
      </Cells>
      {o.dry_run && <Message tone="warn">Dry run is on. The program cuts nothing.</Message>}
    </>
  );
}

function ToolsPart({ view, set }: PartProps) {
  const { options: o } = view;
  return (
    <Cells one>
      <Cell label="Tool change">
        <Select
          label="Tool change"
          value={o.tool_change ?? ''}
          choices={[
            { value: '', label: 'Controller default' },
            { value: 'pause', label: 'M0 pause with a message' },
            { value: 'm6', label: 'M6 tool change' },
            { value: 'suppress', label: 'Bare M0 pause' },
          ]}
          onChange={(v) => set({ tool_change: (v || null) as ExportOptions['tool_change'] })}
        />
      </Cell>
      <Cell label="Spindle wait" tip="A pause after each spindle start.">
        <NumberField label="Spindle wait" unit="s" integer value={o.warmup_s} min={0} max={600} onCommit={(v) => set({ warmup_s: v ?? 0 })} />
      </Cell>
    </Cells>
  );
}

function PausesPart({ view }: PartProps) {
  const { pauses } = view.project;
  if (pauses.length === 0) return <p className="hint">One setup, so the program has no setup pause.</p>;
  const write = (id: number, message: string) => editProject({ edit: 'setup_pause_message', id, message: message || null });
  return (
    <>
      {view.layout !== 'one' && <p className="hint">Each file has no more than one setup, so no pause is necessary.</p>}
      {pauses.map((p) => {
        const text = p.message ?? '';
        const known = MESSAGES.some(([, m]) => m === text);
        return (
          <div key={p.setup_id}>
            <Cell label={`Before ${p.name}`}>
              <Select
                label={`Message before ${p.name}`}
                value={text}
                choices={[...MESSAGES.map(([label, value]) => ({ value, label })), ...(known ? [] : [{ value: text, label: 'Own text' }])]}
                onChange={(m) => write(p.setup_id, m)}
              />
            </Cell>
            <TextField label={`Text of the stop before ${p.name}`} value={text} placeholder={`Setup change: ${p.name}`} onCommit={(m) => write(p.setup_id, m)} />
          </div>
        );
      })}
    </>
  );
}

function Program({ view, at, onFile }: { view: ExportView; at: number; onFile: (at: number) => void }) {
  const [line, setLine] = useState<number | null>(null);
  const read = useText(view, at);
  const file = view.files[at];
  useEffect(() => setLine(null), [at, view.key]);
  if (!file) return <Message tone="warn">{view.error ?? 'There is no program.'}</Message>;
  const marks = file.findings.filter((f) => f.severity !== 'info');
  return (
    <div className="xg">
      <div className="xh">
        <b data-tip={file.name}>{file.name}</b>
        <span className="n">{file.lines.toLocaleString('en').replaceAll(',', ' ')} lines</span>
        <span className="sp" />
        {view.files.length > 1 && (
          <>
            <IconButton small icon="left" label="File before" disabled={at === 0} onClick={() => onFile(at - 1)} />
            <span className="mut">
              {at + 1} of {view.files.length}
            </span>
            <IconButton small icon="right" label="Next file" disabled={at === view.files.length - 1} onClick={() => onFile(at + 1)} />
          </>
        )}
      </div>
      {marks.length > 0 && (
        <div className="gv">
          {marks.slice(0, 2).map((f) => (
            <div className="lr1" key={`${f.line}/${f.text}`}>
              <span className={f.severity === 'error' ? 't-bad' : 't-warn'}>
                <Icon name={f.severity === 'error' ? 'bad' : 'warn'} /> Line {f.line}: {f.text}
              </span>
              <button type="button" className="lnk" onClick={() => setLine(f.line)}>
                Show
              </button>
            </div>
          ))}
          {marks.length > 2 && <p className="hint">and {marks.length - 2} more, marked in the text</p>}
        </div>
      )}
      {read.data === null ? (
        <Message icon={read.error ? 'warn' : 'busy'}>{read.error ?? 'The program loads'}</Message>
      ) : (
        <CodeView file={file} text={read.data} line={line} />
      )}
    </div>
  );
}

/** Nothing needs a look before the export. */
export function isCalm(snap: Snapshot, view: ExportView, toAct: number): boolean {
  const on = snap.toolpaths.filter((t) => t.enabled);
  return (
    toAct === 0 &&
    on.length > 0 &&
    on.every((t) => t.next_action === 'none') &&
    snap.sim.status === 'current' &&
    !view.options.dry_run &&
    view.files.every((f) => f.findings.every((q) => q.severity === 'info'))
  );
}

export function ExportPanel() {
  const snap = useSnap();
  const read = useExport(snap);
  const toAct = toActOn(useDiagnostics(snap).data).length;
  const [part, setPart] = useState<Part>('files');
  const [file, setFile] = useState(0);
  useEffect(() => dropTexts, []);
  const view = read.data;
  if (isBusy(snap) || !view) {
    return (
      <section className="p" id="outp" aria-label="Export">
        <div className="xt">
          <h2>Export</h2>
        </div>
        <Message icon={read.error ? 'warn' : 'busy'}>{read.error ?? 'The program is ready after the run.'}</Message>
      </section>
    );
  }
  const at = Math.min(file, Math.max(0, view.files.length - 1));
  const props: PartProps = { view, set: (change) => setOptions(view, change) };
  const parts: Record<Part, () => ReactNode> = {
    post: () => <PostPart {...props} />,
    files: () => <FilesPart {...props} at={at} onFile={setFile} />,
    coords: () => <CoordsPart {...props} />,
    tools: () => <ToolsPart {...props} />,
    pauses: () => <PausesPart {...props} />,
  };
  const page = (address: string) => window.open(address, '_blank', 'noopener');
  return (
    <section className="p" id="outp" aria-label="Export">
      <div className="xt">
        <h2>Export</h2>
        <span className="sp" />
        <button type="button" className="quiet" onClick={() => page('/api/setup-sheet')}>
          Setup sheet
        </button>
        <button type="button" className="quiet" onClick={() => page('/api/export/svg')}>
          SVG preview
        </button>
        <button
          type="button"
          className={isCalm(snap, view, toAct) ? 'pri' : 'dgr'}
          disabled={view.files.length === 0}
          onClick={() => openDialog({ kind: 'export' })}
        >
          Export G-code{view.files.length > 1 && `, ${view.files.length} files`}
        </button>
      </div>
      <div className="xb">
        <div className="xl" role="tablist" aria-label="Choices of the export" aria-orientation="vertical">
          {summaries(view).map(([value, label, now]) => (
            <button type="button" role="tab" key={value} aria-selected={part === value} onClick={() => setPart(value)}>
              <span>{label}</span>
              <b data-tip={now}>{now}</b>
            </button>
          ))}
        </div>
        <div className="xf" role="tabpanel" aria-label={summaries(view).find(([v]) => v === part)?.[1]}>
          {parts[part]()}
        </div>
        <Program view={view} at={at} onFile={setFile} />
      </div>
    </section>
  );
}
