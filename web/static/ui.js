// Shared by the screens of the web app: the strings, the DOM helpers and the
// engine, which is loaded the first time a screen needs it.
export const strings = JSON.parse(document.getElementById("strings").textContent);
export const screen = document.getElementById("screen");
export const T = (key, values = {}) =>
  Object.entries(values).reduce((text, [k, v]) => text.replaceAll(`{${k}}`, v), strings[key] ?? key);

export const SEGMENTS = 32;

// What this browser calls itself to the other device: the browser and the
// system, like "Chrome on Windows". Nothing of the person, and the same in
// every language, because the other side reads it.
export function deviceName(agent = navigator.userAgent) {
  const browser = [
    [/Edg(e|A|iOS)?\//, "Edge"],
    [/OPR\/|Opera/, "Opera"],
    [/SamsungBrowser\//, "Samsung Internet"],
    [/Firefox\/|FxiOS\//, "Firefox"],
    [/Chrome\/|CriOS\//, "Chrome"],
    [/Safari\//, "Safari"],
  ].find(([pattern]) => pattern.test(agent))?.[1] ?? "Browser";
  const system = [
    [/Android/, "Android"],
    [/iPhone|iPod/, "iPhone"],
    [/iPad/, "iPad"],
    [/Windows/, "Windows"],
    [/CrOS/, "ChromeOS"],
    [/Macintosh|Mac OS X/, "Mac"],
    [/Linux|X11/, "Linux"],
  ].find(([pattern]) => pattern.test(agent))?.[1];
  return system ? `${browser} on ${system}` : browser;
}

export function el(tag, props = {}, ...children) {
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

export function size(bytes) {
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

export const base = (path) => path.split("/").pop();

function span(seconds) {
  if (seconds < 60) return `${Math.max(1, Math.round(seconds))} ${T("unit_s")}`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} ${T("unit_min")}`;
  return `${Math.floor(seconds / 3600)} ${T("unit_h")} ${Math.round((seconds % 3600) / 60)} ${T("unit_min")}`;
}

// Speed and time left, from the bytes of the last five seconds. After ten
// seconds without a byte it says that it waits, not a speed.
export function meter(total) {
  const marks = [];
  let moved = performance.now();
  let most = 0;
  return {
    add(bytes, now = performance.now()) {
      if (bytes > most) [most, moved] = [bytes, now];
      marks.push([now, bytes]);
      while (marks.length > 2 && now - marks[0][0] > 5000) marks.shift();
    },
    text(now = performance.now()) {
      if (now - moved >= 10000) return T("waiting_other");
      if (marks.length < 2) return "";
      const [[t0, b0], [t1, b1]] = [marks[0], marks.at(-1)];
      const rate = (b1 - b0) / ((t1 - t0) / 1000);
      if (!(rate > 0)) return "";
      return `${size(Math.round(rate))}/s, ${T("left", { time: span((total - b1) / rate) })}`;
    },
  };
}

// Keeps the screen on, and takes the lock again when the tab is seen again:
// the browser drops it whenever the tab is hidden. Returns what lets go.
export function keepAwake() {
  let lock = null;
  let over = false;
  const take = async () => {
    if (over || document.visibilityState !== "visible") return;
    try {
      lock = await navigator.wakeLock?.request("screen");
    } catch {}
  };
  document.addEventListener("visibilitychange", take);
  take();
  return () => {
    over = true;
    document.removeEventListener("visibilitychange", take);
    lock?.release().catch(() => {});
  };
}
// How many screens were shown. The first one is the page as it opens.
let shown = 0;
export const show = (...nodes) => {
  shown += 1;
  screen.replaceChildren(...nodes);
};
export const row = (label, value) => el("div", { class: "kv" }, el("span", { class: "k" }, label), " ", value);

// Moves the keyboard focus to the first thing a screen offers, so that a
// screen reader announces the change and the keys work at once. Not on the
// screen the page opens with: nobody has acted yet, and a focus there only
// draws a ring around a button the person did not choose.
export function focusFirst() {
  if (shown > 1) screen.querySelector("[data-focus]")?.focus();
}

// Which of the two the page is doing: the tab that is marked, the heading and
// the title of the browser tab.
export function mark(tab) {
  for (const button of document.querySelectorAll("[data-tab]")) {
    if (button.dataset.tab === tab) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  const heading = document.getElementById("heading");
  const text = heading?.dataset[tab];
  if (!text) return;
  heading.textContent = text;
  document.title = `${text.replace(/\.$/, "")} · srsendd`;
}

let engine = null;
export async function loadEngine() {
  if (!engine) {
    if (!("WebAssembly" in window) || !("WebSocket" in window)) throw new Error(T("unsupported"));
    engine = await import("./engine/srsendd_wasm.js");
    await engine.default();
  }
  return engine;
}

// What the person pasted or what the link carried.
export function findTicket(text) {
  return /srs\d+endpoint[a-z0-9]+/i.exec(text)?.[0].toLowerCase() ?? null;
}

