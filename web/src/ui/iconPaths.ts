/** The line drawings of the interface, on a 16 by 16 grid. */
export const ICONS = {
  ok:
    '<circle cx="8" cy="8" r="6.2"/><path d="M5.2 8.2l2 2 3.6-4.2"/>',
  warn:
    '<path d="M8 2.2l6.2 11.2H1.8z"/><path d="M8 6.6v3.2M8 11.6v.2"/>',
  bad:
    '<path d="M5.4 1.8h5.2l3.6 3.6v5.2l-3.6 3.6H5.4l-3.6-3.6V5.4z"/><path d="M8 4.8v4M8 11v.2"/>',
  unk:
    '<circle cx="8" cy="8" r="6.2" stroke-dasharray="2.2 2.1"/><path d="M5.6 8h4.8"/>',
  busy:
    '<path d="M8 1.8a6.2 6.2 0 1 1-6.2 6.2"/>',
  eye:
    '<path d="M1.4 8S4 3.8 8 3.8 14.6 8 14.6 8 12 12.2 8 12.2 1.4 8 1.4 8z"/><circle cx="8" cy="8" r="1.9"/>',
  eyeoff:
    '<path d="M1.4 8S4 3.8 8 3.8 14.6 8 14.6 8 12 12.2 8 12.2 1.4 8 1.4 8z"/><path d="M3 13L13 3"/>',
  bolt:
    '<path d="M9 1.8L3.8 9H8l-1 5.2L12.2 7H8z"/>',
  undo:
    '<path d="M5.6 3L2.4 6.2l3.2 3.2"/><path d="M2.6 6.2h6.6a3.9 3.9 0 0 1 0 7.8H6"/>',
  plus:
    '<path d="M8 3v10M3 8h10"/>',
  dots:
    '<path d="M3.4 8h.1M8 8h.1M12.6 8h.1" stroke-width="2.4"/>',
  right:
    '<path d="M6 3.4L10.6 8 6 12.6"/>',
  left:
    '<path d="M10 3.4L5.4 8 10 12.6"/>',
  down:
    '<path d="M3.4 6L8 10.6 12.6 6"/>',
  x:
    '<path d="M4 4l8 8M12 4l-8 8"/>',
  send:
    '<path d="M8 13V3.4M4 7.2l4-4 4 4"/>',
  you:
    '<circle cx="8" cy="5.4" r="2.7"/><path d="M2.8 14c.5-3 2.6-4.4 5.2-4.4s4.7 1.4 5.2 4.4"/>',
  ai:
    '<rect x="2.6" y="4.6" width="10.8" height="8.4" rx="2"/><path d="M8 4.6V2M6 8.2v1.4M10 8.2v1.4"/>',
  check:
    '<path d="M3.2 8.6l3.2 3.2 6.4-7.4"/>',
  menu:
    '<path d="M2.6 4.2h10.8M2.6 8h10.8M2.6 11.8h10.8"/>',
  pin:
    '<path d="M5.6 2h4.8M6.4 2v4L4 9h8L9.6 6V2M8 9v5"/>',
  clock:
    '<circle cx="8" cy="8" r="6.2"/><path d="M8 4.4V8l2.4 1.6"/>',
  cube:
    '<path d="M8 1.8l5.6 3.1v6.2L8 14.2l-5.6-3.1V4.9z"/><path d="M2.4 4.9L8 8l5.6-3.1M8 8v6.2"/>',
  lock:
    '<rect x="3.2" y="7" width="9.6" height="6.8" rx="1.4"/><path d="M5.2 7V4.9a2.8 2.8 0 0 1 5.6 0V7"/>',
  unlock:
    '<rect x="3.2" y="7" width="9.6" height="6.8" rx="1.4"/><path d="M5.2 7V4.9a2.8 2.8 0 0 1 5.4-1"/>',
  play:
    '<path d="M4.4 2.6v10.8L13 8z" fill="currentColor"/>',
  pause:
    '<path d="M5 3v10M11 3v10" stroke-width="2.6"/>',
  prev:
    '<path d="M12 3.4L6 8l6 4.6zM4 3.4v9.2"/>',
  next:
    '<path d="M4 3.4L10 8l-6 4.6zM12 3.4v9.2"/>',
  big:
    '<path d="M9.4 2.6h4v4M13.4 2.6L9 7M6.6 13.4h-4v-4M2.6 13.4L7 9"/>',
  power:
    '<path d="M8 2v5.4M4.6 4.2a5 5 0 1 0 6.8 0"/>',
  stop:
    '<rect x="4" y="4" width="8" height="8" rx="1"/>',
  block:
    '<circle cx="8" cy="8" r="6.2"/><path d="M3.8 3.8l8.4 8.4"/>',
  flag:
    '<path d="M4 14V2.6h7.6L9.8 5.4l1.8 2.8H4"/>',
  wave:
    '<path d="M1.8 9c1.6-6 3-6 4.4 0s2.8 6 4.4 0 2.4-3.4 3.6-3"/>',
  bars:
    '<path d="M3 13.4V9M6.4 13.4V3.6M9.8 13.4V6M13.2 13.4v-3"/>',
  grip:
    '<path d="M5 4.5L1.8 8 5 11.5M11 4.5L14.2 8 11 11.5M2 8h12"/>',
} as const;

export type IconName = keyof typeof ICONS;
