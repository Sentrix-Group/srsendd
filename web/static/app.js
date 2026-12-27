// The receive screen of the web app.
//
// The ticket is read from the URL fragment and removed from the address bar at
// once. It is never sent anywhere except to the engine, which dials the sender
// through a relay. Nothing is stored before the person presses Accept.
import { SEGMENTS, T, base, deviceName, el, findTicket, focusFirst, keepAwake, loadEngine, mark, meter, row, screen, show, size } from "./ui.js";
import { sendScreen } from "./send.js";

// ---------------------------------------------------------------- the form

function form(problem) {
  const input = el("input", {
    id: "ticket",
    name: "ticket",
    type: "text",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: T("ticket_placeholder"),
    "aria-describedby": problem ? "problem hint" : "hint",
    "data-focus": true,
  });
  const submit = (event) => {
    event.preventDefault();
    const ticket = findTicket(input.value);
    if (ticket) connect(ticket);
    else form(T("bad_ticket"));
  };
  show(
    el(
      "form",
      { class: "stack", onsubmit: submit, "data-idle": true },
      el("label", { for: "ticket", class: "strong" }, T("ticket_label")),
      input,
      problem ? el("p", { id: "problem", class: "problem", role: "alert" }, problem) : null,
      el("p", { id: "hint", class: "muted" }, T("ticket_hint")),
      el("button", { type: "submit", class: "button solid" }, T("connect")),
    ),
  );
  focusFirst();
}

// ---------------------------------------------------- the app or the browser

