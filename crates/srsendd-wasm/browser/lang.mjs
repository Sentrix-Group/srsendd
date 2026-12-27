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
    check((await page.locator(".lang-menu summary").textContent()).trim() === "ID" && (await link.textContent()).trim() === "English", `${label}: the menu on the Indonesian page shows ID and links to English`);
    if (await link.isHidden()) await page.locator(".lang-menu summary").click();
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
      // The menu: the pill says EN, the link is the name of the language.
      {
        const pill = (await other.locator(".lang-menu summary").textContent()).trim();
        check(pill === "EN" && (await there.first().textContent()).trim() === "Bahasa Indonesia", `${label}: the menu on ${p} shows EN and links to Bahasa Indonesia`);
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
    if (await link.isHidden()) await page.locator(".lang-menu summary").click();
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

  // The second hero button opens the web app and the first leads to the devices, on both
  // home pages, on a phone and on a desktop.
  for (const [url, home, saved] of [["/", "/", "en"], ["/id/", "/id/", "id"]]) {
    for (const [width, kind] of [[360, "phone"], [1280, "desktop"]]) {
      for (const which of ["hero", "devices"]) {
        const context = await browser.newContext({ locale: "en-US", viewport: { width, height: 800 } });
        await context.addInitScript((v) => { try { localStorage.setItem("lang", v); } catch (e) {} }, saved);
        const page = await context.newPage();
        const answers = [];
        page.on("response", (r) => { if (r.request().isNavigationRequest()) answers.push(r.status()); });
        await page.goto(origin + url);
        await settle(page);
        if (which === "hero") {
          await page.locator(".acts a.btn.line").click();
        } else {
          await page.locator(".acts a.btn:not(.line)").click();
        }
        await settle(page);
        if (which === "devices") {
          // The page scrolls smoothly: wait until the section has arrived, 24 px under the top.
          await page.waitForFunction(() => Math.abs(document.getElementById("devices").getBoundingClientRect().top - 24) < 4, null, { timeout: 8000 }).catch(() => {});
          const top = await page.evaluate(() => document.getElementById("devices").getBoundingClientRect().top);
          const boxes = await page.locator("#devices [role=tab]:visible").count();
          check(at(page) === home + "#devices" && Math.abs(top - 24) < 4 && boxes === 5, `${label}: the first hero button on ${url} at ${kind} width shows the devices (at ${at(page)}, section ${Math.round(top)} px from the top, ${boxes} boxes)`);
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
  // and the hero buttons and the button for the APK are inside the screen and 44 px high.
  for (const url of ["/", "/id/"]) {
    for (const width of [320, 400, 1280]) {
      const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
      await page.setViewportSize({ width, height: 800 });
      await page.waitForTimeout(150);
      const seen = await page.evaluate(() => {
        const shown = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0 && getComputedStyle(e).visibility !== "hidden"; };
        const items = [...document.querySelectorAll("header nav .logo, header nav .m, header .lang-menu summary")].filter(shown).map((e) => e.getBoundingClientRect());
        const mid = items.map((b) => b.y + b.height / 2);
        const inside = (sel) => [...document.querySelectorAll(sel)].every((e) => { const b = e.getBoundingClientRect(); return b.x >= 0 && b.right <= innerWidth && b.height >= 44; });
        return { items: items.length, spread: Math.max(...mid) - Math.min(...mid), wide: document.documentElement.scrollWidth, acts: document.querySelectorAll(".acts a").length === 2 && inside(".acts a"), get: inside("#p-android .get a.btn"), getHeight: document.querySelector("#p-android .get a.btn").getBoundingClientRect().height };
      });
      const want = width < 701 ? 2 : 7;
      check(seen.items === want && seen.spread < 12 && seen.wide <= width && seen.acts && seen.get && seen.getHeight >= 44,
        `${label}: home ${url} at ${width} px: ${seen.items} header items on one line (spread ${Math.round(seen.spread)} px), scroll ${seen.wide}, hero buttons inside ${seen.acts}, APK button inside ${seen.get} and ${Math.round(seen.getHeight)} px high`);
      if (process.env.SITE_SHOTS && label === "chromium") {
        const name = `${process.env.SITE_SHOTS}/home${url.startsWith("/id") ? "-id" : "-en"}-${width}`;
        await page.screenshot({ path: `${name}-top.png` });
        await page.locator("#p-android .get").scrollIntoViewIfNeeded();
        await page.screenshot({ path: `${name}-android.png` });
      }
      await context.close();
    }
  }

  // The language menu on a phone, on every page: tap targets of 44 px.
  for (const url of ["/", "/app/", "/r/", "/privacy/", "/licenses/", "/id/", "/id/app/", "/id/r/", "/id/privacy/", "/id/licenses/"]) {
    const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
    {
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
    }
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
        for (const [name, selector] of [["logo", ".brand, nav .logo"], ["about", "header .about"], ["switch", ".lang-menu summary"]]) {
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
        for (const sel of ["header .about", ".lang-menu summary"]) {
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

  // The footer: two columns of links on a phone, five on a wide screen, one link a line,
  // and never a page wider than the screen.
  for (const url of ["/", "/id/", "/privacy/", "/id/licenses/", "/app/", "/id/r/"]) {
    for (const width of [320, 360, 1280]) {
      const { page, context } = await visit("en-US", url, { saved: url.startsWith("/id") ? "id" : "en" });
      await page.setViewportSize({ width, height: 800 });
      await page.waitForTimeout(150);
      const seen = await page.evaluate(() => {
        const groups = [...document.querySelectorAll("footer .cols > div")].map((g) => g.getBoundingClientRect());
        return {
          groups: groups.length,
          columns: new Set(groups.map((g) => Math.round(g.x))).size,
          links: [...document.querySelectorAll("footer .cols a, footer .cols span")].every((item, i, all) => i === 0 || item.parentElement !== all[i - 1].parentElement || item.getBoundingClientRect().y > all[i - 1].getBoundingClientRect().y),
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
      check(seen.groups === 5 && seen.columns === (phone ? 2 : 5) && seen.links && seen.wide <= width && seen.small === 0,
        `${label}: footer of ${url} at ${width} px: ${seen.groups} groups in ${seen.columns} columns, one link a line ${seen.links}, scroll ${seen.wide}, links under 36 px ${seen.small}`);
      await context.close();
    }
  }

  // The home page with and without a script.
  for (const [url, id] of [["/", false], ["/id/", true]]) {
    // Without a script: every device shows, the boxes stay away, the mail address
    // stands where the form would be, and the share links are there.
    {
      const context = await browser.newContext({ locale: "en-US", viewport: { width: 1280, height: 800 }, javaScriptEnabled: false });
      const page = await context.newPage();
      await page.goto(origin + url);
      await settle(page);
      const seen = await page.evaluate(() => {
        const shown = (e) => e.getBoundingClientRect().height > 0;
        return {
          panels: [...document.querySelectorAll("#devices .panel")].filter(shown).length,
          boxes: [...document.querySelectorAll("#devices [role=tab]")].filter(shown).length,
          form: !!document.querySelector("form.mail") && shown(document.querySelector("form.mail")),
          mail: document.querySelector(".mail-plain a")?.getAttribute("href"),
          share: [...document.querySelectorAll(".share a, .share button")].filter(shown).length,
          themes: shown(document.querySelector("footer .switch")),
        };
      });
      check(seen.panels === 5 && seen.boxes === 0 && !seen.form && seen.mail === "mailto:hello@sentrixgroup.id" && seen.share === 6 && !seen.themes,
        `${label}: ${url} without a script: ${seen.panels} panels, ${seen.boxes} boxes, form shown ${seen.form}, address ${seen.mail}, ${seen.share} share links, theme switch ${seen.themes}`);
      await context.close();
    }
    const context = await browser.newContext({ locale: "en-US", viewport: { width: 1280, height: 800 }, colorScheme: "light", permissions: label === "chromium" ? ["clipboard-read", "clipboard-write"] : [] });
    await context.addInitScript((v) => { try { localStorage.setItem("lang", v); } catch (e) {} }, id ? "id" : "en");
    const page = await context.newPage();
    // The contact address is not asked in a test: each answer is made here.
    let answer = 200;
    const posted = [];
    await page.route("https://contact.srsendd.com/**", async (route) => {
      const request = route.request();
      if (request.method() === "OPTIONS") return route.fulfill({ status: 204, headers: { "access-control-allow-origin": "*", "access-control-allow-headers": "content-type", "access-control-allow-methods": "POST" } });
      posted.push(request.postDataJSON());
      await route.fulfill({ status: answer, headers: { "access-control-allow-origin": "*" }, contentType: "application/json", body: "{}" });
    });
    const errors = [];
    // The refusals below are made by this test: a browser logs them, the page does not.
    page.on("console", (m) => { if (m.type() === "error" && !/Failed to load resource/.test(m.text())) errors.push(m.text()); });
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(origin + url);
    await settle(page);
    await page.locator("#devices [role=tab]").first().waitFor();
    // The device boxes: one panel at a time, by click and by the arrow keys.
    const open = () => page.evaluate(() => [...document.querySelectorAll("#devices .panel")].filter((e) => !e.hidden).map((e) => e.id).join(","));
    const selected = () => page.evaluate(() => [...document.querySelectorAll("#devices [role=tab][aria-selected=true]")].map((e) => e.id).join(","));
    check((await open()) === "p-android" && (await selected()) === "t-android", `${label}: ${url} opens on the Android panel (${await open()})`);
    await page.locator("#t-web").click();
    check((await open()) === "p-web" && (await selected()) === "t-web", `${label}: a click on Web shows its panel alone (${await open()})`);
    // Safari does not move the focus to a button that is clicked: put it there.
    await page.locator("#t-web").focus();
    await page.keyboard.press("ArrowRight");
    const afterRight = `${await open()},${await page.evaluate(() => document.activeElement.id)}`;
    check(afterRight === "p-terminal,t-terminal", `${label}: the right arrow goes to Terminal and takes the focus (${afterRight})`);
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("ArrowLeft");
    check((await open()) === "p-windows", `${label}: the left arrow goes round to the last box (${await open()})`);
    await page.locator("#p-windows [data-go]").click();
    const went = `${await open()},${await page.evaluate(() => document.activeElement.id)}`;
    check(went === "p-terminal,t-terminal", `${label}: the button in the Windows panel opens Terminal (${went})`);
    // The pictures: the APK code and the screenshots load, each with its size.
    await page.locator("#t-android").click();
    const pictures = await page.evaluate(async () => {
      const all = [...document.querySelectorAll("#p-android img")];
      await Promise.all(all.map((i) => { i.loading = "eager"; return i.decode().catch(() => {}); }));
      return all.map((i) => i.naturalWidth > 0 && i.getAttribute("width") && i.alt.length > 5).join(",");
    });
    check(pictures === "true,true,true,true,true", `${label}: the code and the four screens of ${url} load (${pictures})`);
    // The theme switch: a choice shows the picture of that theme and is kept.
    const banners = () => page.evaluate(() => [...document.querySelectorAll(".hero .ban")].filter((e) => getComputedStyle(e).display !== "none").map((e) => e.classList.contains("d") ? "dark" : "light").join(","));
    check((await banners()) === "light", `${label}: a light system shows the light banner (${await banners()})`);
    await page.locator('footer [data-theme-value="dark"]').click();
    const dark = await page.evaluate(() => `${document.documentElement.dataset.theme},${localStorage.getItem("theme")},${getComputedStyle(document.body).backgroundColor}`);
    check(dark === "dark,dark,rgb(11, 11, 11)" && (await banners()) === "dark", `${label}: Dark is applied and kept (${dark}; banner ${await banners()})`);
    await page.locator('footer [data-theme-value="system"]').click();
    const system = await page.evaluate(() => `${document.documentElement.dataset.theme},${localStorage.getItem("theme")}`);
    check(system === "undefined,null" && (await banners()) === "light", `${label}: System follows the device again (${system})`);
    // The form is switched off in the content: the address stands there.
    const formOn = (await page.locator("form.mail").count()) > 0;
    if (!formOn) check((await page.locator(".mail-plain a").getAttribute("href")) === "mailto:hello@sentrixgroup.id", `${label}: ${url} shows the mail address in place of the form`);
    if (formOn) {
    // The form: nothing is sent without a message, a bad address is named.
    const said = page.locator("form.mail .st");
    await page.locator("form.mail button").click();
    check((await said.textContent()) === (id ? "Tulis pesannya dulu." : "Write your message first.") && posted.length === 0, `${label}: an empty message is not sent ("${await said.textContent()}")`);
    await page.locator("form.mail textarea").fill("Hello there");
    await page.locator("form.mail input[type=email]").fill("not an address");
    await page.locator("form.mail button").click();
    check((await said.textContent()) === (id ? "Alamat emailnya belum benar." : "That email address is not right yet.") && posted.length === 0, `${label}: a bad address is not sent ("${await said.textContent()}")`);
    // A refusal keeps what was typed and names the address as a link.
    await page.locator("form.mail input[type=email]").fill("a@example.com");
    await page.locator("form.mail .pick", { hasText: id ? "Ide" : "Idea" }).click();
    answer = 500;
    await page.locator("form.mail button").click();
    await page.locator("form.mail .st a").waitFor({ timeout: 5000 }).catch(() => {});
    const refused = await page.evaluate(() => ({ text: document.querySelector("form.mail .st").textContent, link: document.querySelector("form.mail .st a")?.getAttribute("href"), kept: document.querySelector("form.mail textarea").value, mail: document.querySelector("form.mail input[type=email]").value }));
    check(refused.text === (id ? "Belum terkirim. Coba lagi, atau tulis ke hello@sentrixgroup.id." : "Not sent. Try again, or write to hello@sentrixgroup.id.") && refused.link === "mailto:hello@sentrixgroup.id" && refused.kept === "Hello there" && refused.mail === "a@example.com",
      `${label}: a refusal on ${url} keeps the text and names the address ("${refused.text}", ${refused.link}, "${refused.kept}")`);
    answer = 429;
    await page.locator("form.mail button").click();
    await page.waitForFunction(() => !document.querySelector("form.mail button").disabled && !document.querySelector("form.mail .st a"), null, { timeout: 5000 }).catch(() => {});
    const busy = await page.evaluate(() => `${document.querySelector("form.mail .st").textContent}|${document.querySelector("form.mail textarea").value}`);
    check(busy === (id ? "Terlalu banyak pesan. Tunggu satu menit, lalu coba lagi.|Hello there" : "Too many messages. Wait a minute, then try again.|Hello there"), `${label}: too many messages says to wait and keeps the text (${busy})`);
    // A success: what was sent, the thanks, and an empty form.
    answer = 200;
    await page.locator("form.mail button").click();
    await page.waitForFunction(() => document.querySelector("form.mail textarea").value === "", null, { timeout: 5000 }).catch(() => {});
    const sent = posted.at(-1) ?? {};
    const done = await page.evaluate(() => `${document.querySelector("form.mail .st").textContent}|${document.querySelector("form.mail textarea").value}|${document.querySelector("form.mail input[type=email]").value}`);
    check(JSON.stringify(sent) === JSON.stringify({ topic: "idea", message: "Hello there", email: "a@example.com", website: "", lang: id ? "id" : "en" }) && posted.length === 3,
      `${label}: the form of ${url} posts its five fields (${JSON.stringify(sent)}, ${posted.length} posts)`);
    check(done === (id ? "Pesan terkirim. Terima kasih.||" : "Message sent. Thank you.||"), `${label}: after a success the form is empty and says thanks (${done})`);
    }
    // The share buttons: seven targets of 48 px, and the copy button copies the address.
    const targets = await page.evaluate(() => [...document.querySelectorAll(".share a, .share button")].map((e) => e.getBoundingClientRect()).filter((b) => b.width >= 48 && b.height >= 48).length);
    check(targets === 7, `${label}: ${targets} share buttons of 48 px on ${url}`);
    if (label === "chromium") {
      await page.locator(".share button[data-copy]").click();
      await page.waitForTimeout(200);
      const copied = await page.evaluate(async () => `${await navigator.clipboard.readText()}|${document.querySelector(".help .said").textContent}`);
      check(copied === (id ? "https://srsendd.com/id/|Tautan tersalin" : "https://srsendd.com/|Link copied"), `${label}: the copy button copies the address and says so (${copied})`);
    }
    check(errors.length === 0, `${label}: ${url} logs no error (${errors.slice(0, 2).join(" | ")})`);
    await context.close();
  }

  // A link opened on an Android phone asks first: the app, the nightly app or the browser.
  // The ticket here is made up: nothing is dialled until the person chooses the browser.
  {
    const ticket = "srs2endpoint" + "abcdefghijklmnopqrstuvwxyz234567".repeat(6);
    const phone = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
    for (const [url, id] of [["/r/", false], ["/id/r/", true]]) {
      const context = await browser.newContext({ locale: "en-US", viewport: { width: 390, height: 800 }, userAgent: phone });
      await context.addInitScript((v) => { try { localStorage.setItem("lang", v); } catch (e) {} }, id ? "id" : "en");
      const page = await context.newPage();
      await page.goto(`${origin}${url}#${ticket}`);
      await page.locator("[data-choice]").waitFor({ timeout: 10000 }).catch(() => {});
      const seen = await page.evaluate(() => ({
        address: location.href,
        texts: [...document.querySelectorAll("[data-choice] a, [data-choice] button")].map((e) => e.textContent),
        links: [...document.querySelectorAll("[data-choice] a")].map((e) => e.getAttribute("href")),
        heights: [...document.querySelectorAll("[data-choice] a, [data-choice] button")].map((e) => Math.round(e.getBoundingClientRect().height)),
        status: document.querySelectorAll("[role=status]").length,
      }));
      const fallback = encodeURIComponent(`https://srsendd.com/${id ? "id/" : ""}#devices`);
      const want = ["id.sentrixgroup.srsendd", "id.sentrixgroup.srsendd.nightly"].map((name) => `intent://srsendd.com/r/#${ticket}#Intent;scheme=https;package=${name};S.browser_fallback_url=${fallback};end`);
      check(JSON.stringify(seen.texts) === JSON.stringify(id ? ["Buka di srsendd", "Lanjut di browser", "Buka di srsendd Nightly"] : ["Open in srsendd", "Continue in the browser", "Open in srsendd Nightly"]),
        `${label}: ${url} on Android offers the app, the browser and the nightly app (${seen.texts.join(" | ")})`);
      check(JSON.stringify(seen.links) === JSON.stringify(want), `${label}: the two app links of ${url} carry the ticket in front of the last # (${seen.links.map((l) => l.replace(ticket, "<ticket>")).join(" , ")})`);
      // Android cuts the address at its last "#": what is in front of it is the link, whole.
      const cut = seen.links.map((l) => l.slice(0, l.lastIndexOf("#")).replace(/^intent:/, "https:"));
      check(cut.every((l) => l === `https://srsendd.com/r/#${ticket}`) && seen.links.every((l) => !decodeURIComponent(l.slice(l.lastIndexOf("#"))).includes("srs2endpoint")),
        `${label}: cut at the last # the address is the link, and the address to fall back to has no ticket`);
      check(!seen.address.includes("#") && seen.status === 0, `${label}: the ticket left the address bar and nothing connects before a choice (${seen.address.replace(origin, "")}, ${seen.status})`);
      check(seen.heights.every((h) => h >= 44), `${label}: the three choices are tall enough to tap (${seen.heights.join(", ")})`);
      await page.locator("[data-choice] button").click();
      await page.locator("[role=status], [role=alert], .problem").first().waitFor({ timeout: 10000 }).catch(() => {});
      const after = await page.evaluate(() => document.querySelectorAll("[data-choice]").length);
      check(after === 0, `${label}: "Continue in the browser" on ${url} leaves the question and connects`);
      await context.close();
    }
    // Any other device connects at once, as before.
    const context = await browser.newContext({ locale: "en-US", viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    await page.goto(`${origin}/r/#${ticket}`);
    await page.locator("[role=status], [role=alert], .problem").first().waitFor({ timeout: 10000 }).catch(() => {});
    const asked = await page.evaluate(() => `${document.querySelectorAll("[data-choice]").length},${location.hash}`);
    check(asked === "0,", `${label}: a computer is not asked and connects at once (${asked})`);
    await context.close();
    // The form on an Android phone is not a link: it connects without the question.
    const typed = await browser.newContext({ locale: "en-US", viewport: { width: 390, height: 800 }, userAgent: phone });
    const form = await typed.newPage();
    await form.goto(`${origin}/r/`);
    await form.locator("#ticket").fill(ticket);
    await form.locator("form button[type=submit]").click();
    await form.locator("[role=status], [role=alert], .problem").first().waitFor({ timeout: 10000 }).catch(() => {});
    check((await form.evaluate(() => document.querySelectorAll("[data-choice]").length)) === 0, `${label}: a ticket typed on Android connects without the question`);
    await typed.close();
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
