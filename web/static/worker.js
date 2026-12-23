// Writes a received file into the browser's private storage (OPFS), off the
// main thread, because only a worker may use the synchronous handle that is
// fast enough for large files. The page asks, this answers with the same id.
"use strict";

let root = null;
const open = new Map();

async function folder() {
  if (!root) {
    const top = await navigator.storage.getDirectory();
    root = await top.getDirectoryHandle("srsendd-receive", { create: true });
  }
  return root;
}

async function fileHandle(session, path, create) {
  let dir = await (await folder()).getDirectoryHandle(session, { create });
  const parts = path.split("/").filter(Boolean);
  const name = parts.pop();
  for (const part of parts) dir = await dir.getDirectoryHandle(part, { create });
  return dir.getFileHandle(name, { create });
}

const actions = {
  async begin({ session, index, path }) {
    const handle = await (await fileHandle(session, path, true)).createSyncAccessHandle();
    handle.truncate(0);
    open.set(index, { handle, at: 0 });
  },
  async chunk({ index, data }) {
    const file = open.get(index);
    const bytes = new Uint8Array(data);
    let done = 0;
    while (done < bytes.length) {
      done += file.handle.write(bytes.subarray(done), { at: file.at + done });
    }
    file.at += bytes.length;
  },
  async end({ index }) {
    const file = open.get(index);
    file.handle.flush();
    file.handle.close();
    open.delete(index);
  },
  async clear({ session }) {
    for (const file of open.values()) {
      try {
        file.handle.close();
      } catch {}
    }
    open.clear();
    await (await folder()).removeEntry(session, { recursive: true }).catch(() => {});
  },
};

self.onmessage = async ({ data }) => {
  try {
    await actions[data.op](data);
    self.postMessage({ id: data.id });
  } catch (error) {
    self.postMessage({ id: data.id, error: String(error?.message ?? error) });
  }
};
