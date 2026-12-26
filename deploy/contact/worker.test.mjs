// Run with: node --test deploy/contact/worker.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import worker from "./worker.mjs";

const good = { topic: "idea", message: "Hello", email: "a@example.com", lang: "id" };
async function call({ body = good, origin = "https://srsendd.com", method = "POST", type = "application/json", allow = true, fail = false } = {}) {
  const sent = [];
  const env = {
    ALLOWED_ORIGIN: "https://srsendd.com",
    CONTACT_FROM: "form@example.org",
    CONTACT_TO: "owner@example.org",
    LIMIT: { limit: async () => ({ success: allow }) },
    EMAIL: { send: async (m) => { if (fail) throw Object.assign(new Error("no"), { code: "E_DELIVERY_FAILED" }); sent.push(m); } },
  };
  const headers = { Origin: origin, "Content-Type": type, "CF-Connecting-IP": "192.0.2.7" };
  const request = new Request("https://contact.srsendd.com/", { method, headers, body: method === "POST" ? (typeof body === "string" ? body : JSON.stringify(body)) : undefined });
  const response = await worker.fetch(request, env);
  return { status: response.status, sent, text: await response.text(), headers: response.headers };
}

test("a message is mailed with the reply address", async () => {
  const { status, sent } = await call();
  assert.equal(status, 200);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].replyTo, "a@example.com");
  assert.equal(sent[0].subject, "[srsendd] Idea");
  assert.ok(!sent[0].text.includes("192.0.2.7"));
});
test("the email address can be left out", async () => {
  const { status, sent } = await call({ body: { ...good, email: "" } });
  assert.equal(status, 200);
  assert.ok(!("replyTo" in sent[0]));
});
test("the hidden field stops the mail without saying so", async () => {
  const { status, sent } = await call({ body: { ...good, website: "x" } });
  assert.equal(status, 200);
  assert.equal(sent.length, 0);
});
test("bad input is refused and nothing is mailed", async () => {
  const bad = ["{", "null", { ...good, topic: "constructor" }, { ...good, message: "  " }, { ...good, message: "x".repeat(4001) }, { ...good, email: "a@b.id\nBcc: c@d.id" }, { ...good, message: 5 }];
  for (const body of bad) {
    const { status, sent } = await call({ body });
    assert.equal(status, 400, JSON.stringify(body).slice(0, 40));
    assert.equal(sent.length, 0);
  }
  assert.equal((await call({ body: { ...good, message: "x".repeat(20001) } })).status, 413);
});
test("other sites, methods and types are refused", async () => {
  assert.equal((await call({ origin: "https://example.com" })).status, 403);
  assert.equal((await call({ method: "GET" })).status, 405);
  assert.equal((await call({ type: "text/plain" })).status, 415);
  assert.equal((await call({ method: "OPTIONS" })).status, 204);
});
test("the limit and a failed mail are told", async () => {
  assert.equal((await call({ allow: false })).status, 429);
  const { status, text } = await call({ fail: true });
  assert.equal(status, 502);
  assert.ok(!text.includes("owner@"));
});
