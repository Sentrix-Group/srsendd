// Opens a page in the language the visitor chose, or, with no choice, in Indonesian
// for a browser that asks for it. A small script of its own, the first in the head and
// not deferred, so that it runs before anything else and the page never shows in the
// wrong language first. It never touches the ticket of a /r/ link: the only thing it
// does with the hash is hand it, unread, to the same page in the other language.
//
//  * A language chosen with the language link is kept in local storage, and wins on
//    every page that has two languages: /, /app/, /r/, /privacy/, /licenses/ and
//    their /id/ versions.
//  * With no choice, an English address goes to /id/ when the first language of the
//    browser starts with "id". /id/ pages do not move then, and nobody else does.
//  * Where local storage is blocked, nothing moves at all: a click on "EN" could
//    not be kept and would bounce back.
//  * No loop is possible: a page only moves when the choice differs from its own
//    language, and the page it moves to has that language.
(function () {
  var KEY = "lang";
  // The language menu opens without a script. This closes it again on a click
  // outside it and on Escape, on every page.
  var openMenu = function () {
    return document.querySelector("details.lang-menu[open]");
  };
  document.addEventListener("click", function (e) {
    var menu = openMenu();
    if (menu && !menu.contains(e.target)) menu.removeAttribute("open");
  });
  document.addEventListener("keydown", function (e) {
    var menu = e.key === "Escape" ? openMenu() : null;
    if (!menu) return;
    menu.removeAttribute("open");
    var pill = menu.querySelector("summary");
    if (pill) pill.focus();
  });
  var script = document.currentScript;
  if (!script || !script.src) return;
  // This script is at <root>assets/lang-init.js, so the site starts one level up.
  var root = new URL("../", script.src).pathname;
  var path = location.pathname;
  if (path.indexOf(root) !== 0) return;
  var rel = path.slice(root.length);
  var inId = rel.indexOf("id/") === 0;
  var page = inId ? rel.slice(3) : rel;
  if (page === "index.html") page = "";
  if (["", "app/", "r/", "privacy/", "licenses/"].indexOf(page) < 0) return;

  var saved = null;
  try {
    var v = localStorage.getItem(KEY);
    if (v === "en" || v === "id") saved = v;
  } catch (e) {
    // Blocked: no redirect, and the link below cannot remember anything either.
    return;
  }

  // Clicking the language link is a choice. After the link's own handlers, so that a
  // click that was cancelled is not a choice.
  document.addEventListener("click", function (e) {
    if (e.defaultPrevented) return;
    var link = e.target && e.target.closest ? e.target.closest("a[data-lang]") : null;
    if (!link) return;
    try {
      localStorage.setItem(KEY, link.getAttribute("data-lang"));
    } catch (err) {
      // Blocked after all: the link still works.
    }
  });

  var wants = saved;
  if (!wants) {
    // No choice yet: only an English address can move, and only where the choice
    // could be kept afterwards.
    if (inId) return;
    var first = (navigator.languages && navigator.languages[0]) || navigator.language || "";
    if (!/^id(-|_|$)/i.test(first)) return;
    try {
      localStorage.setItem("lang-probe", "1");
      localStorage.removeItem("lang-probe");
    } catch (e) {
      return;
    }
    wants = "id";
  }
  if (wants === (inId ? "id" : "en")) return;
  location.replace(root + (wants === "id" ? "id/" : "") + page + location.search + location.hash);
})();
