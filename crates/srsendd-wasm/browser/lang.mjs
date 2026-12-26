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
    check((await link.textContent()).trim() === "EN" && (await link.getAttribute("aria-label")) === "English", `${label}: the link on the Indonesian page is EN, named English`);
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
      // The app pages have the menu: the pill says EN, the link is the name of the language.
      if (p === "/app/" || p === "/r/") {
        const pill = (await other.locator(".lang-menu summary").textContent()).trim();
        check(pill === "EN" && (await there.first().textContent()).trim() === "Bahasa Indonesia", `${label}: the menu on ${p} shows EN and links to Bahasa Indonesia`);
      } else {
        check((await there.first().textContent()).trim() === "ID" && (await there.first().getAttribute("aria-label")) === "Bahasa Indonesia", `${label}: the link on ${p} is ID, named Bahasa Indonesia`);
      }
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
    // In the menu of an app page: the pill fits, and so does the open list with the link.
    const pill = page.locator(".lang-menu summary");
    let pillFits = true;
    if (await pill.count()) {
      const b = await pill.boundingBox();
      pillFits = b && b.x >= 0 && b.x + b.width <= 360;
      await pill.click();
    }
    const box = await link.boundingBox();
    const wide = await page.evaluate(() => document.documentElement.scrollWidth);
    check(pillFits && box && box.x >= 0 && box.x + box.width <= 360 && wide <= 360, `${label}: the language link fits at 360 px on ${url}`);
    await context.close();
  }

  // The hero button opens the web app and the nav button leads to the downloads, on both
  // home pages, on a phone and on a desktop.
  for (const [url, home, saved] of [["/", "/", "en"], ["/id/", "/id/", "id"]]) {
    for (const [width, kind] of [[360, "phone"], [1280, "desktop"]]) {
      for (const which of ["hero", "nav"]) {
        const context = await browser.newContext({ locale: "en-US", viewport: { width, height: 800 } });
        await context.addInitScript((v) => { try { localStorage.setItem("lang", v); } catch (e) {} }, saved);
        const page = await context.newPage();
        const answers = [];
        page.on("response", (r) => { if (r.request().isNavigationRequest()) answers.push(r.status()); });
        await page.goto(origin + url);
        await settle(page);
        if (which === "hero") {
          await page.locator(".hero-links a.cta-solid").click();
        } else {
          if (!(await page.locator("#menu a.pill-solid").isVisible())) await page.getByRole("button", { name: /menu/i }).click();
          await page.locator("#menu a.pill-solid").click();
        }
        await settle(page);
        if (which === "nav") {
          // The page scrolls smoothly: wait until the section has arrived.
          await page.waitForFunction(() => Math.abs(document.getElementById("cli").getBoundingClientRect().top) < 4, null, { timeout: 8000 }).catch(() => {});
          const top = await page.evaluate(() => document.getElementById("cli").getBoundingClientRect().top);
          const links = await page.locator("#cli .downloads a").count();
          check(at(page) === home + "#cli" && Math.abs(top) < 4 && links >= 4, `${label}: the nav button on ${url} at ${kind} width shows the downloads (at ${at(page)}, section ${Math.round(top)} px from the top, ${links} links)`);
          await context.close();
          continue;
        }
        const want = home + "app/";
        check(at(page) === want && !answers.includes(404), `${label}: the ${which} button on ${url} at ${kind} width lands on ${want} (got ${at(page)})`);
        check((await page.locator("#screen, .tabs").count()) > 0 && (await page.locator("h1").first().textContent()).trim().length > 0, `${label}: ${want} is a working app page after the ${which} button`);
        await context.close();
      }
    }
  }

  // The home page at 320, 400 and 1280 px: the header is one line, nothing scrolls sideways,
  // and the note under the hero buttons and the Android download button are inside the screen.
  for (const url of ["/", "/id/"]) {
    for (const width of [320, 400, 1280]) {
      const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
      await page.setViewportSize({ width, height: 800 });
      await page.waitForTimeout(150);
      const seen = await page.evaluate(() => {
        const shown = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0 && getComputedStyle(e).visibility !== "hidden"; };
        const items = [...document.querySelectorAll(".header .brand, .header .menu-button, .header .nav > a, .header .lang-switch")].filter(shown).map((e) => e.getBoundingClientRect());
        const mid = items.map((b) => b.y + b.height / 2);
        const inside = (sel) => { const b = document.querySelector(sel).getBoundingClientRect(); return b.x >= 0 && b.right <= innerWidth && b.height > 0; };
        return { items: items.length, spread: Math.max(...mid) - Math.min(...mid), wide: document.documentElement.scrollWidth, note: inside(".hero-note"), get: inside(".android-get a"), getHeight: document.querySelector(".android-get a").getBoundingClientRect().height };
      });
      check(seen.items >= 2 && seen.spread < 12 && seen.wide <= width && seen.note && seen.get && seen.getHeight >= 44,
        `${label}: home ${url} at ${width} px: ${seen.items} header items on one line (spread ${Math.round(seen.spread)} px), scroll ${seen.wide}, note inside ${seen.note}, Android button inside ${seen.get} and ${Math.round(seen.getHeight)} px high`);
      if (process.env.SITE_SHOTS && label === "chromium") {
        const name = `${process.env.SITE_SHOTS}/home${url.startsWith("/id") ? "-id" : "-en"}-${width}`;
        await page.screenshot({ path: `${name}-top.png` });
        await page.locator("#android").scrollIntoViewIfNeeded();
        await page.locator(".android-get").scrollIntoViewIfNeeded();
        await page.screenshot({ path: `${name}-android.png` });
        if (width < 600 && (await page.locator(".menu-button").isVisible())) {
          await page.evaluate(() => scrollTo(0, 0));
          await page.locator(".menu-button").click();
          await page.screenshot({ path: `${name}-menu.png` });
        }
      }
      await context.close();
    }
  }

  // The switch on a phone: ID | EN in that order on every page, tap targets of 44 px.
  for (const url of ["/", "/app/", "/r/", "/privacy/", "/licenses/", "/id/", "/id/app/", "/id/r/", "/id/privacy/", "/id/licenses/"]) {
    const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
    if (url.includes("/app/") || url.includes("/r/")) {
      // The menu: a pill with the code of this language, closed at first. Open, it
      // lists English and then Bahasa Indonesia; one is the link, of at least 44 px.
      const here = url.startsWith("/id") ? "ID" : "EN";
      const pill = page.locator(".lang-menu summary");
      const closed = (await page.locator("a[data-lang]").isHidden()) && (await pill.textContent()).trim() === here;
      const p = await pill.boundingBox();
      await pill.click();
      const names = (await page.locator(".lang-menu li").allTextContents()).join(", ");
      const current = (await page.locator('.lang-menu [aria-current="true"]').textContent()).trim();
      const b = await page.locator("a[data-lang]").boundingBox();
      check(closed && names === "English, Bahasa Indonesia" && current === (here === "ID" ? "Bahasa Indonesia" : "English"), `${label}: the menu on ${url} shows ${here} and lists English, Bahasa Indonesia (${names}; now ${current})`);
      check((await page.locator("a[data-lang]").count()) === 1 && b && b.width >= 43.9 && b.height >= 43.9 && p && p.width >= 43.9 && p.height >= 43.9, `${label}: one language link and a pill of at least 44 px on ${url}`);
      await page.keyboard.press("Escape");
      check(await page.locator("a[data-lang]").isHidden(), `${label}: Escape closes the menu on ${url}`);
      await pill.click();
      await page.mouse.click(8, 400);
      check(await page.locator("a[data-lang]").isHidden(), `${label}: a click outside closes the menu on ${url}`);
      await context.close();
      continue;
    }
    const now = page.locator('.lang-switch [aria-current="true"]');
    const go = page.locator("a[data-lang]");
    if (await go.isHidden()) await page.getByRole("button", { name: /menu/i }).click();
    const [a, b] = [await now.boundingBox(), await go.boundingBox()];
    const order = a && b ? (a.x < b.x ? (await now.textContent()) + (await go.textContent()) : (await go.textContent()) + (await now.textContent())) : "?";
    check(order === "IDEN", `${label}: the switch reads ID | EN on ${url}`);
    check((await page.locator("a[data-lang]").count()) === 1 && b && b.width >= 43.9 && b.height >= 43.9, `${label}: one language link of at least 44 px on ${url}`);
    await context.close();
  }

  // The header at 320, 360 and 412 px, at normal and at 130% text size: the logo, the About
  // link and the switch stay on one line, 12 px apart, and nothing scrolls sideways.
  for (const url of ["/app/", "/id/app/", "/r/", "/id/r/", "/", "/id/", "/privacy/", "/id/privacy/", "/licenses/", "/id/licenses/"]) {
    for (const width of [320, 360, 412]) {
      for (const text of [100, 130]) {
        const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
        await page.setViewportSize({ width, height: 800 });
        if (text !== 100) await page.evaluate((t) => document.documentElement.style.setProperty("font-size", t + "%", "important"), text);
        await page.waitForTimeout(150);
        const boxes = {};
        for (const [name, selector] of [["logo", ".brand"], ["about", ".about"], ["switch", ".lang-switch, .lang-menu summary"], ["menu", ".menu-button"]]) {
          const item = page.locator(selector).first();
          if ((await item.count()) && (await item.isVisible())) boxes[name] = await item.boundingBox();
        }
        const names = Object.keys(boxes);
        const sorted = names.sort((x, y) => boxes[x].x - boxes[y].x);
        const where = `${label}: header of ${url} at ${width} px, text ${text}%`;
        const gaps = sorted.slice(1).map((n, i) => boxes[n].x - (boxes[sorted[i]].x + boxes[sorted[i]].width));
        const oneLine = names.every((n) => Math.abs(boxes[n].y + boxes[n].height / 2 - (boxes[names[0]].y + boxes[names[0]].height / 2)) < 12);
        const inside = names.every((n) => boxes[n].x >= 0 && boxes[n].x + boxes[n].width <= width);
        const wide = await page.evaluate(() => document.documentElement.scrollWidth);
        const taps = [];
        for (const sel of [".about", ".lang-switch .lang-now", ".lang-switch .lang-go", ".lang-menu summary"]) {
          const item = page.locator(sel).first();
          if ((await item.count()) && (await item.isVisible())) { const b = await item.boundingBox(); taps.push(b.width >= 43.9 && b.height >= 43.9); }
        }
        // 11.9, as 43.9 stands for 44 above: Firefox places boxes on fractions of a pixel, and 247.2 - 235.2 is a hair under 12.
        check(names.length >= 2 && gaps.every((g) => g >= 11.9) && oneLine && inside && wide <= width && taps.every(Boolean),
          `${where}: ${names.join(", ")} gaps ${gaps.map((g) => Math.round(g)).join("/")} px, one line ${oneLine}, scroll ${wide}, taps ok ${taps.every(Boolean)}`);
        await context.close();
      }
    }
  }

  // The footer and the comparison: two columns of footer groups and one card per tool on a
  // phone, four columns and a table on a wide screen, and never a page wider than the screen.
  for (const url of ["/", "/id/", "/privacy/", "/id/licenses/", "/app/", "/id/r/"]) {
    for (const width of [320, 360, 1280]) {
      const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
      await page.setViewportSize({ width, height: 800 });
      await page.waitForTimeout(150);
      const seen = await page.evaluate(() => {
        const groups = [...document.querySelectorAll(".footer-group")].map((g) => g.getBoundingClientRect());
        const head = document.querySelector(".table-box thead");
        return {
          groups: groups.length,
          columns: new Set(groups.map((g) => Math.round(g.x))).size,
          links: [...document.querySelectorAll(".footer-group li")].every((li, i, all) => i === 0 || li.parentElement !== all[i - 1].parentElement || li.getBoundingClientRect().y > all[i - 1].getBoundingClientRect().y),
          head: head ? getComputedStyle(head).display : null,
          labels: [...document.querySelectorAll(".table-box tbody td")].map((td) => getComputedStyle(td, "::before").content),
          wide: document.documentElement.scrollWidth,
          small: [...document.querySelectorAll("footer a[href]")].filter((e) => e.getBoundingClientRect().height < 36).length,
          // The one row footer of an app page: its line and its four links.
          row: [...document.querySelectorAll(".app-footer p, .app-footer li a")].map((e) => e.getBoundingClientRect()),
        };
      });
      const phone = width < 600;
      if (url.includes("/app/") || url.includes("/r/")) {
        const rows = new Set(seen.row.map((b) => Math.round(b.y))).size;
        const inside = seen.row.every((b) => b.x >= 0 && b.right <= width && b.height >= 44);
        check(seen.groups === 0 && seen.row.length === 5 && inside && (phone || rows === 1) && seen.wide <= width && seen.small === 0,
          `${label}: footer of ${url} at ${width} px: the line and 4 links (${seen.row.length - 1}) of 44 px inside the screen ${inside}, in ${rows} row(s), scroll ${seen.wide}, links under 36 px ${seen.small}`);
        await context.close();
        continue;
      }
      check(seen.groups === 4 && seen.columns === (phone ? 2 : 4) && seen.links && seen.wide <= width && seen.small === 0,
        `${label}: footer of ${url} at ${width} px: ${seen.groups} groups in ${seen.columns} columns, one link a line ${seen.links}, scroll ${seen.wide}, links under 36 px ${seen.small}`);
      if (seen.head !== null) {
        const cards = seen.head === "none" && seen.labels.length === 16 && seen.labels.every((l) => l !== "none" && l.length > 2);
        const table = seen.head !== "none" && seen.labels.every((l) => l === "none");
        check(phone ? cards : table, `${label}: comparison of ${url} at ${width} px is ${phone ? "cards with the column names" : "a table"} (head ${seen.head})`);
      }
      await context.close();
    }
  }

  // The licence page: a list of packages, one text at a time. With no script a name
  // still opens its text; with the script a search narrows the list.
  for (const url of ["/licenses/", "/id/licenses/"]) {
    for (const script of [false, true]) {
      const context = await browser.newContext({ locale: "en-US", viewport: { width: 360, height: 800 }, javaScriptEnabled: script });
      const page = await context.newPage();
      await page.goto(origin + url);
      await settle(page);
      const how = `${label}: ${url} ${script ? "with" : "without"} a script`;
      const rows = page.locator("#licence-list li");
      const texts = page.locator(".licence-text");
      const shown = () => texts.evaluateAll((all) => all.filter((e) => getComputedStyle(e).display !== "none").map((e) => e.id));
      const total = await rows.count();
      check(total > 100 && (await shown()).length === 0, `${how}: ${total} packages and no text open`);
      const iroh = page.locator("#licence-list a.licence-name", { hasText: /^iroh$/ });
      const target = (await iroh.getAttribute("href")).slice(1);
      const box = await iroh.boundingBox();
      check(box && box.height >= 36, `${how}: the name is a target of at least 36 px (${box && Math.round(box.height)})`);
      await iroh.click();
      await page.waitForTimeout(150);
      const open = await shown();
      const body = open.length === 1 ? await page.locator(`#${open[0]} pre`).textContent() : "";
      check(open.length === 1 && open[0] === target && body.length > 500 && /license/i.test(body), `${how}: iroh opens its text alone (${open.join(",")})`);
      await page.locator(`#${target} a[href="#packages"]`).click();
      await page.waitForTimeout(150);
      check((await shown()).length === 0 && (await rows.first().isVisible()), `${how}: back to the list closes the text`);
      const wide = await page.evaluate(() => document.documentElement.scrollWidth);
      check(wide <= 360, `${how}: no sideways scroll at 360 px (${wide})`);
      const field = page.locator("#licence-search");
      if (!script) {
        check(await field.isHidden(), `${how}: no search field that would do nothing`);
      } else {
        const visible = () => rows.evaluateAll((all) => all.filter((e) => !e.hidden).length);
        await field.fill("IROH");
        const some = await visible();
        check(some >= 1 && some < 20 && (await page.locator("#licence-none").isHidden()), `${how}: "IROH" leaves ${some} packages`);
        await field.fill("no such package");
        check((await visible()) === 0 && (await page.locator("#licence-none").isVisible()), `${how}: a search with no match says so`);
        await field.fill("");
        check((await visible()) === total, `${how}: an empty search shows all again`);
        const b = await field.boundingBox();
        check(b && b.height >= 43.9, `${how}: the search field is at least 44 px high`);
      }
      if (process.env.LICENCE_SHOTS && label === "chromium") {
        const name = `${process.env.LICENCE_SHOTS}/web${url.startsWith("/id") ? "-id" : "-en"}`;
        if (script) {
          await page.screenshot({ path: `${name}-list.png` });
          await field.fill("iroh");
          await page.screenshot({ path: `${name}-search.png` });
          await iroh.click();
          await page.waitForTimeout(150);
          await page.screenshot({ path: `${name}-text.png` });
        } else {
          await page.screenshot({ path: `${name}-list-no-script.png` });
        }
      }
      await context.close();
    }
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
