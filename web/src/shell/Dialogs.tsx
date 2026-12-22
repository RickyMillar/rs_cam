import { host } from '../api/client';
import { fileName } from '../lib/format';
import { attempt } from '../state/act';
import { saveProject } from '../state/project';
import { useSnap } from '../state/server';
import { closeDialog, openDialog, useUi } from '../state/ui';
import { ExportDialog } from '../ready/ExportDialog';
import { LibraryDialog } from './LibraryDialog';
import { MachinesDialog } from './MachinesDialog';
import { PlanDialog } from './PlanDialog';
import { LargeDialog } from '../toolpaths/LargeDialog';
import { Message } from '../ui/controls';
import { Dialog } from '../ui/Dialog';
import { ImportDialog, OpenDialog, SaveAsDialog } from './FileDialog';
import { KEYS } from './keys';

const KEY_NAMES: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→' };

function KeysDialog() {
  return (
    <Dialog title="Keyboard and mouse" name="keys">
      <div className="kys">
        {KEYS.map((group) => (
          <section key={group.title}>
            <h2>{group.title}</h2>
            <table>
              <tbody>
                {group.keys.map((k) => (
                  <tr key={k.keys + k.does}>
                    <td>
                      <kbd>{KEY_NAMES[k.keys] ?? k.keys}</kbd>
                    </td>
                    <td>{k.does}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        ))}
      </div>
    </Dialog>
  );
}

function UnsavedDialog({ what, then }: { what: string; then: (discard: boolean) => void }) {
  const { project } = useSnap();
  const go = (discard: boolean) => {
    closeDialog();
    then(discard);
  };
  const save = async () => {
    if (!project.path) return openDialog({ kind: 'save-as', then: () => then(false) });
    if (await saveProject()) go(false);
  };
  return (
    <Dialog
      title={`Save the changes to ${project.path ? fileName(project.path) : project.name || 'the project'}?`}
      foot={
        <>
          <button type="button" className="quiet" onClick={() => go(true)}>
            {`${what} without a save`}
          </button>
          <span className="sp" />
          <button type="button" className="quiet" onClick={closeDialog}>
            Cancel
          </button>
          <button type="button" className="pri" data-first onClick={() => void save()}>
            Save
          </button>
        </>
      }
    >
      <p>Without a save, you lose the changes.</p>
    </Dialog>
  );
}

function WarningsDialog() {
  const { project } = useSnap();
  return (
    <Dialog title="The project opened with warnings">
      <div className="wl">
        {project.load_warnings.map((w) => (
          <Message tone="warn" key={w}>
            {w}
          </Message>
        ))}
      </div>
    </Dialog>
  );
}

/** The question of the host comes first: it stops the engine until there is an answer. */
function ConfirmDialog({ message, accept }: { message: string; accept: string }) {
  const answer = (yes: boolean) => void attempt(() => host.confirm(yes));
  return (
    <Dialog
      title="The engine asks"
      onClose={() => answer(false)}
      foot={
        <>
          <span className="sp" />
          <button type="button" className="quiet" onClick={() => answer(false)}>
            Cancel
          </button>
          <button type="button" className="pri" data-first onClick={() => answer(true)}>
            {accept}
          </button>
        </>
      }
    >
      {message.split('\n').map((line, i) => (
        <p key={line + String(i)}>{line}</p>
      ))}
    </Dialog>
  );
}

export function Dialogs() {
  const { jobs } = useSnap();
  const dialog = useUi((s) => s.dialog);
  if (jobs.confirm) return <ConfirmDialog message={jobs.confirm.message} accept={jobs.confirm.accept_label} />;
  switch (dialog?.kind) {
    case 'open':
      return <OpenDialog />;
    case 'import':
      return <ImportDialog key={dialog.relink} relink={dialog.relink} />;
    case 'save-as':
      return <SaveAsDialog then={dialog.then} />;
    case 'unsaved':
      return <UnsavedDialog what={dialog.what} then={dialog.then} />;
    case 'keys':
      return <KeysDialog />;
    case 'warnings':
      return <WarningsDialog />;
    case 'library':
      return <LibraryDialog />;
    case 'machines':
      return <MachinesDialog />;
    case 'plan':
      return <PlanDialog />;
    case 'export':
      return <ExportDialog />;
    case 'large':
      return <LargeDialog what={dialog.what} />;
    case 'ask':
      return (
        <Dialog
          title={dialog.title}
          foot={
            <>
              <span className="sp" />
              <button type="button" className="quiet" onClick={closeDialog}>
                Cancel
              </button>
              <button
                type="button"
                className="pri"
                data-first
                onClick={() => {
                  closeDialog();
                  dialog.run();
                }}
              >
                {dialog.accept}
              </button>
            </>
          }
        >
          <p>{dialog.text}</p>
        </Dialog>
      );
    default:
      return null;
  }
}
