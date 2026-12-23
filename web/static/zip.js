// A ZIP file written as a stream, files stored without compression.
//
// The received files are already in the browser's private storage, so the zip
// only has to copy them once, front to back, with a small buffer: the memory it
// takes does not grow with the transfer. The size of each file is known, but
// not its CRC-32 until it has been read, so each entry is followed by a data
// descriptor and the headers carry the CRC in the central directory at the end.
//
// ZIP64 records are written only where a size, an offset or the number of
// entries needs them, so that small zips open everywhere.
"use strict";

const text = new TextEncoder();
const LIMIT = 0xffffffff;

const TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

// CRC-32 of `bytes`, continuing from `crc` (0 to start).
export function crc32(crc, bytes) {
  let c = ~crc;
  for (let i = 0; i < bytes.length; i++) c = TABLE[(c ^ bytes[i]) & 255] ^ (c >>> 8);
  return ~c >>> 0;
}

// Names come from the sender. The receiver has already refused unsafe ones;
// this is a second wall, since an unzipper would otherwise write there.
export function safeName(name) {
  const parts = name.split("/");
  const bad =
    !name ||
    name.startsWith("/") ||
    name.includes("\\") ||
    name.includes("\0") ||
    parts.some((p) => p === "" || p === "." || p === ".." || /^[a-zA-Z]:/.test(p));
  if (bad) throw new Error(`unsafe name in the zip: ${JSON.stringify(name)}`);
  return name;
}

function dos(ms) {
  const d = new Date(ms > 0 ? ms : Date.now());
  const year = d.getFullYear();
  if (year < 1980) return [(1 << 5) | 1, 0];
  return [((year - 1980) << 9) | ((d.getMonth() + 1) << 5) | d.getDate(), (d.getHours() << 11) | (d.getMinutes() << 5) | (d.getSeconds() >> 1)];
}

function build(size, fill) {
  const bytes = new Uint8Array(size);
  const view = new DataView(bytes.buffer);
  fill(view, bytes);
  return bytes;
}

// entries: [{ name, size, mtime, stream: () => ReadableStream | Promise<...> }]
// Yields the bytes of the zip in order. `zip64At` is only lowered by tests.
export async function* zipStream(entries, { zip64At = LIMIT, onBytes } = {}) {
  let offset = 0;
  const central = [];
  for (const entry of entries) {
    const name = text.encode(safeName(entry.name));
    const big = entry.size >= zip64At;
    const [date, time] = dos(entry.mtime);
    const start = offset;
    const extra = big
      ? build(20, (v) => {
          v.setUint16(0, 1, true);
          v.setUint16(2, 16, true);
          v.setBigUint64(4, BigInt(entry.size), true);
          v.setBigUint64(12, BigInt(entry.size), true);
        })
      : new Uint8Array(0);
    const header = build(30 + name.length + extra.length, (v, b) => {
      v.setUint32(0, 0x04034b50, true);
      v.setUint16(4, big ? 45 : 20, true);
      v.setUint16(6, 0x0808, true); // a data descriptor follows; names are UTF-8
      v.setUint16(8, 0, true); // stored
      v.setUint16(10, time, true);
      v.setUint16(12, date, true);
      v.setUint32(14, 0, true); // the CRC comes after the data
      v.setUint32(18, big ? LIMIT : 0, true);
      v.setUint32(22, big ? LIMIT : 0, true);
      v.setUint16(26, name.length, true);
      v.setUint16(28, extra.length, true);
      b.set(name, 30);
      b.set(extra, 30 + name.length);
    });
    offset += header.length;
    yield header;

    let crc = 0;
    let seen = 0;
    const reader = (await entry.stream()).getReader();
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        seen += value.length;
        if (seen > entry.size) break;
        crc = crc32(crc, value);
        offset += value.length;
        onBytes?.(value.length);
        yield value;
      }
    } finally {
      await reader.cancel().catch(() => {});
    }
    if (seen !== entry.size) throw new Error(`${entry.name} changed while it was being zipped`);

    const descriptor = build(big ? 24 : 16, (v) => {
      v.setUint32(0, 0x08074b50, true);
      v.setUint32(4, crc, true);
      if (big) {
        v.setBigUint64(8, BigInt(entry.size), true);
        v.setBigUint64(16, BigInt(entry.size), true);
      } else {
        v.setUint32(8, entry.size, true);
        v.setUint32(12, entry.size, true);
      }
    });
    offset += descriptor.length;
    yield descriptor;
    central.push({ name, size: entry.size, crc, big, date, time, start });
  }

  const directoryAt = offset;
  for (const c of central) {
    const longOffset = c.start >= zip64At;
    const fields = [];
    if (c.big) fields.push(BigInt(c.size), BigInt(c.size));
    if (longOffset) fields.push(BigInt(c.start));
    const extra = fields.length
      ? build(4 + 8 * fields.length, (v) => {
          v.setUint16(0, 1, true);
          v.setUint16(2, 8 * fields.length, true);
          fields.forEach((f, i) => v.setBigUint64(4 + 8 * i, f, true));
        })
      : new Uint8Array(0);
    const entry = build(46 + c.name.length + extra.length, (v, b) => {
      v.setUint32(0, 0x02014b50, true);
      v.setUint16(4, 45, true);
      v.setUint16(6, c.big || longOffset ? 45 : 20, true);
      v.setUint16(8, 0x0808, true);
      v.setUint16(10, 0, true);
      v.setUint16(12, c.time, true);
      v.setUint16(14, c.date, true);
      v.setUint32(16, c.crc, true);
      v.setUint32(20, c.big ? LIMIT : c.size, true);
      v.setUint32(24, c.big ? LIMIT : c.size, true);
      v.setUint16(28, c.name.length, true);
      v.setUint16(30, extra.length, true);
      v.setUint32(42, longOffset ? LIMIT : c.start, true);
      b.set(c.name, 46);
      b.set(extra, 46 + c.name.length);
    });
    offset += entry.length;
    yield entry;
  }
  const directorySize = offset - directoryAt;

  const count = central.length;
  const wide = count >= 0xffff || directoryAt >= zip64At || directorySize >= zip64At;
  if (wide) {
    const end64 = offset;
    const record = build(56, (v) => {
      v.setUint32(0, 0x06064b50, true);
      v.setBigUint64(4, 44n, true);
      v.setUint16(12, 45, true);
      v.setUint16(14, 45, true);
      v.setBigUint64(24, BigInt(count), true);
      v.setBigUint64(32, BigInt(count), true);
      v.setBigUint64(40, BigInt(directorySize), true);
      v.setBigUint64(48, BigInt(directoryAt), true);
    });
    const locator = build(20, (v) => {
      v.setUint32(0, 0x07064b50, true);
      v.setBigUint64(8, BigInt(end64), true);
      v.setUint32(16, 1, true);
    });
    offset += record.length + locator.length;
    yield record;
    yield locator;
  }
  yield build(22, (v) => {
    v.setUint32(0, 0x06054b50, true);
    v.setUint16(8, wide ? 0xffff : count, true);
    v.setUint16(10, wide ? 0xffff : count, true);
    v.setUint32(12, wide ? LIMIT : directorySize, true);
    v.setUint32(16, wide ? LIMIT : directoryAt, true);
  });
}
