(function () {
  'use strict';

  var root = document.getElementById('pages');
  var statusEl = document.getElementById('status');
  var pgEl = document.getElementById('pg');
  var zin = document.getElementById('zin');
  var zout = document.getElementById('zout');
  var pdfUrl = root.getAttribute('data-pdf');
  var bookId = root.getAttribute('data-id');

  // pdf.js 3.x подключается как обычный скрипт. Сначала ищем копию рядом с программой
  // (папка web/vendor), если её нет — берём из CDN.
  var LOCAL = '/static/vendor/';
  var CDN = 'https://cdnjs.cloudflare.com/ajax/libs/pdf.js/3.11.174/';

  var ZOOMS = [1, 1.25, 1.5, 2, 2.5, 3];
  var zoomIdx = 0;
  var pdf = null;
  var holders = [];
  var rendered = {};
  var generation = 0;
  var ratio = 1.414;
  var current = 1;
  var observer = null;
  var lastWidth = 0;

  function say(msg, isError) {
    statusEl.textContent = msg;
    statusEl.hidden = !msg;
    statusEl.className = 'status' + (isError ? ' error' : '');
  }

  function fail(msg) {
    statusEl.hidden = false;
    statusEl.className = 'status error';
    statusEl.textContent = msg + ' ';
    var a = document.createElement('a');
    a.href = pdfUrl;
    a.textContent = 'Открыть PDF напрямую';
    statusEl.appendChild(a);
    root.setAttribute('aria-busy', 'false');
  }

  function loadScript(src) {
    return new Promise(function (resolve, reject) {
      var s = document.createElement('script');
      s.src = src;
      var timer = setTimeout(function () { reject(new Error('timeout ' + src)); }, 12000);
      s.onload = function () { clearTimeout(timer); resolve(); };
      s.onerror = function () { clearTimeout(timer); reject(new Error('script ' + src)); };
      document.head.appendChild(s);
    });
  }

  function loadPdfJs() {
    return loadScript(LOCAL + 'pdf.min.js')
      .then(function () { return LOCAL; })
      .catch(function () {
        return loadScript(CDN + 'pdf.min.js').then(function () { return CDN; });
      });
  }

  function store(key, val) {
    try { localStorage.setItem(key, String(val)); } catch (e) { /* приватный режим */ }
  }
  function restore(key) {
    try { return localStorage.getItem(key); } catch (e) { return null; }
  }

  function pageWidth() {
    var avail = Math.min(document.documentElement.clientWidth, 900);
    return Math.round((avail - 16) * ZOOMS[zoomIdx]);
  }

  function build() {
    generation++;
    rendered = {};
    if (observer) observer.disconnect();
    root.textContent = '';
    holders = [];
    var w = pageWidth();
    var h = Math.round(w * ratio);
    observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) {
        if (en.isIntersecting) renderPage(Number(en.target.getAttribute('data-n')));
      });
    }, { rootMargin: '700px 0px' });
    for (var n = 1; n <= pdf.numPages; n++) {
      var d = document.createElement('div');
      d.className = 'pg';
      d.setAttribute('data-n', n);
      d.style.width = w + 'px';
      d.style.height = h + 'px';
      root.appendChild(d);
      holders.push(d);
      observer.observe(d);
    }
    lastWidth = document.documentElement.clientWidth;
    updatePage();
  }

  function renderPage(n) {
    if (!pdf || rendered[n]) return;
    rendered[n] = 'pending';
    var gen = generation;
    pdf.getPage(n).then(function (page) {
      if (gen !== generation) return;
      var holder = holders[n - 1];
      var w = holder.clientWidth;
      var v1 = page.getViewport({ scale: 1 });
      var scale = w / v1.width;
      holder.style.height = Math.round(v1.height * scale) + 'px';
      var dpr = Math.min(window.devicePixelRatio || 1, 2);
      var pixels = (v1.width * scale * dpr) * (v1.height * scale * dpr);
      if (pixels > 6000000) dpr = dpr * Math.sqrt(6000000 / pixels);
      var vp = page.getViewport({ scale: scale * dpr });
      var canvas = document.createElement('canvas');
      canvas.width = Math.floor(vp.width);
      canvas.height = Math.floor(vp.height);
      canvas.setAttribute('role', 'img');
      canvas.setAttribute('aria-label', 'Страница ' + n);
      var ctx = canvas.getContext('2d');
      return page.render({ canvasContext: ctx, viewport: vp }).promise.then(function () {
        if (gen !== generation) return;
        holder.appendChild(canvas);
        rendered[n] = 'done';
      });
    }).catch(function () {
      if (gen === generation) rendered[n] = false;
    });
  }

  function currentPage() {
    var y = window.scrollY + window.innerHeight * 0.35;
    var lo = 0, hi = holders.length - 1, ans = 0;
    while (lo <= hi) {
      var mid = (lo + hi) >> 1;
      if (holders[mid].offsetTop <= y) { ans = mid; lo = mid + 1; } else { hi = mid - 1; }
    }
    return ans + 1;
  }

  var saveTimer = null;
  function updatePage() {
    if (!pdf) return;
    current = currentPage();
    pgEl.textContent = current + ' / ' + pdf.numPages;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(function () { store('qc-page-' + bookId, current); }, 400);
  }

  var ticking = false;
  window.addEventListener('scroll', function () {
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(function () { ticking = false; updatePage(); });
  }, { passive: true });

  function goTo(n) {
    var h = holders[Math.max(1, Math.min(n, holders.length)) - 1];
    if (h) window.scrollTo(0, h.offsetTop - 56);
  }

  function setZoom(delta) {
    var next = Math.max(0, Math.min(ZOOMS.length - 1, zoomIdx + delta));
    if (next === zoomIdx || !pdf) return;
    var keep = current;
    zoomIdx = next;
    build();
    goTo(keep);
  }
  zin.addEventListener('click', function () { setZoom(1); });
  zout.addEventListener('click', function () { setZoom(-1); });

  var resizeTimer = null;
  window.addEventListener('resize', function () {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(function () {
      if (!pdf || document.documentElement.clientWidth === lastWidth) return;
      var keep = current;
      build();
      goTo(keep);
    }, 250);
  });

  loadPdfJs().then(function (base) {
    var lib = window.pdfjsLib;
    lib.GlobalWorkerOptions.workerSrc = base + 'pdf.worker.min.js';
    return lib.getDocument({ url: pdfUrl, disableAutoFetch: true }).promise;
  }).then(function (doc) {
    pdf = doc;
    return doc.getPage(1);
  }).then(function (first) {
    var v = first.getViewport({ scale: 1 });
    ratio = v.height / v.width;
    build();
    say('');
    root.setAttribute('aria-busy', 'false');
    var saved = parseInt(restore('qc-page-' + bookId), 10);
    if (saved > 1) goTo(saved);
  }).catch(function () {
    fail('Не удалось открыть читалку (возможно, нет интернета для загрузки pdf.js).');
  });
})();
