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
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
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

let senders = 0;
const sender = (list) => startSender(list.map((f) => f.path));

async function startSender(args) {
  const n = ++senders;
  const child = spawn(srsendd, ["--relay", "http://127.0.0.1:3340", "send", ...args], {
    env: { ...process.env, SRSENDD_DATA_DIR: join(dir, `data${n}`), NO_COLOR: "1" },
    stdio: ["ignore", "pipe", "pipe"],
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
        .replace("connect-src 'self'", "connect-src 'self' http://127.0.0.1:3340 ws://127.0.0.1:3340")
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
async function open(type, init) {
  const context =
    type === webkit
      ? await webkit.launchPersistentContext(mkdtempSync(join(tmpdir(), "srsendd-profile-")), { acceptDownloads: true })
      : await (await type.launch()).newContext({ acceptDownloads: true });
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

async function receiveThroughStorage(type, label) {
  const where = `${label} private storage`;
    try {
    const s = await sender(files);
    const { context, page, problems } = await open(type, noPickers);
    await page.goto(`${origin}/r/#${s.ticket}`);
    if (/srs\d/.test(page.url())) fail(where, `the ticket is still in the address bar: ${page.url()}`);
    await page.getByText("Path: relay").first().waitFor({ timeout: 60_000 });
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
    for (const file of files) {
      let got;
      try {
        got = readFileSync(join(out, file.name));
      } catch {}
      if (!got || got.length !== file.size || sha(got) !== file.sha) fail(where, `${file.name} differs`);
      else console.log(`ok   ${where}: ${file.name} ${file.size} bytes`);
    }
    await page.getByText("SENT").waitFor({ timeout: 30_000 });
    if (problems.length) fail(where, `policy problems: ${problems.join(" | ")}`);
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
  try {
    const a = await open(from, noPickers);
    await a.page.goto(`${origin}/app/`);
    await a.page.locator("#pick-files").setInputFiles(files.map((f) => f.path));
    await a.page.getByRole("button", { name: "Make a link" }).click();
    const link = await a.page.locator("input[readonly]").inputValue({ timeout: 60_000 });
    const b = await open(to, noPickers);
    await b.page.goto(link);
    await b.page.getByRole("button", { name: /Accept/ }).click();
    await b.page.getByText("VERIFIED").waitFor({ timeout: 120_000 });
    for (const file of files) {
      const [download] = await Promise.all([b.page.waitForEvent("download"), b.page.locator("a.download", { hasText: file.name }).click()]);
      const got = readFileSync(await download.path());
      if (got.length !== file.size || sha(got) !== file.sha) fail(where, `${file.name} differs`);
      else console.log(`ok   ${where}: ${file.name} ${file.size} bytes`);
    }
    await a.page.getByText("SENT").waitFor({ timeout: 30_000 });
    for (const x of [a, b]) if (x.problems.length) fail(where, `policy problems: ${x.problems.join(" | ")}`);
    await a.context.close();
    await b.context.close();
  } catch (error) {
    fail(where, String(error?.stack ?? error));
    console.log("  the screen said:", JSON.stringify(await lastPage?.locator("#screen").innerText().catch(() => "?")));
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

for (const [type, label] of [[chromium, "chromium"], [firefox, "firefox"], [webkit, "webkit"]]) {
  await badTicket(type, label);
  await receiveThroughStorage(type, label);
  await decline(type, label);
  await text(type, label);
  await browserToProgram(type, label);
  await browserToBrowser(chromium, type, `chromium to ${label}`);
}
await receiveIntoFolder(chromium, "chromium");
server.close();
console.log(failures ? `${failures} failed` : "all passed");
process.exit(failures ? 1 : 0);