// The address that opens a link in an Android app: Android cuts it at the last
// "#", so the ticket stays whole in front of it. If that app is not on the
// phone, the browser goes to the page with the downloads, which never holds
// the ticket.
const appAddress = (ticket, name) =>
  `intent://srsendd.com/r/#${ticket}#Intent;scheme=https;package=${name};S.browser_fallback_url=${encodeURIComponent(
    `https://srsendd.com/${document.documentElement.lang === "id" ? "id/" : ""}#devices`,
  )};end`;

// On an Android phone the app may be there, and it can connect directly: ask
// before this page connects. The two links are opened by the person's tap.
function choose(ticket) {
  show(
    el(
      "div",
      { class: "stack", "data-choice": true },
      el("p", { class: "strong" }, T("open_title")),
      el("p", { class: "muted" }, T("open_note")),
      el("a", { class: "button solid", href: appAddress(ticket, "id.sentrixgroup.srsendd"), "data-focus": true }, T("open_app")),
      el("button", { type: "button", class: "button", onclick: () => connect(ticket) }, T("open_browser")),
      el("a", { class: "other", href: appAddress(ticket, "id.sentrixgroup.srsendd.nightly") }, T("open_nightly")),
    ),
  );
  focusFirst();
}

// -------------------------------------------------------------- connecting

async function connect(ticket) {
  show(el("div", { class: "lines", role: "status" }, el("div", {}, T("connecting"))));
  let receiver;
  let kept;
  try {
    const { Receiver, Kept } = await loadEngine();
    // Names this tab to the sender for the whole transfer, also when it dials again.
    kept = new Kept();
    receiver = await Receiver.connect(ticket, deviceName(), kept.share());
    // For tests and for support: what the two ends agreed for encryption.
    document.body.dataset.negotiated = receiver.negotiated();
  } catch (error) {
    return failed(error);
  }
  offer(receiver, ticket, kept);
}

function failed(error) {
  const message = String(error?.message ?? error);
  show(
    el(
      "div",
      { class: "stack", role: "alert", "data-idle": true },
      el("div", { class: "lines" }, el("div", { class: "bad strong" }, T("stopped")), el("div", {}, message)),
      el("button", { type: "button", class: "button solid", onclick: () => form(), "data-focus": true }, T("again")),
    ),
  );
  focusFirst();
}

// ------------------------------------------------------------------- offer

async function room(total) {
  try {
    const { quota, usage } = await navigator.storage.estimate();
    if (quota != null && usage != null) return { free: quota - usage, enough: total <= quota - usage };
  } catch {}
  return { free: null, enough: true };
}

function offer(receiver, ticket, kept) {
  const items = [...receiver.offer()];
  const files = items.filter((i) => i.kind === "file");
  const total = receiver.total_bytes();
  const texts = items.filter((i) => i.kind === "text");
  const lines = [
    el("div", {}, T("connected")),
    el("div", {}, T("path")),
    el("div", { class: "gap" }),
    el("div", { class: "strong" }, T("offer")),
  ];
  // What the sender calls itself. Anybody can claim any name.
  const from = receiver.peer();
  if (from) lines.push(row(T("from"), from));
  if (files.length) lines.push(row(T("files"), files.length), row(T("size"), size(total)));
  if (texts.length) lines.push(row(T("texts"), texts.length));
  const list = el("ul", { class: "items", "aria-label": T("offer") });
  const width = Math.max(0, ...files.map((f) => f.path.length));
  for (const item of items.slice(0, 200)) {
    const text =
      item.kind === "file"
        ? `${item.path.padEnd(width)}  ${size(item.size)}`
        : item.kind === "folder"
          ? `${item.path}/`
          : T("a_text");
    list.append(el("li", {}, text));
  }
  if (items.length > 200) list.append(el("li", { class: "muted" }, T("more", { n: items.length - 200 })));
  lines.push(list, el("div", { class: "gap" }));

  const roomy = el("p", { class: "problem", role: "alert", hidden: true });
  const decline = el("button", { type: "button", class: "button", onclick: () => no() }, el("kbd", {}, "N"), " ", T("decline"));
  const accept = el(
    "button",
    { type: "button", class: "button solid", "data-focus": true, onclick: () => yes() },
    el("kbd", {}, "Y"),
    " ",
    T("accept"),
  );
  show(
    el("div", { class: "lines" }, ...lines, el("div", {}, T("question"))),
    roomy,
    el("div", { class: "buttons" }, decline, accept),
  );
  focusFirst();

  const no = async () => {
    stopKeys();
    show(el("div", { class: "lines" }, el("div", {}, T("declined"))), restart());
    await receiver.decline().catch(() => {});
  };
  const yes = async () => {
    // A save dialog needs the press itself, so the place is chosen before
    // anything else is awaited.
    let sink;
    try {
      sink = await chooseSink(files, texts.length > 0 && files.length === 0);
    } catch (error) {
      if (error?.name === "AbortError") {
        roomy.hidden = false;
        roomy.textContent = T("no_place");
        return;
      }
      return failed(error);
    }
    if (sink.kind === "opfs") {
      const { free, enough } = await room(total);
      if (!enough) {
        sink.close();
        roomy.hidden = false;
        roomy.textContent = T("low_room", { free: size(free), need: size(total) });
        return;
      }
    }
    stopKeys();
    transfer(receiver, items, total, sink, ticket, kept);
  };
  const keys = (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || event.target.closest?.("input, textarea")) return;
    if (event.key === "n" || event.key === "N") no();
    else if (event.key === "y" || event.key === "Y") yes();
  };
  const stopKeys = () => document.removeEventListener("keydown", keys);
  document.addEventListener("keydown", keys);
}

const restart = () =>
  el("div", { class: "buttons", "data-idle": true }, el("button", { type: "button", class: "button solid", onclick: () => form(), "data-focus": true }, T("again")));

// ------------------------------------------------------------------- sinks

// Where verified bytes go. Each sink has begin, chunk and end for the engine,
// plus `done()` for the result list and `discard()` when something went wrong.

async function chooseSink(files, textOnly) {
  if (textOnly) return new NoSink();
  if (files.length === 1 && window.showSaveFilePicker) {
    const handle = await window.showSaveFilePicker({ suggestedName: base(files[0].path) });
    return new FileSink(handle);
  }
  if (window.showDirectoryPicker) {
    const dir = await window.showDirectoryPicker({ mode: "readwrite" });
    return new DirectorySink(dir);
  }
  return new OpfsSink();
}

class NoSink {
  kind = "none";
  async begin() {}
  async chunk() {}
  async end() {}
  async done() {
    return [];
  }
  async discard() {}
  close() {}
}

class FileSink {
  kind = "file";
  constructor(handle) {
    this.handle = handle;
  }
  async begin() {
    this.writable = await this.handle.createWritable();
  }
  async chunk(_, data) {
    await this.writable.write(data);
  }
  async end() {
    await this.writable.close();
    this.writable = null;
  }
  async done() {
    return [{ name: this.handle.name, where: T("where_picked") }];
  }
  async discard() {
    await this.writable?.abort().catch(() => {});
  }
  close() {}
}

class DirectorySink {
  kind = "directory";
  names = [];
  constructor(dir) {
    this.dir = dir;
  }
  async begin(index, path) {
    let dir = this.dir;
    const parts = path.split("/").filter(Boolean);
    let name = parts.pop();
    for (const part of parts) dir = await dir.getDirectoryHandle(part, { create: true });
    // An existing file is never replaced.
    const dot = name.lastIndexOf(".");
    const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
    for (let n = 1; ; n++) {
      try {
        await dir.getFileHandle(name);
        name = `${stem} (${n})${ext}`;
      } catch (error) {
        if (error?.name === "NotFoundError") break;
        throw error;
      }
    }
    const handle = await dir.getFileHandle(name, { create: true });
    this.names.push(`${parts.length ? parts.join("/") + "/" : ""}${name}`);
    this.current = await handle.createWritable();
  }
  async chunk(_, data) {
    await this.current.write(data);
  }
  async end() {
    await this.current.close();
    this.current = null;
  }
  async done() {
    return this.names.map((name) => ({ name, where: T("where_picked") }));
  }
  async discard() {
    await this.current?.abort().catch(() => {});
  }
  close() {}
}

// Deletes what closed tabs left in private storage: a session folder whose
// tab no longer holds its lock. Folders of tabs that are still open stay.
async function sweep() {
  try {
    if (!navigator.locks || !navigator.storage?.getDirectory) return;
    const top = await navigator.storage.getDirectory();
    const root = await top.getDirectoryHandle("srsendd-receive");
    const { held } = await navigator.locks.query();
    const alive = new Set(held.map((l) => l.name));
    for await (const [name] of root.entries()) {
      if (!alive.has(`srsendd-session-${name}`)) await root.removeEntry(name, { recursive: true }).catch(() => {});
    }
  } catch {
    // Nothing was ever stored here, or the browser cannot list it.
  }
}
sweep();

// Private browser storage, written by a worker; the person then saves each
// file with a download link, and what is left is deleted.
class OpfsSink {
  kind = "opfs";
  session = crypto.randomUUID();
  waiting = new Map();
  count = 0;
  paths = new Map();
  constructor() {
    // The session is alive while this tab holds its lock; a tab that starts
    // later can then tell what an earlier, closed tab left behind.
    navigator.locks?.request(`srsendd-session-${this.session}`, () => new Promise(() => {}));
    this.worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });
    this.worker.onmessage = ({ data }) => {
      const wait = this.waiting.get(data.id);
      if (data.progress !== undefined) return wait?.progress?.(data.progress);
      this.waiting.delete(data.id);
      if (data.error) wait.reject(new Error(data.error));
      else wait.resolve();
    };
  }
  call(message, transfer = [], progress = null) {
    return new Promise((resolve, reject) => {
      const id = ++this.count;
      this.waiting.set(id, { resolve, reject, progress });
      this.worker.postMessage({ ...message, id, session: this.session }, transfer);
    });
  }
  async begin(index, path) {
    this.paths.set(index, path);
    await this.call({ op: "begin", index, path });
  }
  async chunk(index, data) {
    // The engine hands over a copy it will not touch again.
    await this.call({ op: "chunk", index, data: data.buffer }, [data.buffer]);
  }
  async end(index) {
    await this.call({ op: "end", index });
  }
  async done() {
    const top = await navigator.storage.getDirectory();
    const root = await top.getDirectoryHandle("srsendd-receive");
    const session = await (await root.getDirectoryHandle(this.session)).getDirectoryHandle("files");
    const out = [];
    for (const path of this.paths.values()) {
      let dir = session;
      const parts = path.split("/").filter(Boolean);
      const name = parts.pop();
      for (const part of parts) dir = await dir.getDirectoryHandle(part);
      const file = await (await dir.getFileHandle(name)).getFile();
      out.push({ name: path, url: URL.createObjectURL(file), download: name, size: file.size });
    }
    return out;
  }
  // All the files in one zip, with their folders, written in the same private
  // storage. Resolves to a File, which a link can then save.
  async zip(progress) {
    const files = [...this.paths.values()].map((path) => ({ path }));
    await this.call({ op: "zip", files }, [], progress);
    const top = await navigator.storage.getDirectory();
    const dir = await (await (await top.getDirectoryHandle("srsendd-receive")).getDirectoryHandle(this.session)).getDirectoryHandle("zip");
    return (await dir.getFileHandle("srsendd.zip")).getFile();
  }
  async discard() {
    await this.call({ op: "clear" }).catch(() => {});
    this.worker.terminate();
  }
  close() {
    this.worker.terminate();
  }
}

// One button for what was received into private storage when there is more
// than one file: a zip with the folders kept. It is built from the files held
// here, piece by piece, and offered like any other download.
function zipAll(sink) {
  const note = el("p", { class: "muted", role: "status" });
  const slot = el("div", { class: "buttons" });
  const button = el("button", { type: "button", class: "button solid" }, T("download_all"));
  button.addEventListener("click", async () => {
    button.disabled = true;
    note.textContent = T("zip_working", { percent: 0 });
    try {
      const file = await sink.zip((share) => {
        note.textContent = T("zip_working", { percent: Math.floor(share * 100) });
      });
      const link = el(
        "a",
        { href: URL.createObjectURL(file), download: "srsendd.zip", class: "button solid", "data-zip": true },
        T("zip_save"),
        ` (${size(file.size)})`,
      );
      slot.replaceChildren(link);
      note.textContent = T("zip_ready");
      link.focus();
    } catch (error) {
      button.disabled = false;
      note.textContent = error?.name === "QuotaExceededError" ? T("zip_no_room") : T("zip_failed", { why: String(error?.message ?? error) });
    }
  });
  slot.append(button);
  return [slot, note];
}

// ---------------------------------------------------------------- transfer

async function transfer(receiver, items, total, sink, ticket, kept) {
  const bar = el("div", { class: "bar", "aria-hidden": "true" });
  for (let i = 0; i < SEGMENTS; i++) bar.append(el("i"));
  const count = el("p", { class: "count", role: "status" });
  const percent = el("span", {});
  const label = el("span", {}, `0 B / ${size(total)}`);
  count.append(label, percent);
  const state = el("div", { class: "strong", role: "status" }, T("receiving"));
  const rate = el("p", { class: "muted", "data-rate": true });
  const stop = el("button", { type: "button", class: "button", hidden: true }, T("stop_trying"));
  // A phone puts a tab to sleep when it is left, and a large file takes long.
  const phone = /Android/.test(navigator.userAgent) && /Mobile/.test(navigator.userAgent);
  show(
    el("div", { class: "lines" }, el("div", {}, T("path")), state),
    bar,
    count,
    rate,
    el("p", { class: "muted" }, phone ? T("stay_phone") : T("keep_open")),
    stop,
  );
  const warn = (event) => {
    event.preventDefault();
    event.returnValue = "";
  };
  window.addEventListener("beforeunload", warn);
  const sleep = keepAwake();

  let seen = 0;
  const speed = meter(total);
  const filled = bar.children;
  const draw = () => {
    const share = total ? seen / total : 1;
    const on = Math.floor(share * SEGMENTS);
    for (let i = 0; i < SEGMENTS; i++) filled[i].classList.toggle("on", i < on);
    label.textContent = `${size(seen)} / ${size(total)}`;
    percent.textContent = `${Math.floor(share * 100)}%`;
    speed.add(seen);
  };
  const tick = setInterval(() => (rate.textContent = speed.text()), 1000);
  const wrapped = {
    async begin(index, path, bytes) {
      return sink.begin(index, path, bytes);
    },
    async chunk(index, data) {
      seen += data.length;
      await sink.chunk(index, data);
      draw();
    },
    async end(index, root) {
      return sink.end(index, root);
    },
  };

  // Between two tries. Seeing the tab again or the network coming back ends
  // the wait at once.
  let wake = null;
  let gaveUp = false;
  const hurry = () => {
    if (document.visibilityState === "visible") wake?.();
  };
  document.addEventListener("visibilitychange", hurry);
  window.addEventListener("online", hurry);
  stop.onclick = () => {
    gaveUp = true;
    wake?.();
  };
  const over = () => {
    window.removeEventListener("beforeunload", warn);
    document.removeEventListener("visibilitychange", hurry);
    window.removeEventListener("online", hurry);
    clearInterval(tick);
    sleep();
  };
  const fail = async (error) => {
    over();
    await sink.discard();
    return failed(error);
  };

  for (;;) {
    try {
      await receiver.receive(wrapped);
      break;
    } catch (error) {
      // Anything but a lost connection ends it. What arrived is checked and
      // stored, so after a lost connection this tab dials again and goes on.
      if (!kept.lost()) return fail(error);
      const { Receiver } = await loadEngine();
      state.textContent = T("lost_trying");
      document.body.dataset.lost = String(Number(document.body.dataset.lost ?? 0) + 1);
      stop.hidden = false;
      receiver = null;
      for (let pause = 1000; !receiver; pause = Math.min(pause * 2, 10000)) {
        await new Promise((resolve) => {
          wake = resolve;
          setTimeout(resolve, pause);
        });
        wake = null;
        if (gaveUp) return fail(error);
        try {
          receiver = await Receiver.connect(ticket, deviceName(), kept.share());
        } catch (again) {
          if (!kept.lost()) return fail(again);
        }
      }
      stop.hidden = true;
      state.textContent = T("receiving");
    }
  }
  over();
  seen = total;
  draw();
  finished(items, await sink.done(), sink);
}

function finished(items, saved, sink) {
  const lines = [el("div", { class: "ok strong" }, T("received")), el("div", { class: "ok strong" }, T("verified"))];
  const out = [el("div", { class: "lines", role: "status", "data-idle": true }, ...lines)];
  const files = items.filter((i) => i.kind === "file");
  if (files.length) {
    const list = el("ul", { class: "items" });
    for (const file of saved) {
      if (file.url) {
        const link = el("a", { href: file.url, download: file.download, class: "download" }, T("download"), " ", file.name, ` (${size(file.size)})`);
        list.append(el("li", {}, link));
      } else {
        list.append(el("li", {}, `${file.name}  ${file.where}`));
      }
    }
    out.push(list);
    // Only where the files are held here to be downloaded one by one.
    if (sink.kind === "opfs" && saved.length > 1) out.push(...zipAll(sink));
  }
  for (const item of items.filter((i) => i.kind === "text")) {
    out.push(
      el("pre", { class: "text" }, item.body),
      el(
        "button",
        {
          type: "button",
          class: "button",
          onclick: async (event) => {
            await navigator.clipboard?.writeText(item.body).catch(() => {});
            event.target.textContent = T("copied");
          },
        },
        T("copy"),
      ),
    );
  }
  if (sink.kind === "opfs") {
    out.push(
      el("p", { class: "muted" }, T("opfs_note")),
      el(
        "button",
        {
          type: "button",
          class: "button",
          onclick: async () => {
            await sink.discard();
            show(el("div", { class: "lines" }, el("div", {}, T("deleted"))), restart());
          },
        },
        T("delete_copy"),
      ),
    );
    window.addEventListener("pagehide", () => sink.discard(), { once: true });
  } else {
    out.push(restart());
  }
  show(...out);
}

// ------------------------------------------------------------------- start

// The tabs. A tab is only switched when nothing is in progress.
function select(tab, force = false) {
  if (!force && !screen.querySelector("[data-idle]")) return;
  mark(tab);
  if (tab === "send") sendScreen();
  else form();
}
for (const button of document.querySelectorAll("[data-tab]")) {
  button.addEventListener("click", () => select(button.dataset.tab));
}

const fragment = location.hash.slice(1);
if (fragment) {
  // The ticket leaves the address bar and the history entry before anything
  // else runs.
  history.replaceState(null, "", location.pathname + location.search);
}
// The language link on a page that was opened from a link with a ticket: while
// something is in progress, ask first (the page reloads); then the ticket goes along
// in the address of the other language, so the transfer can start again from it.
const langLink = document.querySelector("a[data-lang]");
if (langLink && fragment) {
  const ticketForSwitch = findTicket(fragment);
  langLink.addEventListener("click", (event) => {
    if (screen.querySelector("[data-idle]") || !ticketForSwitch) return;
    if (!confirm(T("lang_switch"))) {
      event.preventDefault();
      return;
    }
    langLink.href = langLink.href.split("#")[0] + "#" + ticketForSwitch;
  });
}
let decoded = fragment;
try {
  decoded = decodeURIComponent(fragment);
} catch {}
const fromLink = fragment ? findTicket(decoded) : null;
// A link is for receiving, whichever of the two pages it opened.
if (fromLink || fragment || document.body.dataset.route === "r") mark("receive");
// Only a link asks, and only on Android: every other device connects at once.
if (fromLink && /\bAndroid\b/.test(navigator.userAgent)) choose(fromLink);
else if (fromLink) connect(fromLink);
else if (fragment || document.body.dataset.route === "r") form(fragment ? T("bad_ticket") : null);
else select("send", true);
