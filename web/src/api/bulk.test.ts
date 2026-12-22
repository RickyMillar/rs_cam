import { expect, test } from 'vitest';
import { parseBulk } from './bulk';

function answer(head: object, body: ArrayBuffer): ArrayBuffer {
  let text = JSON.stringify(head);
  while (text.length % 4) text += ' ';
  const out = new Uint8Array(8 + text.length + body.byteLength);
  const view = new DataView(out.buffer);
  view.setUint32(0, 0x31435352, true);
  view.setUint32(4, text.length, true);
  out.set(new TextEncoder().encode(text), 8);
  out.set(new Uint8Array(body), 8 + text.length);
  return out.buffer;
}

test('the arrays and the meta come out of the answer', () => {
  const b = parseBulk(answer({ meta: { moves: 3 }, arrays: { p: { type: 'f32', offset: 0, len: 3 } } }, Float32Array.of(1, 2.5, -3).buffer));
  expect(b.meta['moves']).toBe(3);
  expect([...(b.f32('p') ?? [])]).toEqual([1, 2.5, -3]);
  expect(b.u32('p')).toBeNull();
});

test('data with another start is refused', () => {
  expect(() => parseBulk(new ArrayBuffer(16))).toThrow();
});
