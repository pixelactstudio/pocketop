// A QR code for a text, such as a link that a phone scans from the screen: the bytes of its UTF-8 in
// the lowest error correction, L, which holds the most. A screen gets no scratches. After ISO/IEC 18004.

/** Of each version from 1 to 40, for level L: error correction codewords of a block, and blocks. */
const ECC = [
  7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30,
  30, 30, 30, 30, 30, 30, 30, 30, 30,
];
const BLOCKS = [
  1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21,
  22, 24, 25,
];

const MASKS: ((x: number, y: number) => boolean)[] = [
  (x, y) => (x + y) % 2 === 0,
  (_, y) => y % 2 === 0,
  (x) => x % 3 === 0,
  (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
  (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
  (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

/** Modules that carry data and error correction, in bits. */
function room(version: number): number {
  let modules = (16 * version + 128) * version + 64;
  if (version >= 2) {
    const aligned = Math.floor(version / 7) + 2;
    modules -= (25 * aligned - 10) * aligned - 55;
    if (version >= 7) modules -= 36;
  }
  return modules;
}

const dataBytes = (version: number) => Math.floor(room(version) / 8) - ECC[version - 1]! * BLOCKS[version - 1]!;

/** Product of two numbers in GF(256) with the polynomial of QR codes. */
function multiply(x: number, y: number): number {
  let product = 0;
  for (let i = 7; i >= 0; i--) {
    product = (product << 1) ^ ((product >>> 7) * 0x11d);
    product ^= ((y >>> i) & 1) * x;
  }
  return product;
}

/** Reed-Solomon: the error correction codewords of a block, `length` of them. */
function correction(data: number[], length: number): number[] {
  const divisor: number[] = Array(length).fill(0);
  divisor[length - 1] = 1;
  let root = 1;
  for (let i = 0; i < length; i++) {
    for (let j = 0; j < length; j++) divisor[j] = multiply(divisor[j]!, root) ^ (divisor[j + 1] ?? 0);
    root = multiply(root, 2);
  }
  const rest: number[] = Array(length).fill(0);
  for (const byte of data) {
    const factor = byte ^ rest.shift()!;
    rest.push(0);
    for (let i = 0; i < length; i++) rest[i]! ^= multiply(divisor[i]!, factor);
  }
  return rest;
}

/** The bytes of the symbol: the data, cut into blocks, with their correction, one byte of each in turn. */
function codewords(bytes: Uint8Array, version: number): number[] {
  const capacity = dataBytes(version);
  const bits: number[] = [];
  const put = (value: number, length: number) => {
    for (let i = length - 1; i >= 0; i--) bits.push((value >>> i) & 1);
  };
  put(0b0100, 4); // Bytes.
  put(bytes.length, version < 10 ? 8 : 16);
  for (const byte of bytes) put(byte, 8);
  put(0, Math.min(4, capacity * 8 - bits.length));
  put(0, (8 - (bits.length % 8)) % 8);
  const data: number[] = [];
  for (let i = 0; i < bits.length; i += 8) data.push(bits.slice(i, i + 8).reduce((byte, bit) => (byte << 1) | bit, 0));
  for (let pad = 0xec; data.length < capacity; pad ^= 0xec ^ 0x11) data.push(pad);

  const count = BLOCKS[version - 1]!;
  const total = Math.floor(room(version) / 8);
  // The first blocks have one byte of data less than the others.
  const short = count - (total % count);
  const shortData = Math.floor(total / count) - ECC[version - 1]!;
  let at = 0;
  const blocks = Array.from({ length: count }, (_, i) => {
    const block = data.slice(at, (at += shortData + (i < short ? 0 : 1)));
    return { block, check: correction(block, ECC[version - 1]!) };
  });
  const out: number[] = [];
  for (let i = 0; i <= shortData; i++) for (const { block } of blocks) if (i < block.length) out.push(block[i]!);
  for (let i = 0; i < ECC[version - 1]!; i++) for (const { check } of blocks) out.push(check[i]!);
  return out;
}

/** The middles of the alignment patterns, along one side. */
function alignments(version: number, size: number): number[] {
  if (version === 1) return [];
  const count = Math.floor(version / 7) + 2;
  const step = version === 32 ? 26 : Math.ceil((version * 4 + 4) / (count * 2 - 2)) * 2;
  return [6, ...Array.from({ length: count - 1 }, (_, i) => size - 7 - (count - 2 - i) * step)];
}

/** How hard a symbol is to read, after the four rules of the standard. The lowest of the masks wins. */
function penalty(rows: boolean[][]): number {
  const size = rows.length;
  const lines = [...rows, ...rows.map((_, x) => rows.map((row) => row[x]!))].map((line) => line.map(Number).join(''));
  let score = 0;
  for (const line of lines) {
    // Long runs, and what looks like a finder pattern, also one that the quiet zone completes.
    for (const run of line.match(/0{5,}|1{5,}/g) ?? []) score += run.length - 2;
    score += 40 * (`0000${line}0000`.match(/(?=00001011101|10111010000)/g)?.length ?? 0);
  }
  let dark = 0;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const here = rows[y]![x];
      if (here) dark++;
      if (x && y && here === rows[y]![x - 1] && here === rows[y - 1]![x] && here === rows[y - 1]![x - 1]) score += 3;
    }
  }
  return score + 10 * Math.floor(Math.abs((dark * 20) / (size * size) - 10));
}

/**
 * The modules of the QR code, row by row, true where dark, without the light margin of four modules
 * that it needs around it. Null when the text is longer than a code holds: 2953 bytes.
 */
export function qr(text: string): boolean[][] | null {
  const bytes = new TextEncoder().encode(text);
  let version = 1;
  while (version <= 40 && 4 + (version < 10 ? 8 : 16) + bytes.length * 8 > dataBytes(version) * 8) version++;
  if (version > 40) return null;

  const size = version * 4 + 17;
  const rows: boolean[][] = Array.from({ length: size }, () => Array(size).fill(false));
  /** What is not data, so it is neither filled nor masked. */
  const fixed = rows.map((row) => row.slice());
  const set = (x: number, y: number, dark: boolean) => {
    rows[y]![x] = dark;
    fixed[y]![x] = true;
  };
  /** Rings around a middle, `reach` out to each side. */
  const rings = (cx: number, cy: number, reach: number, isDark: (ring: number) => boolean) => {
    for (let dy = -reach; dy <= reach; dy++) {
      for (let dx = -reach; dx <= reach; dx++) {
        const [x, y] = [cx + dx, cy + dy];
        if (x >= 0 && x < size && y >= 0 && y < size) set(x, y, isDark(Math.max(Math.abs(dx), Math.abs(dy))));
      }
    }
  };
  /** Which mask, written twice beside the finder patterns. The two bits for level L are 01. */
  const format = (mask: number) => {
    const data = (1 << 3) | mask;
    let rest = data;
    for (let i = 0; i < 10; i++) rest = (rest << 1) ^ ((rest >>> 9) * 0x537);
    const bits = ((data << 10) | rest) ^ 0x5412;
    const bit = (i: number) => ((bits >>> i) & 1) === 1;
    for (let i = 0; i < 6; i++) set(8, i, bit(i));
    set(8, 7, bit(6));
    set(8, 8, bit(7));
    set(7, 8, bit(8));
    for (let i = 9; i < 15; i++) set(14 - i, 8, bit(i));
    for (let i = 0; i < 8; i++) set(size - 1 - i, 8, bit(i));
    for (let i = 8; i < 15; i++) set(8, size - 15 + i, bit(i));
    set(8, size - 8, true);
  };

  for (let i = 0; i < size; i++) {
    set(6, i, i % 2 === 0);
    set(i, 6, i % 2 === 0);
  }
  // The three finder patterns, with the light line around each.
  for (const [x, y] of [[3, 3], [size - 4, 3], [3, size - 4]] as const) rings(x, y, 4, (ring) => ring !== 2 && ring !== 4);
  const middles = alignments(version, size);
  const last = middles.length - 1;
  middles.forEach((y, row) =>
    middles.forEach((x, column) => {
      // Not where the finder patterns are.
      if ((row === 0 && (column === 0 || column === last)) || (row === last && column === 0)) return;
      rings(x, y, 2, (ring) => ring !== 1);
    }),
  );
  format(0); // Keeps the place, the mask is chosen later.
  if (version >= 7) {
    let rest = version;
    for (let i = 0; i < 12; i++) rest = (rest << 1) ^ ((rest >>> 11) * 0x1f25);
    const bits = (version << 12) | rest;
    for (let i = 0; i < 18; i++) {
      const dark = ((bits >>> i) & 1) === 1;
      const [a, b] = [size - 11 + (i % 3), Math.floor(i / 3)];
      set(a, b, dark);
      set(b, a, dark);
    }
  }

  // Up and down in columns of two, from the right, around what is fixed.
  const data = codewords(bytes, version);
  let at = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    const isUpward = ((right + 1) & 2) === 0;
    for (let step = 0; step < size; step++) {
      const y = isUpward ? size - 1 - step : step;
      for (const x of [right, right - 1]) {
        if (fixed[y]![x] || at >= data.length * 8) continue;
        rows[y]![x] = ((data[at >>> 3]! >>> (7 - (at & 7))) & 1) === 1;
        at++;
      }
    }
  }

  const masked = (mask: number) => {
    format(mask);
    return rows.map((row, y) => row.map((dark, x) => (fixed[y]![x] ? dark : dark !== MASKS[mask]!(x, y))));
  };
  let best = masked(0);
  let lowest = penalty(best);
  for (let mask = 1; mask < MASKS.length; mask++) {
    const symbol = masked(mask);
    const score = penalty(symbol);
    if (score < lowest) [best, lowest] = [symbol, score];
  }
  return best;
}
