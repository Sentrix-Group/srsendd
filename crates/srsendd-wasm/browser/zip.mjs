// Checks web/static/zip.js against a real unzipper (Python's zipfile, which
// checks every CRC and reads ZIP64), without a browser.
//
//   node zip.mjs [work folder]
import { spawnSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { createWriteStream, mkdtempSync, rmSync } from "node:fs";
import { once } from "node:events";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { crc32, safeName, zipStream } from "../../../web/static/zip.js";

const work = mkdtempSync(join(tmpdir(), "srsendd-zip-"));
let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) failures++;
};

// A source that is made up as it is read, so that big ones cost no storage and
// no memory: the same bytes every time for the same seed.
function source(seed, size) {
  const block = createHash("sha256").update(seed).digest();
  const piece = Buffer.alloc(1 << 20);
  for (let i = 0; i < piece.length; i += block.length) block.copy(piece, i);
  return () =>
    new ReadableStream({
      at: 0,
      pull(controller) {
        if (this.at >= size) return controller.close();
        const n = Math.min(piece.length, size - this.at);
        // A little change per piece, so that equal pieces do not hide a mix-up.
        const out = Buffer.from(piece.subarray(0, n));
        if (n >= 4) out.writeUInt32LE(this.at / piece.length, 0);
        this.at += n;
        controller.enqueue(new Uint8Array(out));
      },
    });
}

async function write(entries, options, path) {
  const out = createWriteStream(path);
  let peak = 0;
  for await (const part of zipStream(entries, options)) {
    if (!out.write(part)) await once(out, "drain");
    peak = Math.max(peak, process.memoryUsage().rss);
  }
  out.end();
  await once(out, "close");
  return peak;
}

// Reads the zip with Python and prints name, size and sha256 of each entry.
function unzip(path) {
  const script = `
import hashlib, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
bad = z.testzip()
if bad: print("BAD", bad); sys.exit(1)
for i in z.infolist():
    h = hashlib.sha256()
    with z.open(i) as f:
        while True:
            b = f.read(1 << 20)
            if not b: break
            h.update(b)
    print(i.filename, i.file_size, h.hexdigest(), i.compress_type)
`;
  const r = spawnSync("python3", ["-I", "-c", script, path], { encoding: "utf8", maxBuffer: 1 << 28 });
  return { ok: r.status === 0, lines: r.stdout.trim().split("\n").filter(Boolean), err: r.stderr };
}

async function digest(make, size) {
  const hash = createHash("sha256");
  const reader = make().getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    hash.update(value);
  }
  return hash.digest("hex");
}

check(crc32(0, new TextEncoder().encode("123456789")) === 0xcbf43926, "crc32 of the check string");
check(crc32(crc32(0, Uint8Array.of(1, 2, 3)), Uint8Array.of(4, 5)) === crc32(0, Uint8Array.of(1, 2, 3, 4, 5)), "crc32 continues");
for (const bad of ["", "/a", "a/../b", "../a", "a//b", "a\\b", "C:/x", "a/./b", "a\0b"]) {
  let refused = false;
  try {
    safeName(bad);
  } catch {
    refused = true;
  }
  check(refused, `refuses the name ${JSON.stringify(bad)}`);
}

async function round(label, list, options = {}) {
  const path = join(work, `${label.replace(/\W+/g, "-")}.zip`);
  const peak = await write(
    list.map((e) => ({ name: e.name, size: e.size, mtime: 1_700_000_000_000, stream: e.make })),
    options,
    path,
  );
  const { ok, lines, err } = unzip(path);
  if (!ok) return check(false, `${label}: python refused it: ${err}`);
  const want = [];
  for (const e of list) want.push(`${e.name} ${e.size} ${await digest(e.make, e.size)} 0`);
  check(JSON.stringify(lines) === JSON.stringify(want), `${label}: ${list.length} entries, names, sizes, hashes and CRCs match`);
  return peak;
}

const named = (name, size) => ({ name, size, make: size ? source(name, size) : () => new ReadableStream({ start: (c) => c.close() }) });

await round("folders and an empty file", [named("a.txt", 10), named("dir/b.bin", 3_000_000), named("dir/sub/c.bin", 1), named("empty.txt", 0), named("ünï/日本.txt", 99)]);
await round("zip64 forced on small files", [named("x/a.bin", 5_000_000), named("b.bin", 17), named("e", 0)], { zip64At: 64 * 1024 });
await round("zip64 forced for every file", [named("a", 100), named("b", 200)], { zip64At: 1 });
const many = Array.from({ length: 70_000 }, (_, i) => named(`many/${i}.t`, 0));
await round("70000 entries", many);

if (!process.argv.includes("--quick")) {
  // Over 4 GiB in one file, and a second file after it, so that the offset of
  // the second is past 4 GiB too. Memory must stay flat.
  const before = process.memoryUsage().rss;
  const peak = await round("over 4 GiB", [named("huge.bin", 4 * 1024 ** 3 + 12345), named("after.bin", 1000)]);
  check(peak - before < 200 * 1024 ** 2, `memory stayed flat for 4 GiB (grew ${Math.round((peak - before) / 1024 ** 2)} MiB)`);
}

// A file that changes size while it is read is not zipped.
let refused = false;
try {
  for await (const _ of zipStream([{ name: "a", size: 100, mtime: 0, stream: source("a", 50) }]));
} catch {
  refused = true;
}
check(refused, "a file shorter than announced is refused");
refused = false;
try {
  for await (const _ of zipStream([{ name: "a", size: 10, mtime: 0, stream: source("a", 50) }]));
} catch {
  refused = true;
}
check(refused, "a file longer than announced is refused");

rmSync(work, { recursive: true, force: true });
console.log(failures ? `${failures} failed` : "all passed");
process.exit(failures ? 1 : 0);
