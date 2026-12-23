// The language redirect of the site, in Chromium, Firefox and WebKit.
//
//   node lang.mjs <web/dist>
//
// The saved choice wins on every page with two languages; with none, an Indonesian
// browser moves from an English address to /id/; with blocked storage nothing moves.
import { createServer } from "node:http";
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { chromium, firefox, webkit } from "playwright";

const dist = process.argv[2];
const kinds = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".wasm": "application/wasm" };
const server = createServer((req, res) => {
  const path = normalize(decodeURIComponent(req.url.split("?")[0])).replace(/^(\.\.[/\\])+/, "");
  let file = join(dist, path);
  if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
  if (!existsSync(file)) return res.writeHead(404).end("no");
  res.writeHead(200, { "content-type": kinds[extname(file)] || "application/octet-stream" });
  res.end(readFileSync(file));
}).listen(0);
await new Promise((r) => server.once("listening", r));
const origin = `http://127.0.0.1:${server.address().port}`;

let failed = 0;
const check = (ok, what) => {
  if (!ok) failed++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
};
const blockStorage = () => {
  Object.defineProperty(window, "localStorage", { get() { throw new DOMException("blocked", "SecurityError"); } });
};
const settle = async (page) => {
  await page.waitForLoadState("load");
  await page.waitForTimeout(300);
};
const at = (page) => { const u = new URL(page.url()); return u.pathname + u.search + u.hash; };

async function run(type, label) {
  const browser = await type.launch();
  const visit = async (locale, url, { saved, blocked, context: given } = {}) => {
    const context = given ?? (await browser.newContext({ locale, viewport: { width: 360, height: 800 } }));
    if (!given) {
      if (blocked) await context.addInitScript(blockStorage);
      if (saved) await context.addInitScript((v) => { try { if (!sessionStorage.getItem("seeded")) { localStorage.setItem("lang", v); sessionStorage.setItem("seeded", "1"); } } catch (e) {} }, saved);
    }
    const page = await context.newPage();
    await page.goto(origin + url);
    await settle(page);
    return { page, context };
  };
  const where = async (locale, url, opts) => {
    const { page, context } = await visit(locale, url, opts);
    const result = at(page);
    await context.close();
    return result;
  };
  const ticket = "srs2endpointabcdefghijklmnop";
  const pages = ["/", "/app/", "/privacy/", "/licenses/", "/r/"];
  const idPages = pages.map((p) => "/id" + p);

  // No saved choice: an Indonesian browser moves from an English address; nobody else does.
  for (const p of pages) {
    const hash = p === "/r/" ? "#" + ticket : "";
    // On /r/ the page itself removes the ticket from the address bar once it has read it.
    check((await where("id-ID", p + hash)) === "/id" + p, `${label}: id-ID opens ${p} as /id${p}${hash ? " (the page read the ticket there)" : ""}`);
    check((await where("en-US", p + hash)) === p, `${label}: en-US stays on ${p}`);
    check((await where("id-ID", "/id" + p + hash)) === "/id" + p, `${label}: /id${p} does not move`);
  }
  check((await where("de-DE", "/")) === "/", `${label}: another language stays on English`);
  check((await where("id-ID", "/?x=1#top")) === "/id/?x=1#top", `${label}: query and hash are kept`);

  // The choice wins on every page, in both directions.
  for (const p of pages) {
    check((await where("id-ID", p, { saved: "en" })) === p, `${label}: saved English beats an Indonesian browser on ${p}`);
    check((await where("en-US", p, { saved: "id" })) === "/id" + p, `${label}: saved Indonesian beats an English browser on ${p}`);
    check((await where("id-ID", "/id" + p, { saved: "en" })) === p, `${label}: saved English moves /id${p} to ${p}`);
  }

  // id-ID that clicked English stays English on every page and after a reload.
  {
    const { page, context } = await visit("id-ID", "/");
    check(at(page) === "/id/", `${label}: starts on /id/`);
    const link = page.locator('a[data-lang="en"]').first();
    check((await link.textContent()).trim() === "English", `${label}: the link on the Indonesian page says English`);
    if (await link.isHidden()) await page.getByRole("button", { name: /menu|menu/i }).click();
    await link.click();
    await settle(page);
    check(at(page) === "/", `${label}: the click goes to English and stays`);
    await page.reload();
    await settle(page);
    check(at(page) === "/", `${label}: a reload keeps English`);
    for (const p of pages) {
      const { page: other } = await visit("id-ID", p, { context });
      check(at(other) === p, `${label}: after the click, ${p} stays English`);
      const there = other.locator('a[data-lang="id"]');
      check((await there.first().textContent()).trim() === "Bahasa Indonesia", `${label}: the link on ${p} says Bahasa Indonesia`);
      await other.close();
    }
    await context.close();
  }

  // Blocked storage: nothing moves at all, and a click on English cannot bounce back.
  for (const p of pages) {
    const hash = p === "/r/" ? "#" + ticket : "";
    check((await where("id-ID", p + hash, { blocked: true })) === p, `${label}: blocked storage, ${p} does not move`);
  }
  {
    const { page, context } = await visit("id-ID", "/id/", { blocked: true });
    const link = page.locator('a[data-lang="en"]').first();
    if (await link.isHidden()) await page.getByRole("button", { name: /menu/i }).click();
    await link.click();
    await settle(page);
    check(at(page) === "/", `${label}: blocked storage, the click on English stays on English`);
    await context.close();
  }

  // Fits at 360 px: no sideways scroll, and the link is inside the screen.
  for (const url of ["/app/", "/id/app/", "/r/", "/id/r/", "/privacy/", "/id/privacy/", "/licenses/", "/id/licenses/"]) {
    const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
    const link = page.locator("a[data-lang]").first();
    const box = await link.boundingBox();
    const wide = await page.evaluate(() => document.documentElement.scrollWidth);
    check(box && box.x >= 0 && box.x + box.width <= 360 && wide <= 360, `${label}: the language link fits at 360 px on ${url}`);
    await context.close();
  }
  await browser.close();
}

for (const [type, label] of [[chromium, "chromium"], [firefox, "firefox"], [webkit, "webkit"]].filter(([, l]) => !process.env.ONLY_BROWSER || l === process.env.ONLY_BROWSER)) {
  await run(type, label);
}
server.close();
if (failed) {
  console.log(`${failed} check(s) failed`);
  process.exit(1);
}
