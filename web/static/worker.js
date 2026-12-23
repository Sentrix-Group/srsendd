// Writes a received file into the browser's private storage (OPFS), off the
// main thread, because only a worker may use the synchronous handle that is
// fast enough for large files. The page asks, this answers with the same id.
//
// Inside a session folder, what was received is under `files/` and the zip, if
// one is asked for, is under `zip/`: a received name can never be the zip's.
import { zipStream } from "./zip.js";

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
  dir = await dir.getDirectoryHandle("files", { create });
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
  // Every received file, stored one after the other in one zip, read and
  // written in small pieces: the memory used does not depend on the size.
  async zip({ id, session, files }) {
    const base = await (await folder()).getDirectoryHandle(session);
    const entries = [];
    for (const { path, size } of files) {
      const handle = await fileHandle(session, path, false);
      const file = await handle.getFile();
      entries.push({ name: path, size: file.size, mtime: file.lastModified, stream: () => file.stream() });
    }
    const dir = await base.getDirectoryHandle("zip", { create: true });
    const target = await (await dir.getFileHandle("srsendd.zip", { create: true })).createSyncAccessHandle();
    try {
      target.truncate(0);
      let at = 0;
      let last = 0;
      const total = entries.reduce((sum, e) => sum + e.size, 0);
      let read = 0;
      for await (const part of zipStream(entries, { onBytes: (n) => (read += n) })) {
        let done = 0;
        while (done < part.length) done += target.write(part.subarray(done), { at: at + done });
        at += part.length;
        const now = performance.now();
        if (now - last > 250) {
          last = now;
          self.postMessage({ id, progress: total ? read / total : 1 });
        }
      }
      target.flush();
    } catch (error) {
      target.truncate(0);
      throw error;
    } finally {
      target.close();
    }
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
