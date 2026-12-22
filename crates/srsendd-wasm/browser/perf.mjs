// How fast and how big: 1 GB from the srsendd program to Chromium through a
// relay of our own, once into a chosen folder (the streaming path of Chrome and
// Edge) and once into private storage through the worker (the path of Firefox
// and Safari). Prints the time, the speed and the peak memory of the browser.
//
//   node perf.mjs <srsendd> <test_relay> <web/dist>
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, readdirSync, writeFileSync, openSync, closeSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { randomBytes } from "node:crypto";
import { chromium } from "playwright";

const [srsendd, relayBin, dist] = process.argv.slice(2);
const SIZE = Number(process.env.SIZE ?? 1024 ** 3);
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

const server = createServer((req, res) => {
  const name = normalize(new URL(req.url, "http://x").pathname).replace(/^\/+/, "");
  const file = name === "" || name.endsWith("/") ? name + "index.html" : name;
  try {
    res.writeHead(200, { "content-type": kinds[extname(file)] ?? "application/octet-stream" });
    let body = readFileSync(join(dist, file));
    if (file.endsWith(".html")) {
      body = String(body).replace("connect-src 'self'", "connect-src 'self' http://127.0.0.1:3340 ws://127.0.0.1:3340");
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
    .filter((line) => line.includes("ms-playwright/chromium"))
    .reduce((sum, line) => sum + Number(line.trim().split(/\s+/)[0]) * 1024, 0);
}

async function run(label, init) {
  const sender = spawn(srsendd, ["--relay", "http://127.0.0.1:3340", "send", source], {
    env: { ...process.env, SRSENDD_DATA_DIR: join(dir, "data-" + label), NO_COLOR: "1" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  children.push(sender);
  let text = "";
  const ticket = await new Promise((resolve, reject) => {
    const look = (d) => {
      text += d;
      const found = text.match(/srs\d+endpoint[a-z0-9]+/);
      if (found) resolve(found[0]);
    };
    sender.stdout.on("data", look);
    sender.stderr.on("data", look);
    sender.on("exit", () => reject(new Error(`no ticket:\n${text}`)));
  });
  // A profile folder, like a real browser has: storage in a fresh context gets
  // a small quota.
  const context = await chromium.launchPersistentContext(mkdtempSync(join(tmpdir(), "srsendd-perf-profile-")));
  const browser = context.browser() ?? { close: () => context.close() };
  const page = await context.newPage();
  await page.addInitScript(init);
  const client = await context.newCDPSession(page);
  await client.send("Performance.enable");
  await page.goto(`${origin}/r/#${ticket}`);
  await page.getByText("Path: relay").first().waitFor({ timeout: 120_000 });
  let peakHeap = 0;
  let peakRss = 0;
  const sample = setInterval(async () => {
    try {
      const { metrics } = await client.send("Performance.getMetrics");
      peakHeap = Math.max(peakHeap, metrics.find((m) => m.name === "JSHeapUsedSize")?.value ?? 0);
      peakRss = Math.max(peakRss, browserMemory());
    } catch {}
  }, 250);
  const start = performance.now();
  await page.getByRole("button", { name: /Accept/ }).click();
  // Say how far it is every 10 seconds, so that a stall shows in the log.
  const report = setInterval(async () => {
    const line = await page.locator("#screen").innerText({ timeout: 2000 }).catch(() => "?");
    console.log(`  ${label} at ${((performance.now() - start) / 1000).toFixed(0)} s: ${JSON.stringify(line.replace(/\s+/g, " ").slice(0, 160))}`);
  }, 10_000);
  await page.getByText("VERIFIED").waitFor({ timeout: 300_000 }).finally(() => clearInterval(report));
  const seconds = (performance.now() - start) / 1000;
  clearInterval(sample);
  const mb = (n) => (n / 1e6).toFixed(0);
  console.log(
    `${label}: ${SIZE} bytes in ${seconds.toFixed(1)} s = ${(SIZE / 1e6 / seconds).toFixed(0)} MB/s, ` +
      `peak JS heap ${mb(peakHeap)} MB, peak browser memory ${mb(peakRss)} MB`,
  );
  await browser.close();
  sender.kill();
}

// A folder that keeps nothing. The disk of a test machine would be the limit
// here, and the question is how fast the engine and the page can take bytes.
await run("chosen folder (bytes thrown away)", () => {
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
});
await run("private storage (worker)", () => {
  delete window.showSaveFilePicker;
  delete window.showDirectoryPicker;
});
server.close();
process.exit(0);
