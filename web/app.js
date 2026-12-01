(function () {
  'use strict';
  var q = document.getElementById('q');
  var grid = document.getElementById('grid');
  var empty = document.getElementById('empty');
  if (!q || !grid) return;
  var cards = Array.prototype.slice.call(grid.children);
  var chips = Array.prototype.slice.call(document.querySelectorAll('.chip'));
  var cat = '';

  function apply() {
    var s = q.value.trim().toLowerCase();
    var shown = 0;
    cards.forEach(function (li) {
      var ok = (!cat || li.getAttribute('data-cat') === cat) &&
               (!s || li.getAttribute('data-q').indexOf(s) !== -1);
      li.hidden = !ok;
      if (ok) shown++;
    });
    empty.hidden = shown !== 0;
  }

  q.addEventListener('input', apply);
  chips.forEach(function (chip) {
    chip.addEventListener('click', function () {
      cat = chip.getAttribute('data-cat') || '';
      chips.forEach(function (c) { c.setAttribute('aria-pressed', c === chip ? 'true' : 'false'); });
      apply();
    });
  });
})();
