// Drives the real receive page of the generated site in Chromium, Firefox and
// WebKit against the srsendd program, through a relay of our own.
//
//   node ui.mjs <srsendd> <test_relay> <web/dist>
//
// The page keeps its policy. Only the local relay is added to connect-src,
// because it is not one of ours.
import { spawn } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { createServer } from "node:http";
import net from "node:net";
import { closeSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, statSync, truncateSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { chromium, firefox, webkit } from "playwright";

const [srsendd, relayBin, dist] = process.argv.slice(2);
const kinds = {
  ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm",
  ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2",
};
const children = [];
process.on("exit", () => children.forEach((c) => c.kill()));

const dir = mkdtempSync(join(tmpdir(), "srsendd-ui-"));
const sha = (data) => createHash("sha256").update(data).digest("hex");
const make = (name, size) => {
  const data = randomBytes(size);
  const path = join(dir, name);
  writeFileSync(path, data);
  return { path, name, size, sha: sha(data) };
};
const files = [make("big.bin", 9 * 1024 * 1024 + 123), make("empty.txt", 0), make("small.bin", 17)];

const relay = spawn(relayBin, ["3340"], { stdio: ["ignore", "pipe", "inherit"] });
children.push(relay);
await new Promise((resolve) => relay.stdout.on("data", (d) => String(d).includes("up") && resolve()));

// A second way to the same relay, for the tests that cut or stall the
// connection: `cut()` drops everyone and lets nobody in until `open()`,
// `stall()` holds the bytes back until `go()`. `after(n, f)` calls `f` once
// when n bytes have gone from the relay towards the two ends.
const gate = { sockets: new Set(), closed: false, stalled: false, down: 0, limit: Infinity, then: null };
gate.after = (bytes, then) => Object.assign(gate, { down: 0, limit: bytes, then });
gate.cut = () => {
  gate.closed = true;
  for (const s of gate.sockets) s.destroy();
};
gate.open = () => (gate.closed = false);
gate.stall = () => {
  gate.stalled = true;
  for (const s of gate.sockets) s.pause();
};
gate.go = () => {
  gate.stalled = false;
  for (const s of gate.sockets) s.resume();
};
net
  .createServer((a) => {
    if (gate.closed) return a.destroy();
    const b = net.connect(3340, "127.0.0.1");
    for (const [from, to] of [[a, b], [b, a]]) {
      gate.sockets.add(from);
      if (gate.stalled) from.pause();
      from.on("error", () => {});
      from.on("close", () => {
        gate.sockets.delete(from);
        to.destroy();
      });
      from.on("data", (d) => {
        to.write(d);
        if (from === b && (gate.down += d.length) >= gate.limit) {
          gate.limit = Infinity;
          gate.then();
        }
      });
    }
  })
  .listen(3341, "127.0.0.1");

let senders = 0;
const sender = (list) => startSender(list.map((f) => f.path));

async function startSender(args, relayPort = 3340, stdin = "ignore") {
  const n = ++senders;
  const child = spawn(srsendd, ["--relay", `http://127.0.0.1:${relayPort}`, "send", ...args], {
    env: { ...process.env, SRSENDD_DATA_DIR: join(dir, `data${n}`), NO_COLOR: "1" },
    stdio: [stdin, "pipe", "pipe"],
  });
  children.push(child);
  let output = "";
  const ticket = await new Promise((resolve, reject) => {
    const look = (d) => {
      output += d;
      const found = output.match(/srs\d+endpoint[a-z0-9]+/);
      if (found) resolve(found[0]);
    };
    child.stdout.on("data", look);
    child.stderr.on("data", look);
    child.on("exit", () => reject(new Error(`no ticket:\n${output}`)));
  });
  return { ticket, child, output: () => output };
}

const server = createServer((req, res) => {
  const name = normalize(new URL(req.url, "http://x").pathname).replace(/^\/+/, "");
  const file = name === "" || name.endsWith("/") ? name + "index.html" : name;
  try {
    res.writeHead(200, { "content-type": kinds[extname(file)] ?? "application/octet-stream" });
    let body = readFileSync(join(dist, file));
    // Rewritten here, not in the browser: the browser would treat a page it
    // got from a script as public and block it from reaching a local relay.
    if (file.endsWith(".html")) {
      body = String(body)
        .replace("connect-src 'self'", "connect-src 'self' http://127.0.0.1:3340 ws://127.0.0.1:3340 http://127.0.0.1:3341 ws://127.0.0.1:3341")
        .replace(/(<script type="application\/json" id="relays">).*?(<\/script>)/s, '$1["http://127.0.0.1:3340/"]$2');
    }
    res.end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

let failures = 0;
const fail = (where, message) => {
  failures++;
  console.log(`FAIL ${where}: ${message}`);
};

let lastPage = null;

// WebKit keeps private storage out of a fresh context, so it gets a profile
// folder like a real Safari would have.
async function open(type, init, options = {}) {
  const context =
    type === webkit
      ? await webkit.launchPersistentContext(mkdtempSync(join(tmpdir(), "srsendd-profile-")), { acceptDownloads: true, ...options })
      : await (await type.launch(process.env.CHROME && type === chromium ? { executablePath: process.env.CHROME, args: ["--no-sandbox"] } : {})).newContext({ acceptDownloads: true, ...options });
  const page = await context.newPage();
  lastPage = page;
  const problems = [];
  page.on("console", (m) => {
    if (/content security policy|violates|refused to/i.test(m.text())) problems.push(m.text());
    if (m.type() === "error") console.log("  console error:", m.text());
  });
  page.on("pageerror", (e) => console.log("  page error:", e.message));
  if (init) await page.addInitScript(init);
  return { context, page, problems };
}

// What the program and a browser call themselves to the other side.
const computer = { win32: "Windows computer", darwin: "Mac", linux: "Linux computer" }[process.platform] ?? "Computer";
const browserName = /(Chrome|Firefox|Safari) on (Linux|Mac|Windows)/;

const noPickers = () => {
  delete window.showSaveFilePicker;
  delete window.showDirectoryPicker;
};
// A folder picker that answers with a folder of the browser's private storage.
const fakeDirectoryPicker = () => {
  delete window.showSaveFilePicker;
  window.showDirectoryPicker = async () => {
    const top = await navigator.storage.getDirectory();
    return top.getDirectoryHandle("picked", { create: true });
  };
};

// What the two ends agreed for encryption must be the hybrid post-quantum key
// exchange and, when the page is the TLS client (it receives), ChaCha20: the
// browser has no AES hardware, and in software AES is several times slower.
async function checkAgreed(page, where, client) {
  const agreed = await page.evaluate(() => document.body.dataset.negotiated ?? "");
  if (!agreed.includes("X25519MLKEM768")) fail(where, `no X25519MLKEM768 in "${agreed}"`);
  else if (client && !agreed.includes("TLS13_CHACHA20_POLY1305_SHA256")) fail(where, `no ChaCha20 in "${agreed}"`);
  else console.log(`ok   ${where}: ${agreed}`);
}

async function receiveThroughStorage(type, label) {
  const where = `${label} private storage`;
    try {
    const s = await sender(files);
    const { context, page, problems } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    if (/srs\d/.test(page.url())) fail(where, `the ticket is still in the address bar: ${page.url()}`);
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
    await checkAgreed(page, `${where} encryption`, true);
    // The page says what the program calls itself, before the person accepts.
    await page.getByText(`From ${computer}`).waitFor({ timeout: 10_000 });
    await page.getByRole("button", { name: /Accept/ }).click();
    await page.getByText("VERIFIED").waitFor({ timeout: 120_000 });
    const links = page.locator("a.download");
    if ((await links.count()) !== files.length) fail(where, `expected ${files.length} downloads`);
    for (const file of files) {
      const link = page.locator("a.download", { hasText: file.name });
      const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
      const path = await download.path();
      const got = readFileSync(path);
      if (got.length !== file.size || sha(got) !== file.sha) fail(where, `${file.name} differs`);
      else console.log(`ok   ${where}: ${file.name} ${file.size} bytes`);
    }
    await page.getByRole("button", { name: /Delete from this browser/ }).click();
    await page.getByText("Deleted.").waitFor();
    const left = await page.evaluate(async () => {
      const top = await navigator.storage.getDirectory();
      const names = [];
      for await (const [name] of top.entries()) names.push(name);
      const root = names.includes("srsendd-receive") ? await top.getDirectoryHandle("srsendd-receive") : null;
      const inside = [];
      if (root) for await (const [name] of root.entries()) inside.push(name);
      return inside;
    });
    if (left.length) fail(where, `storage not emptied: ${left}`);
    if (problems.length) fail(where, `policy problems: ${problems.join(" | ")}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// The language script runs before app.js reads the ticket in the hash: a link with a ticket
// opened by an Indonesian browser lands on /id/r/ with the ticket intact and the
// transfer works; and switching the language in the middle asks first, then starts
// the same transfer again in the other language.
async function receiveAcrossLanguages(type, label) {
  const where = `${label} language switch`;
  let held = null;
  try {
    // 1. An Indonesian browser: /r/#ticket becomes /id/r/ and the file arrives.
    const s = await sender([files[2]]);
    const { context, page } = await open(type, noPickers, { locale: "id-ID" });
    held = context;
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.waitForURL(/\/id\/r\/$/, { timeout: 30_000 });
    if (/srs\d/.test(page.url())) fail(where, `the ticket is in the address bar: ${page.url()}`);
    await page.getByText("Jalur: relay").first().waitFor({ timeout: 60_000 });
    await page.getByRole("button", { name: /^Y\s*Terima$/ }).click();
    await page.getByText("VERIFIED").waitFor({ timeout: 120_000 });
    console.log(`ok   ${where}: id-ID opened /r/#ticket as /id/r/ and the transfer worked`);
    await context.close();
    await context.browser()?.close();

    // 2. Switch in the middle (at the offer): a question first, then the same ticket again.
    const t = await sender([files[2]]);
    const second = await open(type, noPickers, { locale: "en-US" });
    held = second.context;
    const p = second.page;
    await p.goto(`${origin}/r/#${t.ticket}`);
    await p.getByRole("button", { name: /Accept/ }).waitFor({ timeout: 60_000 });
    let asked = 0;
    p.once("dialog", (d) => { asked++; d.dismiss(); });
    // The link is in the language menu: open it as a person does.
    await p.locator(".lang-menu summary").click();
    await p.locator("a[data-lang]").click();
    if (asked !== 1 || new URL(p.url()).pathname !== "/r/") fail(where, `no question, or it moved after "cancel" (${p.url()})`);
    const stored = await p.evaluate(() => localStorage.getItem("lang"));
    if (stored) fail(where, `a cancelled click was saved as a choice: ${stored}`);
    p.once("dialog", (d) => { asked++; d.accept(); });
    if (!(await p.locator("a[data-lang]").isVisible())) await p.locator(".lang-menu summary").click();
    await p.locator("a[data-lang]").click();
    await p.waitForURL(/\/id\/r\/$/, { timeout: 30_000 });
    await p.getByRole("button", { name: /^Y\s*Terima$/ }).waitFor({ timeout: 60_000 });
    await p.getByRole("button", { name: /^Y\s*Terima$/ }).click();
    await p.getByText("VERIFIED").waitFor({ timeout: 120_000 });
    console.log(`ok   ${where}: switching in the middle asks, keeps the ticket and the transfer completes`);
    await second.context.close();
    await second.context.browser()?.close();
    held = null;
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

async function receiveIntoFolder(type, label) {
  const where = `${label} chosen folder`;
    try {
    const s = await sender(files);
    const { context, page, problems } = await open(type, fakeDirectoryPicker);
    await page.goto(`${origin}/app/`);
    await page.getByRole("button", { name: "Receive files" }).click();
    await page.getByLabel("Ticket or link").fill(`${origin}/r/#${s.ticket}`);
    await page.getByRole("button", { name: "Connect" }).click();
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
    await page.getByRole("button", { name: /Accept/ }).click();
    await page.getByText("VERIFIED").waitFor({ timeout: 120_000 });
    const got = await page.evaluate(async () => {
      const top = await navigator.storage.getDirectory();
      const dir = await top.getDirectoryHandle("picked");
      const out = {};
      for await (const [name, handle] of dir.entries()) {
        const bytes = new Uint8Array(await (await handle.getFile()).arrayBuffer());
        const hash = await crypto.subtle.digest("SHA-256", bytes);
        out[name] = [bytes.length, [...new Uint8Array(hash)].map((b) => b.toString(16).padStart(2, "0")).join("")];
      }
      return out;
    });
    for (const file of files) {
      const entry = got[file.name];
      if (!entry || entry[0] !== file.size || entry[1] !== file.sha) fail(where, `${file.name} differs`);
      else console.log(`ok   ${where}: ${file.name} ${file.size} bytes`);
    }
    if (problems.length) fail(where, `policy problems: ${problems.join(" | ")}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// A folder with many files in folders, an empty file and one big file, as the
// program sends them. "Download all" gives one zip that keeps the folders, and
// every file in it is what was sent. The single downloads are still there.
const tree = join(dir, "tree");
const treeFiles = [];
{
  mkdirSync(tree);
  for (let d = 0; d < 6; d++) {
    for (let f = 0; f < 25; f++) {
      const sub = join("tree", `dir${d}`, d % 2 ? "inner" : "");
      mkdirSync(join(dir, sub), { recursive: true });
      const name = join(sub, `file${f}.txt`);
      const data = Buffer.from(`file ${d}/${f} ${"x".repeat(f * 37)}`);
      writeFileSync(join(dir, name), data);
      treeFiles.push({ name: name.split("\\").join("/"), size: data.length, sha: sha(data) });
    }
  }
  writeFileSync(join(tree, "empty.txt"), "");
  treeFiles.push({ name: "tree/empty.txt", size: 0, sha: sha(Buffer.alloc(0)) });
  const big = randomBytes(96 * 1024 * 1024 + 7);
  writeFileSync(join(tree, "big.bin"), big);
  treeFiles.push({ name: "tree/big.bin", size: big.length, sha: sha(big) });
}

function readZip(path) {
  const script = `
import hashlib, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
bad = z.testzip()
if bad: print("BAD", bad); sys.exit(1)
for i in z.infolist():
    print(i.filename, i.file_size, hashlib.sha256(z.read(i)).hexdigest(), i.compress_type)
`;
  const r = spawnSync("python3", ["-I", "-c", script, path], { encoding: "utf8", maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(`the zip does not open: ${r.stderr}${r.stdout}`);
  return r.stdout.trim().split("\n").map((l) => {
    const [name, size, hash, method] = l.split(" ");
    return { name, size: Number(size), sha: hash, method: Number(method) };
  });
}

async function downloadAll(type, label) {
  const where = `${label} download all as one zip`;
  try {
    const s = await startSender([tree]);
    const { context, page, problems } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByRole("button", { name: /Accept/ }).click();
    await page.getByText("VERIFIED").waitFor({ timeout: 300_000 });
    const singles = await page.locator("a.download").count();
    if (singles !== treeFiles.length) fail(where, `expected ${treeFiles.length} single downloads, found ${singles}`);
    await page.getByRole("button", { name: "Download all as one zip" }).click();
    const link = page.locator("a[data-zip]");
    await link.waitFor({ timeout: 300_000 });
    const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
    const path = await download.path();
    if (download.suggestedFilename() !== "srsendd.zip") fail(where, `named ${download.suggestedFilename()}`);
    const got = readZip(path);
    const byName = new Map(got.map((e) => [e.name, e]));
    if (got.length !== treeFiles.length) fail(where, `${got.length} entries, expected ${treeFiles.length}`);
    for (const file of treeFiles) {
      const entry = byName.get(file.name);
      if (!entry) fail(where, `${file.name} is not in the zip (has ${got.slice(0, 3).map((e) => e.name)}...)`);
      else if (entry.size !== file.size || entry.sha !== file.sha) fail(where, `${file.name} differs in the zip`);
      else if (entry.method !== 0) fail(where, `${file.name} is compressed`);
    }
    if (!got.some((e) => e.name.includes("/") && !e.name.startsWith("/"))) fail(where, "the folders are not kept");
    console.log(`ok   ${where}: ${got.length} entries, folders kept, stored, ${statSync(path).size} bytes`);
    // A single file still downloads as before.
    const one = treeFiles.find((f) => f.name.endsWith("file7.txt"));
    const [single] = await Promise.all([page.waitForEvent("download"), page.locator("a.download", { hasText: one.name }).first().click()]);
    if (sha(readFileSync(await single.path())) !== one.sha) fail(where, "a single download differs after the zip");
    await page.getByRole("button", { name: /Delete from this browser/ }).click();
    await page.getByText("Deleted.").waitFor();
    const left = await page.evaluate(async () => {
      const top = await navigator.storage.getDirectory();
      const root = await top.getDirectoryHandle("srsendd-receive").catch(() => null);
      const names = [];
      if (root) for await (const [name] of root.entries()) names.push(name);
      return names;
    });
    if (left.length) fail(where, `storage not emptied after the zip: ${left}`);
    if (problems.length) fail(where, `policy problems: ${problems.join(" | ")}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// One file is not offered as a zip.
async function noZipForOne(type, label) {
  const where = `${label} no zip for one file`;
  try {
    const s = await sender([files[2]]);
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByRole("button", { name: /Accept/ }).click();
    await page.getByText("VERIFIED").waitFor({ timeout: 60_000 });
    if ((await page.getByRole("button", { name: "Download all as one zip" }).count()) !== 0) fail(where, "offered a zip for one file");
    else console.log(`ok   ${where}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
  }
}

async function decline(type, label) {
  const where = `${label} decline`;
    try {
    const s = await sender([files[2]]);
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByRole("button", { name: /Decline/ }).click();
    await page.getByText("Declined. Nothing was saved.").waitFor({ timeout: 60_000 });
    const stored = await page.evaluate(async () => {
      const top = await navigator.storage.getDirectory();
      const names = [];
      for await (const [name] of top.entries()) names.push(name);
      return names;
    });
    if (stored.length) fail(where, `something was stored: ${stored}`);
    else console.log(`ok   ${where}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

async function text(type, label) {
  const where = `${label} text message`;
  const body = "hello from the program: \u00e9\u4e16\u754c";
  try {
    const s = await startSender(["--text", body]);
    const { context, page, problems } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByRole("button", { name: /Accept/ }).click();
    await page.getByText("VERIFIED").waitFor({ timeout: 60_000 });
    const shown = await page.locator("pre.text").innerText();
    if (shown !== body) fail(where, `shown ${JSON.stringify(shown)}`);
    else console.log(`ok   ${where}`);
    if (problems.length) fail(where, `policy problems: ${problems.join(" | ")}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// The page sends, the program receives.
async function browserToProgram(type, label) {
  const where = `${label} sends to the program`;
  try {
    const { context, page, problems } = await open(type, noPickers);
    await page.goto(`${origin}/app/`);
    await page.locator("#pick-files").setInputFiles(files.map((f) => f.path));
    await page.getByRole("button", { name: "Make a link" }).click();
    const link = await page.locator("input[readonly]").inputValue({ timeout: 60_000 });
    const ticket = link.split("#")[1];
    if (!/^srs\d+endpoint/.test(ticket) || !link.includes("/r/#")) fail(where, `odd link ${link}`);
    const out = join(dir, `got-${++senders}`);
    const receiver = spawn(srsendd, ["--relay", "http://127.0.0.1:3340", "recv", "--yes", "--out", out, ticket], {
      env: { ...process.env, SRSENDD_DATA_DIR: join(dir, `data-r${senders}`), NO_COLOR: "1" },
      stdio: ["ignore", "pipe", "pipe"],
    });
    children.push(receiver);
    let text = "";
    receiver.stdout.on("data", (d) => (text += d));
    receiver.stderr.on("data", (d) => (text += d));
    const code = await new Promise((resolve) => receiver.on("exit", resolve));
    if (code !== 0 || !text.includes("VERIFIED")) fail(where, `the program ended with ${code}:\n${text}`);
    // Each side saw what the other calls itself: the browser and its system, and the kind of computer.
    if (!browserName.test(text)) fail(where, `the program did not name the browser:\n${text}`);
    const named = await page.evaluate(() => document.body.dataset.peer ?? "");
    if (named !== computer) fail(where, `the page saw the name "${named}", not "${computer}"`);
    for (const file of files) {
      let got;
      try {
        got = readFileSync(join(out, file.name));
      } catch {}
      if (!got || got.length !== file.size || sha(got) !== file.sha) fail(where, `${file.name} differs`);
      else console.log(`ok   ${where}: ${file.name} ${file.size} bytes`);
    }
    await page.getByText("SENT", { exact: true }).waitFor({ timeout: 30_000 });
    await checkAgreed(page, `${where} encryption`, false);
    if (problems.length) fail(where, `policy problems: ${problems.join(" | ")}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// The program that receives from a page is killed. Another device is turned
// away, and the first one goes on where it was.
async function keepsItsReceiver(type, label) {
  const where = `${label} keeps the transfer for its receiver`;
  try {
    const big = make(`keep-${label}.bin`, 64 * 1024 * 1024 + 11);
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/app/`);
    await page.locator("#pick-files").setInputFiles([big.path]);
    await page.getByRole("button", { name: "Make a link" }).click();
    const ticket = (await page.locator("input[readonly]").inputValue({ timeout: 60_000 })).split("#")[1];
    const receive = (who) => {
      const child = spawn(srsendd, ["--relay", "http://127.0.0.1:3340", "recv", "--yes", "--out", join(dir, `keep-${label}-${who}`), ticket], {
        env: { ...process.env, SRSENDD_DATA_DIR: join(dir, `keep-data-${label}-${who}`), NO_COLOR: "1" },
        stdio: ["ignore", "pipe", "pipe"],
      });
      children.push(child);
      let text = "";
      child.stdout.on("data", (d) => (text += d));
      child.stderr.on("data", (d) => (text += d));
      return { child, over: new Promise((resolve) => child.on("exit", (code) => resolve({ code, text }))) };
    };
    const first = receive("first");
    await page.waitForFunction(() => /^[1-9]\d?%/.test(document.querySelector("#screen [data-rate]")?.previousElementSibling?.lastChild?.textContent ?? ""), null, { timeout: 60_000, polling: 20 });
    first.child.kill("SIGKILL");
    await page.getByText("The receiver went away. Waiting for it to come back.").waitFor({ timeout: 90_000 });
    const second = await receive("second").over;
    if (second.code === 0 || !second.text.includes("already sending to another device")) fail(where, `the second device ended with ${second.code}:\n${second.text}`);
    if (second.text.includes(big.name)) fail(where, "the second device saw the file name");
    await page.getByText("The receiver went away. Waiting for it to come back.").waitFor({ timeout: 5_000 });
    const again = await receive("first").over;
    const got = again.code === 0 ? readFileSync(join(dir, `keep-${label}-first`, big.name)) : null;
    if (!got || sha(got) !== big.sha) fail(where, `the first device did not get it: ${again.code}\n${again.text}`);
    else console.log(`ok   ${where}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// One page sends, another receives, both through the relay.
async function browserToBrowser(from, to, label) {
  const where = `${label} browser to browser`;
  let a = null;
  try {
    a = await open(from, noPickers);
    await a.page.goto(`${origin}/app/`);
    await a.page.locator("#pick-files").setInputFiles(files.map((f) => f.path));
    await a.page.getByRole("button", { name: "Make a link" }).click();
    const link = await a.page.locator("input[readonly]").inputValue({ timeout: 60_000 });
    const b = await open(to, noPickers);
    await b.page.goto(link);
    await b.page.getByText(browserName).first().waitFor({ timeout: 60_000 });
    await b.page.getByRole("button", { name: /Accept/ }).click();
    await b.page.getByText("VERIFIED").waitFor({ timeout: 120_000 });
    for (const file of files) {
      const [download] = await Promise.all([b.page.waitForEvent("download"), b.page.locator("a.download", { hasText: file.name }).click()]);
      const got = readFileSync(await download.path());
      if (got.length !== file.size || sha(got) !== file.sha) fail(where, `${file.name} differs`);
      else console.log(`ok   ${where}: ${file.name} ${file.size} bytes`);
    }
    await a.page.getByText("SENT", { exact: true }).waitFor({ timeout: 30_000 });
    for (const x of [a, b]) if (x.problems.length) fail(where, `policy problems: ${x.problems.join(" | ")}`);
    await a.context.close();
    await b.context.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
    console.log("  the sender's screen said:", JSON.stringify(await a?.page.locator("#screen").innerText().catch(() => "?")));
  }
}

// What closed tabs left in private storage goes at the next start; what an
// open tab is still writing stays.
async function sweepLeftovers(type, label) {
  const where = `${label} leftovers in private storage`;
  try {
    const a = await open(type, noPickers);
    await a.page.goto(`${origin}/app/`);
    await a.page.evaluate(async () => {
      // This page sweeps too when it starts. Both folders are locked while they
      // are made, so that it cannot delete one that is half written.
      const hold = (name) => new Promise((held) => {
        navigator.locks.request(`srsendd-session-${name}`, () => new Promise((free) => held(free)));
      });
      const freeDead = await hold("dead");
      await hold("live");
      const top = await navigator.storage.getDirectory();
      const root = await top.getDirectoryHandle("srsendd-receive", { create: true });
      for (const name of ["dead", "live"]) {
        const dir = await root.getDirectoryHandle(name, { create: true });
        const file = await dir.getFileHandle("a.bin", { create: true });
        const w = await file.createWritable();
        await w.write("x");
        await w.close();
      }
      freeDead();
    });
    const b = await a.context.newPage();
    await b.goto(`${origin}/app/`);
    await b.waitForTimeout(1500);
    const left = await a.page.evaluate(async () => {
      const root = await (await navigator.storage.getDirectory()).getDirectoryHandle("srsendd-receive");
      const names = [];
      for await (const [name] of root.entries()) names.push(name);
      return names.sort().join(",");
    });
    if (left !== "live") fail(where, `expected only "live" to stay, found "${left}"`);
    else console.log(`ok   ${where}`);
    await a.context.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
  }
}

// Every control has a name and a big enough target, the keyboard reaches it
// and shows where it is, the page has one heading and a language, and with
// reduced motion nothing moves.
async function accessibility(type, label) {
  for (const path of ["/app/", "/r/", "/id/app/"]) {
    const where = `${label} accessibility ${path}`;
    try {
      const { context, page } = await open(type, noPickers, { reducedMotion: "reduce" });
      await page.goto(`${origin}${path}`);
      await page.locator("#screen button, #screen input, #screen textarea").first().waitFor();
      const report = await page.evaluate(() => {
        const bad = [];
        const name = (e) =>
          e.getAttribute("aria-label") ||
          (e.labels && [...e.labels].map((l) => l.textContent).join(" ")) ||
          e.getAttribute("placeholder") ||
          e.textContent;
        for (const e of document.querySelectorAll("button, a[href], input:not([hidden]), textarea, select")) {
          if (e.hidden || e.closest("[hidden]")) continue;
          if (!(name(e) ?? "").trim()) bad.push(`no name: ${e.outerHTML.slice(0, 80)}`);
          const box = e.getBoundingClientRect();
          if (box.height && box.height < 36) bad.push(`small target (${Math.round(box.height)} px): ${e.outerHTML.slice(0, 60)}`);
        }
        if (document.querySelectorAll("h1").length !== 1) bad.push("not exactly one h1");
        if (!document.documentElement.lang) bad.push("no lang");
        const moving = document.getAnimations().length;
        if (moving) bad.push(`${moving} animations run with reduced motion`);
        for (const e of document.querySelectorAll("*")) {
          const c = getComputedStyle(e);
          if (parseFloat(c.transitionDuration) > 0.01 || parseFloat(c.animationDuration) > 0.01) {
            bad.push(`motion on <${e.tagName.toLowerCase()}> with reduced motion`);
            break;
          }
        }
        return bad;
      });
      // The keyboard: Tab must land on something that shows focus.
      await page.keyboard.press("Tab");
      const focus = await page.evaluate(() => {
        const e = document.activeElement;
        if (!e || e === document.body) return "focus did not move";
        const c = getComputedStyle(e);
        const shown = (c.outlineStyle !== "none" && parseFloat(c.outlineWidth) > 0) || c.boxShadow !== "none";
        return shown ? "" : `no visible focus on <${e.tagName.toLowerCase()}>`;
      });
      if (focus) report.push(focus);
      if (report.length) fail(where, report.join("; "));
      else console.log(`ok   ${where}`);
      await context.close();
    } catch (error) {
      fail(where, String(error?.stack ?? error));
    }
  }
}

// A page does not start a transfer that is over its limit (a sparse file, so
// that it costs no disk).
async function overTheLimit(type, label) {
  const where = `${label} refuses more than 5 GiB`;
  try {
    const big = join(dir, "sparse.bin");
    closeSync(openSync(big, "w"));
    truncateSync(big, 6 * 1024 ** 3);
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/app/`);
    await page.locator("#pick-files").setInputFiles(big);
    await page.getByRole("button", { name: "Make a link" }).click();
    await page.getByText("That is more than 5 GiB").waitFor({ timeout: 10_000 });
    if ((await page.locator("input[readonly]").count()) !== 0) fail(where, "a link was made anyway");
    else console.log(`ok   ${where}`);
    await context.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
  }
}

// What no receiver would take is refused before there is a link.
async function refusedAtOnce(type, label) {
  const where = `${label} refuses a bad name and a long text at once`;
  try {
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/app/`);
    await page.locator("#pick-files").setInputFiles({ name: "a:b.txt", mimeType: "text/plain", buffer: Buffer.from("x") });
    await page.getByRole("button", { name: "Make a link" }).click();
    await page.getByText("a:b.txt", { exact: false }).and(page.getByText("cannot send", { exact: false })).waitFor({ timeout: 30_000 });
    await page.goto("about:blank");
    await page.goto(`${origin}/app/`);
    await page.getByRole("button", { name: "Text", exact: true }).click();
    await page.locator("#text").fill("x".repeat(32 * 1024 + 1));
    await page.getByRole("button", { name: "Send the text" }).click();
    await page.getByText("send it as a file instead").waitFor({ timeout: 30_000 });
    if ((await page.locator("input[readonly]").count()) !== 0) fail(where, "a link was made anyway");
    else console.log(`ok   ${where}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// The app page is tidy: the heading and the title of the browser tab say which
// side is open, no focus is set before the person acts, the limits stand under
// the buttons, choosing files is one large button that also shows on a phone,
// the text box is there in Text mode only, a drop is taken on the whole screen,
// the two tabs that are not built come last, and the one row footer lines up
// with the app.
async function tidy(type, label) {
  const where = `${label} tidy page`;
  const bad = [];
  const want = (ok, what) => ok || bad.push(what);
  try {
    const { context, page } = await open(type, noPickers, { viewport: { width: 1280, height: 1000 } });
    await page.goto(`${origin}/app/`);
    await page.locator("#limits").waitFor();
    const start = await page.evaluate(() => ({
      focus: document.activeElement === document.body,
      h1: document.querySelector("h1").textContent,
      title: document.title,
      tabs: [...document.querySelectorAll(".tab")].map((e) => e.firstChild.textContent).join(", "),
      limits: document.getElementById("limits").textContent,
      drop: `${document.querySelector(".drop").tagName} ${getComputedStyle(document.querySelector(".drop")).display} ${document.querySelector(".drop").getBoundingClientRect().height >= 128}`,
      dropOr: `${getComputedStyle(document.querySelector(".drop-or")).display}|${document.querySelector(".drop-or").textContent}`,
      modes: [...document.querySelectorAll(".modes .mode")].map((e) => `${e.textContent}=${e.getAttribute("aria-pressed")}`).join(", "),
      textBox: document.querySelectorAll("#text").length,
      twice: document.querySelectorAll(".app a[href*='licenses'], .app a[href*='sentrixgroup.id']").length,
      edges: [
        Math.round(document.querySelector(".app-footer .group img").getBoundingClientRect().left - document.querySelector(".app .panel").getBoundingClientRect().left),
        Math.round(document.querySelector(".app-footer ul").getBoundingClientRect().right - document.querySelector(".app .panel").getBoundingClientRect().right),
      ].join(","),
      row: new Set([...document.querySelectorAll(".app-footer p, .app-footer li a")].map((e) => Math.round(e.getBoundingClientRect().top))).size,
      bottom: Math.round(document.querySelector("footer").getBoundingClientRect().bottom + scrollY - Math.max(innerHeight, document.documentElement.scrollHeight)),
      mail: document.querySelector(".app-footer a[href^='mailto:']").getClientRects().length,
    }));
    want(start.focus, "the page opened with a focus set");
    want(start.h1 === "Send files straight to another device.", `heading "${start.h1}"`);
    want(start.title === "Send files straight to another device · srsendd", `title "${start.title}"`);
    want(start.tabs === "Send files, Receive files, Store files, SSH", `tabs "${start.tabs}"`);
    want(start.limits === "Up to 5 GiB and 1,000 files at a time. Keep this tab open until it is done.", `limits "${start.limits}"`);
    want(start.drop === "BUTTON flex true", `choosing files is not one large button: "${start.drop}"`);
    want(start.dropOr === "block|or drop them here", `with a mouse the line about dropping is "${start.dropOr}"`);
    want(start.modes === "Files=true, Text=false", `the page opened with "${start.modes}"`);
    want(start.textBox === 0, "the text box is there before Text is chosen");
    want(start.row === 1, `on a wide screen the footer is ${start.row} rows`);
    want(start.twice === 0, `${start.twice} links of the footer stand above it too`);
    want(start.edges === "0,0", `the footer is off the app by ${start.edges} px`);
    want(start.bottom === 0, `the footer ends ${start.bottom} px from the bottom`);
    want(start.mail === 1, `on a wide screen the mail address is in ${start.mail} lines`);
    // Text mode: the text box comes, and the button to choose files goes.
    await page.getByRole("button", { name: "Text", exact: true }).click();
    await page.locator("#text").waitFor();
    const inText = await page.evaluate(() => `${document.querySelectorAll(".drop").length},${[...document.querySelectorAll(".modes .mode")].map((e) => e.getAttribute("aria-pressed")).join(",")},${document.getElementById("limits") !== null}`);
    want(inText === "0,false,true,true", `in Text mode: ${inText}`);
    // The focus is in the box, and what is typed there stays until it was sent.
    want((await page.evaluate(() => document.activeElement?.id)) === "text", "Text mode opened and the focus is not in the text box");
    await page.locator("#text").fill("   ");
    await page.getByRole("button", { name: "Send the text" }).click();
    await page.getByRole("alert").waitFor();
    const afterError = await page.evaluate(() => `${JSON.stringify(document.getElementById("text").value)},${document.activeElement?.id}`);
    want(afterError === '"   ",text', `after an error the text box holds ${afterError}`);
    await page.locator("#text").fill("keep me");
    await page.getByRole("button", { name: "Files", exact: true }).click();
    await page.locator(".drop").waitFor();
    want((await page.locator(".under span").textContent()) === "0 files · 0 B", "no file chosen does not read 0 files");
    await page.getByRole("button", { name: "Text", exact: true }).click();
    const back = await page.evaluate(() => `${document.getElementById("text").value},${document.activeElement?.id}`);
    want(back === "keep me,text", `after Files and back the text box holds "${back}"`);
    // Text dragged into the message box is the browser's to place: the page
    // takes neither the drag nor the drop. (dispatchEvent answers false when
    // a listener called preventDefault.)
    const dragged = await page.evaluate(() => {
      const box = document.getElementById("text");
      const kept = [];
      for (const type of ["dragenter", "dragover", "drop"]) {
        const data = new DataTransfer();
        data.setData("text/plain", "hello");
        if (!box.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }))) kept.push(type);
      }
      return kept.join(",");
    });
    want(dragged === "", `text dragged into the message box was taken by the page (${dragged})`);
    // A file is taken, wherever on the screen it lands: here on the message box.
    const taken = await page.evaluate(() => {
      const data = new DataTransfer();
      data.items.add(new File(["x"], "dropped.txt"));
      const box = document.getElementById("text");
      const over = box.dispatchEvent(new DragEvent("dragover", { dataTransfer: data, bubbles: true, cancelable: true }));
      const drop = box.dispatchEvent(new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true }));
      return `${over},${drop}`;
    });
    want(taken === "false,false", `a file over the message box was left to the browser (${taken})`);
    // The page goes back to the files, so that what was dropped is seen.
    await page.getByText("dropped.txt").waitFor({ timeout: 5000 });
    const afterDrop = await page.evaluate(() => `${document.querySelectorAll("#text").length},${document.querySelectorAll(".drop").length},${document.querySelector(".under span").textContent}`);
    want(afterDrop === "0,1,1 file · 1 B", `after a file was dropped on the text box: ${afterDrop}`);
    // The text is still there after the drop, and a second file makes it "2 files".
    await page.getByRole("button", { name: "Text", exact: true }).click();
    want((await page.locator("#text").inputValue()) === "keep me", "a file dropped on the text box lost the text");
    await page.evaluate(() => {
      const data = new DataTransfer();
      data.items.add(new File(["y"], "second.txt"));
      document.getElementById("text").dispatchEvent(new DragEvent("drop", { dataTransfer: data, bubbles: true, cancelable: true }));
    });
    await page.getByText("second.txt").waitFor({ timeout: 5000 });
    want((await page.locator(".under span").textContent()) === "2 files · 2 B", `two files read "${await page.locator(".under span").textContent()}"`);
    // After the first screen a change of screen moves the focus.
    await page.getByRole("button", { name: "Receive files" }).click();
    await page.locator("#ticket").waitFor();
    const receive = await page.evaluate(() => ({ focus: document.activeElement?.id, h1: document.querySelector("h1").textContent, title: document.title }));
    want(receive.focus === "ticket", `after a change of screen the focus is on "${receive.focus}"`);
    want(receive.h1 === "Receive files on this device.", `receive heading "${receive.h1}"`);
    want(receive.title === "Receive files on this device · srsendd", `receive title "${receive.title}"`);
    await page.getByRole("button", { name: "Send files" }).click();
    await page.locator("#limits").waitFor();
    want((await page.title()) === "Send files straight to another device · srsendd", "the title did not come back");
    // An opened link, and the other language.
    await page.goto(`${origin}/r/`);
    await page.locator("#ticket").waitFor();
    const link = await page.evaluate(() => ({ focus: document.activeElement === document.body, h1: document.querySelector("h1").textContent, title: document.title }));
    want(link.focus, "the link page opened with a focus set");
    want(link.h1 === "Receive files on this device." && link.title === "Receive files on this device · srsendd", `link page "${link.h1}" / "${link.title}"`);
    await context.close();
    await context.browser()?.close();

    const id = await open(type, noPickers, { locale: "id-ID", viewport: { width: 360, height: 760 } });
    await id.page.goto(`${origin}/id/app/`);
    await id.page.locator("#limits").waitFor();
    const narrow = await id.page.evaluate(() => {
      const box = (e) => e.getBoundingClientRect();
      const tabs = [...document.querySelectorAll(".tab")].map(box);
      const mail = document.querySelector(".app-footer a[href^='mailto:']");
      const tail = document.createRange();
      tail.selectNodeContents(mail.lastChild);
      return {
        h1: document.querySelector("h1").textContent,
        limits: document.getElementById("limits").textContent,
        rows: tabs[0].top === tabs[1].top && tabs[2].top === tabs[3].top && tabs[2].top > tabs[0].top,
        quiet: tabs[2].height < tabs[0].height && tabs[3].height < tabs[1].height,
        mail: `${mail.textContent}|${tail.getClientRects().length}`,
        wide: document.documentElement.scrollWidth > innerWidth,
      };
    });
    want(narrow.h1 === "Kirim file langsung ke perangkat lain.", `Indonesian heading "${narrow.h1}"`);
    want(narrow.limits === "Maksimal 5 GiB dan 1.000 file sekali kirim. Jangan tutup tab ini sampai selesai.", `Indonesian limits "${narrow.limits}"`);
    want(narrow.rows, "on a phone the two tabs that work are not the first row");
    want(narrow.quiet, "on a phone the two soon tabs are not smaller");
    want(narrow.mail === "hello@sentrixgroup.id|1", `the mail address breaks inside its second half (${narrow.mail})`);
    want(!narrow.wide, "the page scrolls sideways at 360 px");
    // The narrowest phone with large text: the address still holds and nothing scrolls sideways.
    await id.page.setViewportSize({ width: 320, height: 760 });
    await id.page.evaluate(() => document.documentElement.style.setProperty("font-size", "130%", "important"));
    await id.page.waitForTimeout(150);
    const large = await id.page.evaluate(() => {
      const tail = document.createRange();
      tail.selectNodeContents(document.querySelector(".app-footer a[href^='mailto:']").lastChild);
      return `${tail.getClientRects().length} piece, page ${document.documentElement.scrollWidth} px`;
    });
    want(large === "1 piece, page 320 px", `at 320 px with large text: ${large}`);
    await id.context.close();
    await id.context.browser()?.close();

    // With a finger the large button is there, without the words about dropping. Only Chromium can be told it is a phone.
    if (type === chromium) {
      const phone = await open(type, noPickers, { viewport: { width: 412, height: 800 }, isMobile: true, hasTouch: true });
      await phone.page.goto(`${origin}/app/`);
      await phone.page.locator("#limits").waitFor();
      const shown = await phone.page.evaluate(() => `${getComputedStyle(document.querySelector(".drop")).display} ${document.querySelector(".drop").getBoundingClientRect().height >= 128} ${getComputedStyle(document.querySelector(".drop-or")).display}`);
      want(shown === "flex true none", `with a finger the button to choose files is "${shown}"`);
      await phone.context.close();
      await phone.context.browser()?.close();
    }
    if (bad.length) fail(where, bad.join("; "));
    else console.log(`ok   ${where}`);
  } catch (error) {
    fail(where, `${bad.join("; ")} ${String(error?.stack ?? error)}`);
  }
}

async function badTicket(type, label) {
  const where = `${label} bad ticket`;
    try {
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/app/`);
    await page.getByRole("button", { name: "Receive files" }).click();
    await page.getByLabel("Ticket or link").fill("hello");
    await page.getByRole("button", { name: "Connect" }).click();
    await page.getByText("That does not look like a srsendd ticket.").waitFor();
    console.log(`ok   ${where}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  }
}

// The connection is cut in the middle of a file and stays away until the page
// has noticed. The page dials again by itself and goes on from what it has:
// the file is whole, and it was not received a second time from the start.
async function lostAndBack(type, label) {
  const where = `${label} lost and back`;
  try {
    const big = make(`cut-${label}.bin`, 24 * 1024 * 1024 + 5);
    const s = await startSender([big.path], 3341);
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
    // A third of the file goes through, then the bytes are held back until
    // the page shows that it has stored a part. Only then the cut.
    const stalled = new Promise((resolve) => gate.after(8 * 1024 * 1024, () => resolve(gate.stall())));
    await page.getByRole("button", { name: /Accept/ }).click();
    await stalled;
    await page.waitForFunction(
      () => !/^0 B/.test(document.querySelector(".count span")?.textContent ?? "0 B"),
      null,
      { timeout: 120_000 },
    );
    gate.cut();
    gate.go();
    await page.waitForFunction(() => document.body.dataset.lost === "1", null, { timeout: 120_000 });
    await page.getByText("Connection lost. Connecting again...").waitFor({ timeout: 5_000 });
    const had = await page.evaluate(() => document.querySelector(".count span").textContent);
    if (/^0 B/.test(had)) fail(where, `nothing was stored before the cut: ${had}`);
    gate.open();
    await page.getByText("VERIFIED").waitFor({ timeout: 180_000 });
    const [download] = await Promise.all([page.waitForEvent("download"), page.locator("a.download").click()]);
    const got = readFileSync(await download.path());
    if (got.length !== big.size || sha(got) !== big.sha) fail(where, "the file differs");
    else if (!/resumed/i.test(s.output())) fail(where, `the sender did not go on from a part:\n${s.output()}`);
    else console.log(`ok   ${where}: cut at ${had}, went on and the hash matches`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  } finally {
    gate.go();
    gate.open();
  }
}

// The sender frees the transfer while a page receives. The page is told, and
// another receiver gets the whole file.
async function freedWhileReceiving(type, label) {
  const where = `${label} freed while receiving`;
  try {
    const big = make(`free-${label}.bin`, 24 * 1024 * 1024 + 7);
    const s = await startSender([big.path], 3341, "pipe");
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
    const stalled = new Promise((resolve) => gate.after(8 * 1024 * 1024, () => resolve(gate.stall())));
    await page.getByRole("button", { name: /Accept/ }).click();
    await stalled;
    s.child.stdin.write("f\n");
    for (let i = 0; i < 100 && !s.output().includes("Freed"); i++) await new Promise((r) => setTimeout(r, 100));
    if (!s.output().includes("Freed")) fail(where, `the sender did not free it:\n${s.output()}`);
    gate.go();
    await page.getByText("the sender gave this transfer to another device").waitFor({ timeout: 120_000 });
    const out = join(dir, `free-out-${label}`);
    const other = spawnSync(srsendd, ["--relay", "http://127.0.0.1:3341", "recv", s.ticket, "--yes", "--out", out], {
      env: { ...process.env, SRSENDD_DATA_DIR: join(dir, `free-data-${label}`), NO_COLOR: "1" },
      timeout: 120_000,
    });
    const got = other.status === 0 ? readFileSync(join(out, big.name)) : null;
    if (!got || sha(got) !== big.sha) fail(where, `the second receiver did not get it: ${other.stdout}${other.stderr}`);
    else console.log(`ok   ${where}: the page was told and another receiver got the file`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  } finally {
    gate.go();
  }
}

// The sender is stopped while a page receives. The page says so and does not
// dial again.
async function stoppedWhileReceiving(type, label) {
  const where = `${label} sender stopped while receiving`;
  try {
    const big = make(`stop-${label}.bin`, 24 * 1024 * 1024 + 9);
    const s = await startSender([big.path], 3341);
    const { context, page } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
    const stalled = new Promise((resolve) => gate.after(8 * 1024 * 1024, () => resolve(gate.stall())));
    await page.getByRole("button", { name: /Accept/ }).click();
    await stalled;
    s.child.kill("SIGINT");
    gate.go();
    await page.getByText("the sender cancelled the transfer").waitFor({ timeout: 60_000 });
    if (await page.evaluate(() => document.body.dataset.lost)) fail(where, "the page dialed again");
    // The same while the offer is still on the screen.
    const t = await startSender([big.path], 3341);
    await page.goto("about:blank");
    await page.goto(`${origin}/r/#${t.ticket}`);
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
    const gone = new Promise((resolve) => t.child.on("exit", resolve));
    t.child.kill("SIGINT");
    await gone;
    await page.getByRole("button", { name: /Accept/ }).click();
    await page.getByText("the sender cancelled the transfer").waitFor({ timeout: 60_000 });
    if (await page.evaluate(() => document.body.dataset.lost)) fail(where, "the page dialed again after the offer");
    else console.log(`ok   ${where}`);
    await context.close();
    await context.browser()?.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
  } finally {
    gate.go();
  }
}

if (process.env.ONLY_TEST === "lost") {
  for (const [type, label] of [[chromium, "chromium"], [firefox, "firefox"], [webkit, "webkit"]].filter(([, l]) => !process.env.ONLY_BROWSER || l === process.env.ONLY_BROWSER)) {
    await lostAndBack(type, label);
    await freedWhileReceiving(type, label);
    await stoppedWhileReceiving(type, label);
    await keepsItsReceiver(type, label);
  }
  server.close();
  console.log(failures ? `${failures} failed` : "all passed");
  process.exit(failures ? 1 : 0);
}

if (process.env.ONLY_TEST === "lang") {
  for (const [type, label] of [[chromium, "chromium"], [firefox, "firefox"], [webkit, "webkit"]].filter(([, l]) => !process.env.ONLY_BROWSER || l === process.env.ONLY_BROWSER)) await receiveAcrossLanguages(type, label);
  server.close();
  console.log(failures ? `${failures} failed` : "all passed");
  process.exit(failures ? 1 : 0);
}

for (const [type, label] of [[chromium, "chromium"], [firefox, "firefox"], [webkit, "webkit"]].filter(([, l]) => !process.env.ONLY_BROWSER || l === process.env.ONLY_BROWSER)) {
  await badTicket(type, label);
  await sweepLeftovers(type, label);
  await accessibility(type, label);
  await tidy(type, label);
  if (type === chromium) await overTheLimit(type, label);
  await refusedAtOnce(type, label);
  await receiveThroughStorage(type, label);
  await lostAndBack(type, label);
  await freedWhileReceiving(type, label);
  await stoppedWhileReceiving(type, label);
  await receiveAcrossLanguages(type, label);
  await noZipForOne(type, label);
  await downloadAll(type, label);
  await decline(type, label);
  await text(type, label);
  await browserToProgram(type, label);
  await keepsItsReceiver(type, label);
  await browserToBrowser(chromium, type, `chromium to ${label}`);
}
await receiveIntoFolder(chromium, "chromium");
server.close();
console.log(failures ? `${failures} failed` : "all passed");
process.exit(failures ? 1 : 0);
