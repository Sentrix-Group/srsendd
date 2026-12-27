// The send screen of the web app: choose files or a text, get a link, and keep
// the tab open while the other device takes it. The files stay on this device
// and are read one chunk at a time as they are sent.
import { SEGMENTS, T, deviceName, el, focusFirst, keepAwake, loadEngine, meter, row, screen, show, size } from "./ui.js";

// What one transfer may hold. The tab is the sender, so it must stay open until
// the last byte is out: a bigger offer is better sent with the program.
const MAX_BYTES = 5 * 1024 ** 3;
const MAX_ITEMS = 1000;
// The two limits as the page says them, in the line under the buttons and in
// the errors alike: both are made from the numbers above.
const MAX_SIZE_TEXT = `${MAX_BYTES / 1024 ** 3} GiB`;
const MAX_ITEMS_TEXT = MAX_ITEMS.toLocaleString(document.documentElement.lang || "en");

const relays = () => JSON.parse(document.getElementById("relays").textContent);

// What is chosen: `{file, path}` for files, kept in order.
let chosen = [];
// Which of the two is open: files or a text.
let mode = "files";
// The text that was typed. Like the chosen files it stays until it was sent:
// through a change of mode, a dropped file and an error.
let typed = "";

export function sendScreen(problem) {
  const total = chosen.reduce((sum, c) => sum + c.file.size, 0);
  const add = (list) => {
    for (const file of list) {
      const path = (file.webkitRelativePath || file.name).replace(/^\/+/, "");
      if (!chosen.some((c) => c.path === path)) chosen.push({ file, path });
    }
    // A file dropped while the text box is open must be seen: back to the files.
    mode = "files";
    sendScreen();
  };
  const files = el("input", { type: "file", multiple: true, hidden: true, id: "pick-files" });
  const folder = el("input", { type: "file", webkitdirectory: true, hidden: true, id: "pick-folder" });
  files.addEventListener("change", () => add([...files.files]));
  folder.addEventListener("change", () => add([...folder.files]));
  // One large button to choose files, and the place to drop them.
  const drop = el(
    "button",
    { type: "button", class: "drop", "data-focus": true, onclick: () => files.click() },
    el("span", { class: "strong" }, T("choose_files")),
    el("span", { class: "drop-or" }, T("drop_or")),
  );
  const pick = (which) => {
    mode = which;
    sendScreen();
  };
  const choice = (which, label) =>
    el("button", { type: "button", class: "mode", "aria-pressed": String(mode === which), onclick: () => pick(which) }, label);

  // The focus goes into the box when Text mode opens, not on the first screen.
  const text = el("textarea", { id: "text", rows: "6", placeholder: T("text_placeholder"), "aria-label": T("text_label"), "data-focus": true });
  text.value = typed;
  text.addEventListener("input", () => {
    typed = text.value;
  });
  const list = el("ul", { class: "items", "aria-label": T("files") });
  for (const [index, c] of chosen.slice(0, 200).entries()) {
    list.append(
      el(
        "li",
        {},
        `${c.path}  ${size(c.file.size)}  `,
        el(
          "button",
          {
            type: "button",
            class: "link",
            "aria-label": `${T("remove")} ${c.path}`,
            onclick: () => {
              chosen.splice(index, 1);
              sendScreen();
            },
          },
          T("remove"),
        ),
      ),
    );
  }
  if (chosen.length > 200) list.append(el("li", { class: "muted" }, T("more", { n: chosen.length - 200 })));
  const go = el("button", { type: "button", class: "button solid", disabled: chosen.length === 0, onclick: () => start() }, T("make_link"));
  const sendText = el("button", { type: "button", class: "button solid", onclick: () => startText() }, T("send_text"));
  const startText = () => {
    const body = (typed = text.value);
    if (!body.trim()) return sendScreen(T("empty_text"));
    begin([{ kind: "text", body }], []);
  };
  const start = () => {
    if (chosen.length > MAX_ITEMS) return sendScreen(T("too_many", { max: MAX_ITEMS_TEXT }));
    if (total > MAX_BYTES) return sendScreen(T("too_big", { max: MAX_SIZE_TEXT }));
    begin(
      chosen.map((c) => ({ kind: "file", path: c.path, size: c.file.size, mtime: c.file.lastModified })),
      chosen.map((c) => c.file),
    );
  };

  const whole = el("div", { class: "stack", "data-idle": true },
    el("div", { class: "modes", role: "group", "aria-label": T("mode_label") }, choice("files", T("mode_files")), choice("text", T("mode_text"))),
    ...(mode === "text"
      ? [text]
      : [
          drop,
          files,
          folder,
          el("div", { class: "under" },
            el("span", {}, chosen.length === 1 ? T("count_one", { n: 1 }) : T("count", { n: chosen.length }), " · ", size(total)),
            el("button", { type: "button", class: "link", onclick: () => folder.click() }, T("choose_folder")),
          ),
          chosen.length ? list : null,
        ]),
    problem ? el("p", { class: "problem", role: "alert" }, problem) : null,
    mode === "text" ? sendText : go,
    el("p", { class: "muted", id: "limits" }, T("limits", { size: MAX_SIZE_TEXT, count: MAX_ITEMS_TEXT })),
  );
  // A file dropped anywhere on the screen is taken, also where the drop area
  // is not shown. Anything else is left to the browser: text dragged into the
  // message box must land there.
  const carriesFiles = (event) => [...(event.dataTransfer?.types ?? [])].includes("Files");
  for (const type of ["dragenter", "dragover"]) {
    whole.addEventListener(type, (event) => {
      if (!carriesFiles(event)) return;
      event.preventDefault();
      drop.classList.add("over");
    });
  }
  whole.addEventListener("dragleave", () => drop.classList.remove("over"));
  whole.addEventListener("drop", (event) => {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    add([...(event.dataTransfer?.files ?? [])]);
  });
  show(whole);
  focusFirst();
}

