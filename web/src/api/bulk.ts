/** The reader of `application/x-rscam`: one JSON header, then arrays of numbers. */

const MAGIC = 0x31435352;

type ArrayType = 'f32' | 'u32' | 'u8';
export type BulkArray = Float32Array | Uint32Array | Uint8Array;

interface Header {
  meta?: Record<string, unknown>;
  arrays: Record<string, { type: ArrayType; offset: number; len: number }>;
}

export class Bulk {
  readonly meta: Record<string, unknown>;
  readonly bytes: number;
  private readonly arrays: Map<string, BulkArray>;

  constructor(meta: Record<string, unknown>, arrays: Map<string, BulkArray>, bytes = 0) {
    this.meta = meta;
    this.bytes = bytes;
    this.arrays = arrays;
  }

  has(name: string): boolean {
    return this.arrays.has(name);
  }

  f32(name: string): Float32Array<ArrayBuffer> | null {
    const a = this.arrays.get(name);
    return a instanceof Float32Array ? (a as Float32Array<ArrayBuffer>) : null;
  }

  u32(name: string): Uint32Array<ArrayBuffer> | null {
    const a = this.arrays.get(name);
    return a instanceof Uint32Array ? (a as Uint32Array<ArrayBuffer>) : null;
  }

  u8(name: string): Uint8Array<ArrayBuffer> | null {
    const a = this.arrays.get(name);
    return a instanceof Uint8Array ? (a as Uint8Array<ArrayBuffer>) : null;
  }
}

export function parseBulk(buffer: ArrayBuffer): Bulk {
  const view = new DataView(buffer);
  if (buffer.byteLength < 8 || view.getUint32(0, true) !== MAGIC) {
    throw new Error('The bulk data has a wrong start.');
  }
  const length = view.getUint32(4, true);
  const text = new TextDecoder().decode(new Uint8Array(buffer, 8, length));
  const header = JSON.parse(text) as Header;
  const base = 8 + length;
  const arrays = new Map<string, BulkArray>();
  for (const [name, a] of Object.entries(header.arrays)) {
    const at = base + a.offset;
    if (a.type === 'f32') arrays.set(name, new Float32Array(buffer, at, a.len));
    else if (a.type === 'u32') arrays.set(name, new Uint32Array(buffer, at, a.len));
    else arrays.set(name, new Uint8Array(buffer, at, a.len));
  }
  return new Bulk(header.meta ?? {}, arrays, buffer.byteLength);
}
