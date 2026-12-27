// The home page: the message form and the share buttons. The theme switch
// and the device boxes are in the WASM module. Without this script the page is
// complete: the mail address stands where the form would be, and the share
// buttons are plain links.
(function () {
  "use strict";

  // A button in a panel that leads to another device box.
  for (const button of document.querySelectorAll("[data-go]")) {
    button.addEventListener("click", (event) => {
      const tab = document.getElementById("t-" + button.dataset.go);
      if (!tab || tab.closest("[hidden]")) return;
      event.preventDefault();
      tab.click();
      tab.focus();
    });
  }

  // ---------------------------------------------------------------- the form
  const form = document.querySelector("form.mail");
  if (form) {
    const said = form.querySelector(".st");
    const words = form.dataset;
    // A failure names the mail address, as a link.
    const fail = (text) => {
      const [before, after] = text.split(words.mail);
      const link = document.createElement("a");
      link.href = "mailto:" + words.mail;
      link.textContent = words.mail;
      said.replaceChildren(before, ...(after === undefined ? [] : [link, after]));
    };
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      const message = form.elements.message;
      const email = form.elements.email;
      const button = form.querySelector("button");
      if (!message.value.trim()) {
        said.textContent = words.empty;
        message.focus();
        return;
      }
      if (email.value && !email.checkValidity()) {
        said.textContent = words.bad;
        email.focus();
        return;
      }
      button.disabled = true;
      said.textContent = words.wait;
      let status = 0;
      try {
        const answer = await fetch(words.to, {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({
            topic: form.elements.topic.value,
            message: message.value,
            email: email.value,
            website: form.elements.website.value,
            lang: words.language,
          }),
        });
        status = answer.status;
      } catch {
        // No network, or the address does not answer: the same as a refusal.
      }
      button.disabled = false;
      if (status >= 200 && status < 300) {
        form.reset();
        said.textContent = words.ok;
      } else if (status === 429) {
        said.textContent = words.busy;
      } else {
        // What was typed stays.
        fail(words.failed);
      }
    });
    form.hidden = false;
    document.querySelector(".mail-plain")?.remove();
  }

  // --------------------------------------------------------------- the share
  const share = document.querySelector(".share");
  if (share) {
    const said = share.parentElement.querySelector(".said");
    const words = share.dataset;
    let gone;
    const say = (text) => {
      said.textContent = text;
      clearTimeout(gone);
      gone = setTimeout(() => {
        said.textContent = "";
      }, 4000);
    };
    // True when the link is on the clipboard. Where that is not allowed the
    // link is shown, so that it can be copied by hand.
    const copy = async () => {
      try {
        await navigator.clipboard.writeText(words.url);
        return true;
      } catch {
        say(words.url);
        return false;
      }
    };
    for (const item of share.querySelectorAll("[data-copy]")) {
      item.hidden = false;
      item.addEventListener("click", async (event) => {
        // Instagram and TikTok have no address that takes a link: the link is
        // copied, the page says so, and then their site opens.
        const to = item.getAttribute("href");
        event.preventDefault();
        if (!(await copy())) return;
        say(to ? words.paste : words.done);
        if (to) setTimeout(() => window.open(to, "_blank", "noopener"), 700);
      });
    }
    for (const item of share.querySelectorAll("[data-more]")) {
      item.addEventListener("click", (event) => {
        // The share sheet of the device; where there is none, the link opens mail.
        if (!navigator.share) return;
        event.preventDefault();
        navigator.share({ title: "srsendd", text: words.text, url: words.url }).catch(() => {});
      });
    }
  }
})();
