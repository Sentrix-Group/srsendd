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

// Resident memory of every process of the browser, in bytes.
function browserMemory(root) {
  const out = execFileSync("ps", ["-eo", "pid,ppid,rss"], { encoding: "utf8" });
  const rows = out.trim().split("\n").slice(1).map((l) => l.trim().split(/\s+/).map(Number));
  const mine = new Set([root]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const [pid, ppid] of rows) if (mine.has(ppid) && !mine.has(pid)) (mine.add(pid), (grew = true));
  }
  return rows.filter(([pid]) => mine.has(pid)).reduce((sum, [, , rss]) => sum + rss * 1024, 0);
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
  const browser = await chromium.launch();
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.addInitScript(init);
  const client = await context.newCDPSession(page);
  await client.send("Performance.enable");
  await page.goto(`${origin}/r/#${ticket}`);
  await page.getByText("Path: relay").first().waitFor({ timeout: 120_000 });
  const root = browser.process()?.pid;
  let peakHeap = 0;
  let peakRss = 0;
  const sample = setInterval(async () => {
    try {
      const { metrics } = await client.send("Performance.getMetrics");
      peakHeap = Math.max(peakHeap, metrics.find((m) => m.name === "JSHeapUsedSize")?.value ?? 0);
      if (root) peakRss = Math.max(peakRss, browserMemory(root));
    } catch {}
  }, 250);
  const start = performance.now();
  await page.getByRole("button", { name: /Accept/ }).click();
  await page.getByText("VERIFIED").waitFor({ timeout: 900_000 });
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

await run("chosen folder (stream to disk)", () => {
  delete window.showSaveFilePicker;
  window.showDirectoryPicker = async () => {
    const top = await navigator.storage.getDirectory();
    return top.getDirectoryHandle("picked", { create: true });
  };
});
await run("private storage (worker)", () => {
  delete window.showSaveFilePicker;
  delete window.showDirectoryPicker;
});
server.close();
process.exit(0);
