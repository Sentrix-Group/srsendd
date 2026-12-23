// Receives what the ticket in the URL fragment offers, keeps it in memory and
// reports a SHA-256 of every file in window.__result, for run.mjs to read.
import init, { Receiver } from "./pkg/srsendd_wasm.js";

const hex = (buffer) =>
  [...new Uint8Array(buffer)].map((b) => b.toString(16).padStart(2, "0")).join("");

async function main() {
  const ticket = new URLSearchParams(location.hash.slice(1)).get("ticket");
  await init();
  const started = performance.now();
  const receiver = await Receiver.connect(ticket);
  const offer = receiver.offer();
  const files = new Map();
  const sink = {
    async begin(index, path, size) {
      files.set(index, { path, size, parts: [], root: null });
    },
    async chunk(index, data) {
      files.get(index).parts.push(data);
    },
    async end(index, root) {
      files.get(index).root = root;
    },
  };
  const bytes = await receiver.receive(sink);
  const seconds = (performance.now() - started) / 1000;
  const out = [];
  for (const file of files.values()) {
    const whole = await new Blob(file.parts).arrayBuffer();
    out.push({
      path: file.path,
      size: whole.byteLength,
      sha256: hex(await crypto.subtle.digest("SHA-256", whole)),
      verified: file.root !== null,
    });
  }
  return { offer, bytes, seconds, files: out };
}

main().then(
  (result) => (window.__result = { ok: true, ...result }),
  (error) => (window.__result = { ok: false, error: String(error?.message ?? error) }),
);
