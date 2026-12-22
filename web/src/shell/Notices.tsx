/** The messages: the lost connection, the notices of the host, and the answers to an act. */

import { host } from '../api/client';
import { attempt } from '../state/act';
import { useOnline, useSnap } from '../state/server';
import { unsay, useUi } from '../state/ui';
import { IconButton } from '../ui/controls';
import { Icon, type IconName } from '../ui/Icon';

const NOTICE_ICONS: Record<string, IconName> = { info: 'unk', warning: 'warn', error: 'bad' };
const SHOWN = 4;

export function Notices() {
  const { notices } = useSnap();
  const online = useOnline();
  const toasts = useUi((s) => s.toasts);
  return (
    <div id="ntc">
      {!online && (
        <div className="sh-nt nt-warn" role="status">
          <Icon name="warn" />
          <div>
            <b>No connection to the engine</b>
            <p>The page connects again by itself. Until then, it makes no edit.</p>
          </div>
        </div>
      )}
      {notices.slice(-SHOWN).map((n) => (
        <div className={`sh-nt nt-${{ info: 'unk', warning: 'warn', error: 'bad' }[n.severity]}`} role="status" key={`n${n.id}`}>
          <Icon name={NOTICE_ICONS[n.severity] ?? 'unk'} />
          <div>
            <p>{n.text}</p>
          </div>
          <IconButton icon="x" small label="Close the message" onClick={() => void attempt(() => host.dismiss(n.id), true)} />
        </div>
      ))}
      {toasts.map((t) => (
        <div className={`sh-nt nt-${t.tone === 'info' ? 'unk' : t.tone}`} role={t.tone === 'bad' ? 'alert' : 'status'} key={`t${t.id}`}>
          <Icon name={t.tone === 'info' ? 'unk' : t.tone} />
          <div>
            <p>{t.text}</p>
          </div>
          {t.act && (
            <button
              type="button"
              className="quiet s"
              onClick={() => {
                unsay(t.id);
                t.act?.run();
              }}
            >
              {t.act.label}
            </button>
          )}
          <IconButton icon="x" small label="Close the message" onClick={() => unsay(t.id)} />
        </div>
      ))}
    </div>
  );
}
