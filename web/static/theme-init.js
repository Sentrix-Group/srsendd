// Applies the saved theme and animation choice before the first paint. The WASM
// module loads too late for that: the theme would flash and parcels would move.
try {
  var saved = localStorage.getItem("theme");
  if (saved === "light" || saved === "dark") document.documentElement.setAttribute("data-theme", saved);
  if (localStorage.getItem("motion") === "paused") document.documentElement.setAttribute("data-motion", "off");
} catch (e) {
  // Storage can be blocked. The page then follows the system settings.
}
