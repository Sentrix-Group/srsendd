// How fast and how big: 1 GB from the srsendd program to Chromium through a
// relay of our own, once into a chosen folder (the streaming path of Chrome and
// Edge) and once into private storage through the worker (the path of Firefox
// and Safari). Prints the time, the speed and the peak memory of the browser.
//
//   node perf.mjs <srsendd> <test_relay> <web/dist>
//
// Knobs, all optional (the defaults are what CI runs):
//   SIZE=<bytes>        the size of the file
//   MODE=recv|send|both|cli   who is the browser: receiver (the program sends),
//                       sender (the program receives), both (a page sends to a
//                       page), or nobody (the program to the program)
//   RTT_MS=<ms>         extra round trip time, put in by a delaying proxy that
//                       both ends reach the relay through
//   PROFILE=1           sample the page with the browser's profiler and print
//                       where the time of the receiving page goes
//   ONLY=<word>         run only the storage kinds whose label has the word
//   CHROME=<path>       a Chrome to use instead of the one Playwright installed
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import net from "node:net";
import { createReadStream, mkdtempSync, readFileSync, openSync, closeSync, writeSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { randomBytes, createHash } from "node:crypto";
import { chromium } from "playwright";

const [srsendd, relayBin, dist] = process.argv.slice(2);
const SIZE = Number(process.env.SIZE ?? 1024 ** 3);
const MODE = process.env.MODE ?? "recv";
const RTT = Number(process.env.RTT_MS ?? 0);
const ONLY = process.env.ONLY;
const CHROME = process.env.CHROME;
const launchOptions = CHROME ? { executablePath: CHROME, args: ["--no-sandbox"] } : {};
const kinds = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2" };
const children = [];
process.on("exit", () => children.forEach((c) => c.kill()));

const dir = mkdtempSync(join(tmpdir(), "srsendd-perf-"));
const source = join(dir, "big.bin");
{
  // Random in 64 MiB pieces, so that nothing compresses and nothing is held at once.
  const fd = openSync(source, "w");
  for (let done = 0; done < SIZE; ) {
    const piece = randomBytes(Math.min(64 * 1024 * 1024, SIZE - done));
    writeSync(fd, piece);
    done += piece.length;
  }
  closeSync(fd);
}

const relay = spawn(relayBin, ["3340"], { stdio: ["ignore", "pipe", "inherit"] });
children.push(relay);
await new Promise((resolve) => relay.stdout.on("data", (d) => String(d).includes("up") && resolve()));

// Everything reaches the relay through this, so that a round trip can be made
// longer: each way of each hop waits RTT / 4, which adds up to RTT over a
// whole round trip between the two ends.
const RELAY = RTT ? 3341 : 3340;
if (RTT) {
  const hop = (from, to) => {
    from.on("data", (d) => setTimeout(() => to.writable && to.write(d), RTT / 4));
    from.on("end", () => setTimeout(() => to.end(), RTT / 4));
    from.on("error", () => to.destroy());
  };
  net
    .createServer((a) => {
      const b = net.connect(3340, "127.0.0.1");
      hop(a, b);
      hop(b, a);
    })
    .listen(RELAY, "127.0.0.1");
}
const relayUrl = `http://127.0.0.1:${RELAY}`;

const server = createServer((req, res) => {
  const name = normalize(new URL(req.url, "http://x").pathname).replace(/^\/+/, "");
  const file = name === "" || name.endsWith("/") ? name + "index.html" : name;
  try {
    res.writeHead(200, { "content-type": kinds[extname(file)] ?? "application/octet-stream" });
    let body = readFileSync(join(dist, file));
    if (file.endsWith(".html")) {
      body = String(body)
        .replace("connect-src 'self'", `connect-src 'self' ${relayUrl} ${relayUrl.replace("http", "ws")}`)
        .replace(/(<script type="application\/json" id="relays">).*?(<\/script>)/s, `$1["${relayUrl}/"]$2`);
    }
    res.end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

// Resident memory of every process of the browser, in bytes: all processes
// started from the folder Playwright keeps its browsers in.
function browserMemory() {
  const out = execFileSync("ps", ["-eo", "rss,args"], { encoding: "utf8" });
  return out
    .trim()
    .split("\n")
    .slice(1)
    .filter((line) => line.includes(CHROME ?? "ms-playwright/chromium"))
    .reduce((sum, line) => sum + Number(line.trim().split(/\s+/)[0]) * 1024, 0);
}

const cliEnv = (name) => ({ ...process.env, SRSENDD_DATA_DIR: join(dir, "data-" + name), NO_COLOR: "1" });

function cliSend(name) {
  const sender = spawn(srsendd, ["--relay", relayUrl, "send", source], { env: cliEnv(name), stdio: ["ignore", "pipe", "pipe"] });
  children.push(sender);
  let text = "";
  const ticket = new Promise((resolve, reject) => {
    const look = (d) => {
      text += d;
      const found = text.match(/srs\d+endpoint[a-z0-9]+/);
      if (found) resolve(found[0]);
    };
    sender.stdout.on("data", look);
    sender.stderr.on("data", look);
    sender.on("exit", () => reject(new Error(`no ticket:\n${text}`)));
  });
  return { sender, ticket };
}

async function cliRecv(name, ticket) {
  const out = join(dir, "out-" + name);
  const receiver = spawn(srsendd, ["--relay", relayUrl, "recv", "--yes", "--out", out, ticket], { env: cliEnv(name), stdio: ["ignore", "pipe", "pipe"] });
  children.push(receiver);
  let text = "";
  receiver.stdout.on("data", (d) => (text += d));
  receiver.stderr.on("data", (d) => (text += d));
  const code = await new Promise((resolve) => receiver.on("exit", resolve));
  if (process.env.VERIFY && code === 0) {
    // The bytes that arrived must be the bytes that left.
    const sum = (file) =>
      new Promise((resolve, reject) => {
        const h = createHash("sha256");
        createReadStream(file).on("data", (d) => h.update(d)).on("end", () => resolve(h.digest("hex"))).on("error", reject);
      });
    const [a, b] = await Promise.all([sum(source), sum(join(out, "big.bin"))]);
    console.log(`  sha256 sent ${a}\n  sha256 got  ${b}\n  ${a === b ? "IDENTICAL" : "DIFFERENT"}`);
    if (a !== b) throw new Error("the file that arrived differs");
  }
  rmSync(out, { recursive: true, force: true });
  if (code !== 0 || !text.includes("VERIFIED")) throw new Error(`the program ended with ${code}:\n${text.slice(-800)}`);
}

async function openPage(init) {
  // A profile folder, like a real browser has: storage in a fresh context gets
  // a small quota.
  const context = await chromium.launchPersistentContext(mkdtempSync(join(tmpdir(), "srsendd-perf-profile-")), launchOptions);
  const page = await context.newPage();
  await page.addInitScript(init);
  if (process.env.TIMERS) {
    // How often the engine asks for a timer, and for how long: Chrome rounds
    // short timers up (to 4 ms once they nest), which would slow a paced sender.
    await page.addInitScript(() => {
      const set = window.setTimeout;
      const t = (window.__timers = { calls: 0, under4: 0, zero: 0, total: 0 });
      window.setTimeout = function (f, ms, ...a) {
        t.calls++;
        if (!ms) t.zero++;
        else if (ms < 4) t.under4++;
        t.total += ms || 0;
        return set.call(this, f, ms, ...a);
      };
    });
  }
  if (process.env.COUNT) {
    // How many messages the page writes to the relay, and how big.
    await page.addInitScript(() => {
      const send = WebSocket.prototype.send;
      window.__ws = { sends: 0, bytes: 0, sizes: {} };
      WebSocket.prototype.send = function (d) {
        const n = d.byteLength ?? d.size ?? String(d).length;
        window.__ws.sends++;
        window.__ws.bytes += n;
        const k = n < 64 ? "<64" : n < 256 ? "<256" : n < 1024 ? "<1024" : ">=1024";
        window.__ws.sizes[k] = (window.__ws.sizes[k] ?? 0) + 1;
        return send.call(this, d);
      };
    });
  }
  page.on("console", (m) => /cipher|key exchange/.test(m.text()) && console.log("  page:", m.text()));
  return { context, page };
}

const mb = (n) => (n / 1e6).toFixed(0);
const line = (label, seconds, extra = "") =>
  console.log(`${label}: ${SIZE} bytes in ${seconds.toFixed(1)} s = ${(SIZE / 1e6 / seconds).toFixed(0)} MB/s${extra}`);

// Where the time of a profiled page went: the functions with most self time.
function top(profile) {
  const byId = new Map(profile.nodes.map((n) => [n.id, n]));
  const self = new Map();
  let total = 0;
  profile.samples.forEach((id, i) => {
    const dt = profile.timeDeltas[i] ?? 0;
    total += dt;
    const f = byId.get(id).callFrame;
    const key = f.functionName || "(anonymous)";
    self.set(key, (self.get(key) ?? 0) + dt);
  });
  // The same time, by kind of work.
  const kind = (name) =>
    /aes|gcm|chacha|poly1305|aead|ghash/i.test(name) ? "encryption (ring)"
    : /blake3/i.test(name) ? "BLAKE3"
    : /noq|quic/i.test(name) ? "QUIC (noq)"
    : /^\(idle\)$/.test(name) ? "idle"
    : /^\(program\)$/.test(name) ? "browser itself"
    : /^\(garbage/.test(name) ? "garbage collector"
    : /^(send|setTimeout|clearTimeout|queueMicrotask|wasm-to-js|makeMutClosure)$|^__wbg|^\w*(Promise|Message|Event)/.test(name) ? "calls into the browser"
    : "other wasm and glue";
  const groups = new Map();
  for (const [name, t] of self) groups.set(kind(name), (groups.get(kind(name)) ?? 0) + t);
  for (const [name, t] of [...groups.entries()].sort((a, b) => b[1] - a[1])) console.log(`  = ${((100 * t) / total).toFixed(1).padStart(5)} %  ${name}`);
  // Who calls the busiest browser functions.
  const parent = new Map();
  for (const n of profile.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
  const heavy = new Map();
  profile.samples.forEach((id, i) => heavy.set(id, (heavy.get(id) ?? 0) + (profile.timeDeltas[i] ?? 0)));
  for (const [id, t] of [...heavy.entries()].sort((a, b) => b[1] - a[1]).slice(0, 5)) {
    const chain = [];
    for (let n = id, k = 0; n && k < 5; n = parent.get(n), k++) {
      const f = byId.get(n).callFrame;
      chain.push(`${f.functionName || "(anon)"}@${(f.url || "").split("/").pop()}:${f.lineNumber}`);
    }
    console.log(`  ${((100 * t) / total).toFixed(1).padStart(5)} %  ${chain.join(" < ").slice(0, 300)}`);
  }
  const rows = [...self.entries()].sort((a, b) => b[1] - a[1]).slice(0, 14);
  console.log(`  where the time went (${(total / 1e6).toFixed(1)} s sampled):`);
  for (const [name, t] of rows) console.log(`    ${((100 * t) / total).toFixed(1).padStart(5)} %  ${name.slice(0, 110)}`);
}

async function watch(page, label, start) {
  const report = setInterval(async () => {
    const text = await page.locator("#screen").innerText({ timeout: 2000 }).catch(() => "?");
    console.log(`  ${label} at ${((performance.now() - start) / 1000).toFixed(0)} s: ${JSON.stringify(text.replace(/\s+/g, " ").slice(0, 160))}`);
  }, 10_000);
  return () => clearInterval(report);
}

// The program sends, the page receives.
async function toBrowser(label, init) {
  const { sender, ticket } = cliSend(label);
  const { context, page } = await openPage(init);
  const client = await context.newCDPSession(page);
  await client.send("Performance.enable");
  await page.goto(`${origin}/r/#${await ticket}`);
  await page.getByText("Path: relay").first().waitFor({ timeout: 120_000 });
  console.log("  agreed:", await page.evaluate(() => document.body.dataset.negotiated));
  let peakHeap = 0;
  let peakRss = 0;
  const sample = setInterval(async () => {
    try {
      const { metrics } = await client.send("Performance.getMetrics");
      peakHeap = Math.max(peakHeap, metrics.find((m) => m.name === "JSHeapUsedSize")?.value ?? 0);
      peakRss = Math.max(peakRss, browserMemory());
    } catch {}
  }, 250);
  if (process.env.PROFILE) {
    await client.send("Profiler.enable");
    await client.send("Profiler.setSamplingInterval", { interval: 1000 });
    await client.send("Profiler.start");
  }
  const start = performance.now();
  await page.getByRole("button", { name: /Accept/ }).click();
  const stop = await watch(page, label, start);
  await page.getByText("VERIFIED").waitFor({ timeout: 1_800_000 }).finally(stop);
  const seconds = (performance.now() - start) / 1000;
  clearInterval(sample);
  if (process.env.PROFILE) top((await client.send("Profiler.stop")).profile);
  if (process.env.COUNT) console.log("  page wrote to the relay:", JSON.stringify(await page.evaluate(() => window.__ws)));
  line(label, seconds, `, peak JS heap ${mb(peakHeap)} MB, peak browser memory ${mb(peakRss)} MB`);
  await context.close();
  sender.kill();
}

// The page sends, the program receives.
async function fromBrowser(label, init) {
  const { context, page } = await openPage(init);
  await page.goto(`${origin}/app/`);
  await page.locator("#pick-files").setInputFiles(source);
  await page.getByRole("button", { name: "Make a link" }).click();
  const link = await page.locator("input[readonly]").inputValue({ timeout: 120_000 });
  const start = performance.now();
  const stop = await watch(page, label, start);
  await cliRecv(label, link.split("#")[1]).finally(stop);
  line(label, (performance.now() - start) / 1000);
  await context.close();
}

// One page sends, another receives.
async function betweenBrowsers(label, init) {
  const a = await openPage(init);
  await a.page.goto(`${origin}/app/`);
  await a.page.locator("#pick-files").setInputFiles(source);
  await a.page.getByRole("button", { name: "Make a link" }).click();
  const link = await a.page.locator("input[readonly]").inputValue({ timeout: 120_000 });
  const b = await openPage(init);
  await b.page.goto(link);
  await b.page.getByText("Path: relay").first().waitFor({ timeout: 120_000 });
  const clients = [];
  if (process.env.PROFILE) {
    for (const x of [a, b]) {
      const c = await x.context.newCDPSession(x.page);
      await c.send("Profiler.enable");
      await c.send("Profiler.setSamplingInterval", { interval: 1000 });
      await c.send("Profiler.start");
      clients.push(c);
    }
  }
  const start = performance.now();
  await b.page.getByRole("button", { name: /Accept/ }).click();
  const stop = await watch(b.page, label, start);
  await b.page.getByText("VERIFIED").waitFor({ timeout: 900_000 }).finally(stop);
  if (process.env.TIMERS) for (const x of [a, b]) console.log("  timers:", JSON.stringify(await x.page.evaluate(() => window.__timers)));
  for (const [i, c] of clients.entries()) {
    console.log(i === 0 ? " sending page:" : " receiving page:");
    top((await c.send("Profiler.stop")).profile);
  }
  line(label, (performance.now() - start) / 1000);
  await a.context.close();
  await b.context.close();
}

// The program sends and the program receives.
async function programToProgram(label) {
  const { sender, ticket } = cliSend(label);
  const t = await ticket;
  const start = performance.now();
  await cliRecv(label, t);
  line(label, (performance.now() - start) / 1000);
  sender.kill();
}

// A folder that keeps nothing. The disk of a test machine would be the limit
// here, and the question is how fast the engine and the page can take bytes.
const nothing = () => {
  delete window.showSaveFilePicker;
  const file = {
    async createWritable() {
      return { async write() {}, async close() {}, async abort() {} };
    },
  };
  const folder = {
    async getDirectoryHandle() {
      return folder;
    },
    async getFileHandle(name, options) {
      if (!options?.create) throw Object.assign(new Error("not found"), { name: "NotFoundError" });
      return file;
    },
  };
  window.showDirectoryPicker = async () => folder;
};
const worker = () => {
  delete window.showSaveFilePicker;
  delete window.showDirectoryPicker;
};

const kinds2 = [
  ["chosen folder (bytes thrown away)", nothing],
  ["private storage (worker)", worker],
].filter(([label]) => !ONLY || label.includes(ONLY));
const tag = RTT ? ` +${RTT} ms` : "";
if (MODE === "recv") for (const [label, init] of kinds2) await toBrowser(label + tag, init);
else if (MODE === "send") await fromBrowser("browser to program" + tag, nothing);
else if (MODE === "both") await betweenBrowsers("browser to browser" + tag, nothing);
else if (MODE === "cli") await programToProgram("program to program" + tag);
server.close();
process.exit(0);
