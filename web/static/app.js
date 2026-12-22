// The receive screen of the web app.
//
// The ticket is read from the URL fragment and removed from the address bar at
// once. It is never sent anywhere except to the engine, which dials the sender
// through a relay. Nothing is stored before the person presses Accept.
const strings = JSON.parse(document.getElementById("strings").textContent);
const screen = document.getElementById("screen");
const T = (key, values = {}) =>
  Object.entries(values).reduce((text, [k, v]) => text.replaceAll(`{${k}}`, v), strings[key] ?? key);

const SEGMENTS = 32;

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === "class") node.className = value;
    else if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (value === true) node.setAttribute(key, "");
    else if (value !== false && value != null) node.setAttribute(key, value);
  }
  for (const child of children.flat()) {
    if (child == null) continue;
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

function size(bytes) {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["kB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = -1;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit++;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`;
}

const base = (path) => path.split("/").pop();
const show = (...nodes) => screen.replaceChildren(...nodes);
const row = (label, value) => el("div", { class: "kv" }, el("span", { class: "k" }, label), " ", value);

// Moves the keyboard focus to the first thing a screen offers, so that a
// screen reader announces the change and the keys work at once.
function focusFirst() {
  screen.querySelector("[data-focus]")?.focus();
}

let engine = null;
async function loadEngine() {
  if (!engine) {
    if (!("WebAssembly" in window) || !("WebSocket" in window)) throw new Error(T("unsupported"));
    engine = await import("./engine/srsendd_wasm.js");
    await engine.default();
  }
  return engine;
}

// What the person pasted or what the link carried.
function findTicket(text) {
  return /srs\d+endpoint[a-z0-9]+/i.exec(text)?.[0].toLowerCase() ?? null;
}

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
      { class: "stack", onsubmit: submit },
      el("label", { for: "ticket", class: "strong" }, T("ticket_label")),
      input,
      problem ? el("p", { id: "problem", class: "problem", role: "alert" }, problem) : null,
      el("p", { id: "hint", class: "muted" }, T("ticket_hint")),
      el("button", { type: "submit", class: "button solid" }, T("connect")),
    ),
  );
  focusFirst();
}

// -------------------------------------------------------------- connecting

async function connect(ticket) {
  show(el("div", { class: "lines", role: "status" }, el("div", {}, T("connecting"))));
  let receiver;
  try {
    const { Receiver } = await loadEngine();
    receiver = await Receiver.connect(ticket);
  } catch (error) {
    return failed(error);
  }
  offer(receiver);
}

function failed(error) {
  const message = String(error?.message ?? error);
  show(
    el(
      "div",
      { class: "stack", role: "alert" },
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

function offer(receiver) {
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
    transfer(receiver, items, total, sink);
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
  el("div", { class: "buttons" }, el("button", { type: "button", class: "button solid", onclick: () => form(), "data-focus": true }, T("again")));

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

// Private browser storage, written by a worker; the person then saves each
// file with a download link, and what is left is deleted.
class OpfsSink {
  kind = "opfs";
  session = crypto.randomUUID();
  waiting = new Map();
  count = 0;
  paths = new Map();
  constructor() {
    this.worker = new Worker(new URL("./worker.js", import.meta.url));
    this.worker.onmessage = ({ data }) => {
      const wait = this.waiting.get(data.id);
      this.waiting.delete(data.id);
      if (data.error) wait.reject(new Error(data.error));
      else wait.resolve();
    };
  }
  call(message, transfer = []) {
    return new Promise((resolve, reject) => {
      const id = ++this.count;
      this.waiting.set(id, { resolve, reject });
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
    const session = await root.getDirectoryHandle(this.session);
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
  async discard() {
    await this.call({ op: "clear" }).catch(() => {});
    this.worker.terminate();
  }
  close() {
    this.worker.terminate();
  }
}

// ---------------------------------------------------------------- transfer

async function transfer(receiver, items, total, sink) {
  const bar = el("div", { class: "bar", "aria-hidden": "true" });
  for (let i = 0; i < SEGMENTS; i++) bar.append(el("i"));
  const count = el("p", { class: "count", role: "status" });
  const percent = el("span", {});
  const label = el("span", {}, `0 B / ${size(total)}`);
  count.append(label, percent);
  show(
    el("div", { class: "lines" }, el("div", {}, T("path")), el("div", { class: "strong" }, T("receiving"))),
    bar,
    count,
    el("p", { class: "muted" }, T("keep_open")),
  );
  const warn = (event) => {
    event.preventDefault();
    event.returnValue = "";
  };
  window.addEventListener("beforeunload", warn);

  let seen = 0;
  const filled = bar.children;
  const draw = () => {
    const share = total ? seen / total : 1;
    const on = Math.floor(share * SEGMENTS);
    for (let i = 0; i < SEGMENTS; i++) filled[i].classList.toggle("on", i < on);
    label.textContent = `${size(seen)} / ${size(total)}`;
    percent.textContent = `${Math.floor(share * 100)}%`;
  };
  let started = 0;
  const wrapped = {
    async begin(index, path, bytes) {
      started = performance.now();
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
  try {
    await receiver.receive(wrapped);
  } catch (error) {
    window.removeEventListener("beforeunload", warn);
    await sink.discard();
    return failed(error);
  }
  window.removeEventListener("beforeunload", warn);
  seen = total;
  draw();
  finished(items, await sink.done(), sink);
}

function finished(items, saved, sink) {
  const lines = [el("div", { class: "ok strong" }, T("received")), el("div", { class: "ok strong" }, T("verified"))];
  const out = [el("div", { class: "lines", role: "status" }, ...lines)];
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

const fragment = location.hash.slice(1);
if (fragment) {
  // The ticket leaves the address bar and the history entry before anything
  // else runs.
  history.replaceState(null, "", location.pathname + location.search);
}
let decoded = fragment;
try {
  decoded = decodeURIComponent(fragment);
} catch {}
const fromLink = fragment ? findTicket(decoded) : null;
if (fromLink) connect(fromLink);
else form(fragment ? T("bad_ticket") : null);
