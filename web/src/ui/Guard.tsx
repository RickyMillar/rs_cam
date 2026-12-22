/** Keeps a fault in one panel from an empty page. The other parts continue to work. */

import { Component, type ReactNode } from 'react';
import { Icon } from './Icon';

interface Props {
  /** A new name, for example another workspace, tries again. */
  name: string;
  children: ReactNode;
}

export class Guard extends Component<Props, { fault: string | null }> {
  override state = { fault: null as string | null };

  static getDerivedStateFromError(e: unknown) {
    return { fault: e instanceof Error ? e.message : String(e) };
  }

  override componentDidUpdate(before: Props) {
    if (before.name !== this.props.name && this.state.fault !== null) this.setState({ fault: null });
  }

  override render() {
    if (this.state.fault === null) return this.props.children;
    return (
      <aside className="insp p" aria-label="Fault">
        <section>
          <p className="msg">
            <Icon name="bad" className="t-bad" />
            This panel has a fault: {this.state.fault}
          </p>
          <button type="button" className="quiet" onClick={() => this.setState({ fault: null })}>
            Try again
          </button>
        </section>
      </aside>
    );
  }
}
