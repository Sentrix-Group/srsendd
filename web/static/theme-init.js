// Applies a saved theme before the first paint. The WASM module loads too late
// for that and would flash the wrong theme.
try {
  var saved = localStorage.getItem("theme");
  if (saved === "light" || saved === "dark") document.documentElement.setAttribute("data-theme", saved);
} catch (e) {
  // Storage can be blocked. The page then follows the system.
}