// ------------------------------------------------------------------ sending

async function begin(items, files) {
  show(el("div", { class: "lines", role: "status" }, el("div", {}, T("preparing"))));
  let engine;
  let sender;
  try {
    engine = await loadEngine();
    sender = await engine.Sender.start(relays(), items, deviceName());
  } catch (error) {
    return failed(error);
  }
  const ticket = sender.ticket();
  const link = new URL(location.pathname.replace(/app\/$/, "r/"), location.origin).href + "#" + ticket;
  const status = el("div", { role: "status" }, T("waiting"));
  const bar = el("div", { class: "bar", "aria-hidden": "true", hidden: true });
  for (let i = 0; i < SEGMENTS; i++) bar.append(el("i"));
  const count = el("p", { class: "count", hidden: true });
  const qr = el("div", { class: "qr", role: "img", "aria-label": T("qr_label") });
  try {
    const svg = new DOMParser().parseFromString(engine.qr_svg(link, "#0b0b0b", "#f5f5f5"), "image/svg+xml").documentElement;
    qr.append(svg);
  } catch {
    qr.hidden = true;
  }
  const copy = (value) => async (event) => {
    await navigator.clipboard?.writeText(value).catch(() => {});
    event.target.textContent = T("copied");
  };
  show(
    el("div", { class: "lines" }, el("div", { class: "strong" }, T("link_ready")), el("div", {}, T("path"))),
    el("input", { type: "text", readonly: true, value: link, "aria-label": T("link_ready"), onfocus: (e) => e.target.select() }),
    el("div", { class: "buttons" },
      el("button", { type: "button", class: "button solid", "data-focus": true, onclick: copy(link) }, T("copy_link")),
      el("button", { type: "button", class: "button", onclick: copy(ticket) }, T("copy_ticket")),
    ),
    qr,
    el("p", { class: "muted" }, T("link_hint")),
    status,
    bar,
    count,
  );
  focusFirst();

  const total = items.reduce((sum, i) => sum + (i.kind === "file" ? i.size : 0), 0);
  const draw = (sent) => {
    const share = total ? sent / total : 1;
    const on = Math.floor(share * SEGMENTS);
    [...bar.children].forEach((node, i) => node.classList.toggle("on", i < on));
    count.replaceChildren(el("span", {}, `${size(sent)} / ${size(total)}`), el("span", {}, `${Math.floor(share * 100)}%`));
    speed.add(sent);
  };
  const speed = meter(total);
  const rate = el("p", { class: "muted", "data-rate": true });
  count.after(rate);
  const tick = setInterval(() => (rate.textContent = count.hidden ? "" : speed.text()), 1000);
  const events = {
    event(kind, bytes, note) {
      if (kind === "connected") {
        status.textContent = T("receiver_connected");
        document.body.dataset.negotiated = note;
      }
      // What the receiver calls itself; it comes right after "connected".
      else if (kind === "peer") {
        status.textContent = T("receiver_connected_named", { name: note });
        document.body.dataset.peer = note;
      }
      else if (kind === "accepted") {
        status.textContent = T("sending");
        if (total) bar.hidden = count.hidden = false;
        draw(0);
      } else if (kind === "progress") draw(bytes);
      else if (kind === "retry") status.textContent = T("retrying");
    },
  };
  const source = {
    async read(index, offset, length) {
      return new Uint8Array(await files[index].slice(offset, offset + length).arrayBuffer());
    },
  };
  const warn = (event) => {
    event.preventDefault();
    event.returnValue = "";
  };
  window.addEventListener("beforeunload", warn);
  const sleep = keepAwake();
  const over = () => {
    window.removeEventListener("beforeunload", warn);
    clearInterval(tick);
    sleep();
  };
  try {
    await sender.serve(source, events);
  } catch (error) {
    over();
    return failed(error);
  }
  over();
  // What was sent is done with. What was not, the files or the text, stays.
  if (files.length) chosen = [];
  else typed = "";
  show(
    el("div", { class: "lines", role: "status", "data-idle": true }, el("div", { class: "ok strong" }, T("sent")), el("div", { class: "ok strong" }, T("verified")), el("div", {}, T("receiver_checked"))),
    el("button", { type: "button", class: "button solid", "data-focus": true, onclick: () => sendScreen() }, T("again")),
  );
  focusFirst();
}

function failed(error) {
  show(
    el(
      "div",
      { class: "stack", role: "alert", "data-idle": true },
      el("div", { class: "lines" }, el("div", { class: "bad strong" }, T("stopped")), el("div", {}, String(error?.message ?? error))),
      el("button", { type: "button", class: "button solid", "data-focus": true, onclick: () => sendScreen() }, T("again")),
    ),
  );
  focusFirst();
}
