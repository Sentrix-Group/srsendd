// Sends a file from the srsendd program to a Chromium tab running the browser
// receiver, through a relay of our own, and checks what arrived.
//
//   node run.mjs <srsendd> <test_relay> <pkg directory>
import { spawn } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { chromium } from "playwright";

const [srsendd, relayBin, pkg] = process.argv.slice(2);
const here = new URL(".", import.meta.url).pathname;
const kinds = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const children = [];
const cleanup = () => children.forEach((c) => c.kill());
process.on("exit", cleanup);

const dir = mkdtempSync(join(tmpdir(), "srsendd-browser-"));
// Three chunks and a bit, so that the chunk loop runs more than once.
const sizes = [9 * 1024 * 1024 + 123, 0, 17];
const files = sizes.map((size, i) => {
  const data = randomBytes(size);
  const path = join(dir, `file${i}.bin`);
  writeFileSync(path, data);
  return { path, size, sha256: createHash("sha256").update(data).digest("hex") };
});

const relay = spawn(relayBin, ["3340"], { stdio: ["ignore", "pipe", "inherit"] });
children.push(relay);
await new Promise((resolve) => relay.stdout.on("data", (d) => String(d).includes("up") && resolve()));
const relayUrl = "http://127.0.0.1:3340";

const sender = spawn(srsendd, ["--relay", relayUrl, "send", ...files.map((f) => f.path)], {
  env: { ...process.env, SRSENDD_DATA_DIR: join(dir, "data"), NO_COLOR: "1" },
  stdio: ["ignore", "pipe", "pipe"],
});
children.push(sender);
let senderOutput = "";
const ticket = await new Promise((resolve, reject) => {
  const look = (d) => {
    senderOutput += d;
    const found = senderOutput.match(/srs\d+endpoint[a-z0-9]+/);
    if (found) resolve(found[0]);
  };
  sender.stdout.on("data", look);
  sender.stderr.on("data", look);
  sender.on("exit", () => reject(new Error(`the sender ended without a ticket:\n${senderOutput}`)));
});

const server = createServer((req, res) => {
  const name = normalize(new URL(req.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
  const root = name.startsWith("pkg/") ? join(pkg, "..") : here;
  try {
    res.writeHead(200, { "content-type": kinds[extname(name)] ?? "application/octet-stream" });
    res.end(readFileSync(join(root, name)));
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

const browser = await chromium.launch();
const page = await browser.newPage();
page.on("console", (m) => console.log("page:", m.text()));
page.on("pageerror", (e) => console.log("page error:", e.message));
await page.goto(`http://127.0.0.1:${port}/index.html#ticket=${ticket}`);
await page.waitForFunction(() => window.__result, null, { timeout: 120_000 });
const result = await page.evaluate(() => window.__result);
await browser.close();
server.close();

if (!result.ok) {
  console.error("receiving failed:", result.error, "\nsender said:\n" + senderOutput);
  process.exit(1);
}
const byPath = new Map(result.files.map((f) => [f.path, f]));
let bad = 0;
for (const file of files) {
  const got = byPath.get(file.path.split("/").pop()) ?? [...byPath.values()].find((f) => f.path.endsWith(file.path.split("/").pop()));
  const ok = got && got.size === file.size && got.sha256 === file.sha256 && got.verified;
  console.log(`${ok ? "ok  " : "FAIL"} ${file.path.split("/").pop()} ${file.size} bytes`);
  if (!ok) bad++;
}
console.log(`${result.bytes} bytes in ${result.seconds.toFixed(2)} s through the relay`);
process.exit(bad ? 1 : 0);
