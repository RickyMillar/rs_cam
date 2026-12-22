/** The G-code of one file. It draws only the lines that you see, so a program of 200 000 lines opens at once. */

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ExportFile } from '../api/types';
import { classes } from '../lib/format';

const ROW = 18;
const MORE = 12;

function kindOf(line: string): string {
  if (line.startsWith('(WARNING')) return 'g-w';
  if (line.startsWith('(') || line.startsWith(';')) return 'g-c';
  return /^(M\d|G(17|18|19|20|21|28|4|40|49|53|5[4-9]|80|90|91|94)\b|%)/.test(line) ? 'g-m' : 'g-g';
}

export function CodeView({ file, text, line }: { file: ExportFile; text: string; line: number | null }) {
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(400);
  const lines = useMemo(() => text.replace(/\r?\n$/, '').split(/\r?\n/), [text]);
  const widest = useMemo(() => lines.reduce((a, l) => Math.max(a, l.length), 0), [lines]);
  const marks = useMemo(() => new Map(file.findings.map((f) => [f.line, f])), [file]);

  useLayoutEffect(() => {
    const e = box.current;
    if (!e) return;
    const look = new ResizeObserver(() => setHeight(e.clientHeight));
    look.observe(e);
    return () => look.disconnect();
  }, []);
  useEffect(() => {
    box.current?.scrollTo({ top: 0 });
  }, [file.name]);
  useEffect(() => {
    const e = box.current;
    if (e && line !== null) e.scrollTo({ top: Math.max(0, (line - 1) * ROW - e.clientHeight / 2) });
  }, [line, text]);

  const first = Math.max(0, Math.floor(top / ROW) - MORE);
  const last = Math.min(lines.length, Math.ceil((top + height) / ROW) + MORE);
  return (
    <div className="gw">
      <div className="gc" ref={box} tabIndex={0} role="region" aria-label={`G-code of ${file.name}`} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
        <div className="gall" style={{ height: lines.length * ROW, minWidth: `calc(${widest}ch + 80px)` }}>
          {lines.slice(first, last).map((l, i) => {
            const n = first + i + 1;
            const mark = marks.get(n);
            const tone = mark && mark.severity !== 'info' ? (mark.severity === 'error' ? 'x-bad' : 'x-warn') : false;
            return (
              <div key={n} className={classes(kindOf(l), tone, n === line && 'here')} style={{ top: (n - 1) * ROW }} data-tip={mark?.text}>
                <i>{n}</i>
                {l}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
