// The contact form of srsendd.com. It checks one message and mails it to the
// address in the secret CONTACT_TO. It stores nothing and logs no content.
const TOPICS = { question: "Question", idea: "Idea", problem: "Problem", help: "Wants to help" };
const MAX_BODY = 20_000;
const MAX_MESSAGE = 4000;
const EMAIL = /^[^\s@<>",;:]{1,64}@[a-z0-9.-]{1,180}\.[a-z]{2,}$/i;

export default {
  async fetch(request, env) {
    const origin = request.headers.get("Origin");
    const allowed = env.ALLOWED_ORIGIN;
    const reply = (status, body = {}) =>
      new Response(JSON.stringify(body), {
        status,
        headers: {
          "Content-Type": "application/json",
          "Cache-Control": "no-store",
          "Access-Control-Allow-Origin": allowed,
          Vary: "Origin",
        },
      });

    if (origin !== allowed) return reply(403);
    if (request.method === "OPTIONS") {
      return new Response(null, {
        status: 204,
        headers: {
          "Access-Control-Allow-Origin": allowed,
          "Access-Control-Allow-Methods": "POST",
          "Access-Control-Allow-Headers": "Content-Type",
          "Access-Control-Max-Age": "86400",
          Vary: "Origin",
        },
      });
    }
    if (request.method !== "POST") return reply(405);
    if (!request.headers.get("Content-Type")?.startsWith("application/json")) return reply(415);

    // The address is only the key of the counter. It is not stored or mailed.
    const { success } = await env.LIMIT.limit({ key: request.headers.get("CF-Connecting-IP") ?? "none" });
    if (!success) return reply(429);

    const raw = await request.text();
    if (raw.length > MAX_BODY) return reply(413);
    let data;
    try {
      data = JSON.parse(raw);
    } catch {
      return reply(400);
    }
    if (typeof data !== "object" || data === null) return reply(400);

    // A person never sees this field. A bot that fills it in is told all is well.
    if (data.website) return reply(200, { ok: true });

    const topic = Object.hasOwn(TOPICS, data.topic) ? TOPICS[data.topic] : null;
    const message = typeof data.message === "string" ? data.message.trim() : "";
    const email = typeof data.email === "string" ? data.email.trim() : "";
    if (!topic || !message || message.length > MAX_MESSAGE) return reply(400);
    if (email && !EMAIL.test(email)) return reply(400);

    try {
      await env.EMAIL.send({
        from: { email: env.CONTACT_FROM, name: "srsendd.com" },
        to: env.CONTACT_TO,
        ...(email ? { replyTo: email } : {}),
        subject: `[srsendd] ${topic}`,
        text: `${message}\n\n--\nTopic: ${topic}\nReply to: ${email || "no address given"}\nLanguage: ${data.lang === "id" ? "id" : "en"}\n`,
      });
    } catch (error) {
      console.error("send failed", error?.code ?? "unknown");
      return reply(502);
    }
    return reply(200, { ok: true });
  },
};
