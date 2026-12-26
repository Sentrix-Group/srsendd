// The search of the licence page. Without it the page works as it is: this
// only hides the packages that do not match what was typed.
(function () {
  "use strict";
  var field = document.getElementById("licence-search");
  var list = document.getElementById("licence-list");
  var none = document.getElementById("licence-none");
  if (!field || !list || !none) return;
  var rows = Array.prototype.slice.call(list.children);
  var words = rows.map(function (row) {
    return row.textContent.toLowerCase();
  });
  field.parentNode.hidden = false;
  field.addEventListener("input", function () {
    var wanted = field.value.trim().toLowerCase();
    var shown = 0;
    rows.forEach(function (row, i) {
      var match = words[i].indexOf(wanted) !== -1;
      row.hidden = !match;
      if (match) shown += 1;
    });
    none.hidden = shown !== 0;
  });
})();
