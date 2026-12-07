"use strict";
// mpfont preview page. Data: see data_json in src/preview.rs.
(() => {
  const $ = (s) => document.querySelector(s);
  const UPM = 1000; // proof size is "px per 1000 units"
  const KEY = "mpfont-preview";

  let D;                 // current data
  let G = [];            // glyphs
  let byName = new Map(), byCp = new Map();
  let maxNameLen = 1;
  let ext = { lo: -250, hi: 850 }; // font-wide vertical extent
  let lastJson = new Map();         // glyph name → data, to mark changes
  let changed = new Set();
  let view = null;                  // detail zoom: { n, x, y, w, h } in SVG units

  const st = Object.assign(
    { q: "", filter: "all", gsize: 120, tsize: 96, text: null, sel: null, points: true, fill: true, strokes: true, anchors: true },
    JSON.parse(sessionStorage.getItem(KEY) || "{}"),
  );
  const fromHash = decodeURIComponent((location.hash.match(/^#g=(.*)$/) || [])[1] || "");
  if (fromHash) st.sel = fromHash;
  const save = () => {
    sessionStorage.setItem(KEY, JSON.stringify(st));
    history.replaceState(null, "", st.sel ? "#g=" + encodeURIComponent(st.sel) : location.pathname);
  };

  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const r2 = (v) => Math.round(v * 100) / 100;
  const hex = (u) => "U+" + u.toString(16).toUpperCase().padStart(4, "0");
  const nonAscii = (s) => /[^\x00-\x7f]/.test(s);

  // ---- data -------------------------------------------------------------

  function contourD(c) {
    const n = c.length, k = c.findIndex((p) => p.t !== 0);
    if (k < 0) return "";
    let d = `M${c[k].x} ${c[k].y}`, pend = [];
    for (let i = 1; i <= n; i++) {
      const p = c[(k + i) % n];
      if (p.t === 0) pend.push(p);
      else if (pend.length === 2) { d += `C${pend[0].x} ${pend[0].y} ${pend[1].x} ${pend[1].y} ${p.x} ${p.y}`; pend = []; }
      else { d += `L${p.x} ${p.y}`; pend = []; }
    }
    return d + "Z";
  }

  function load(data) {
    D = data;
    G = D.glyphs;
    byName = new Map(); byCp = new Map(); maxNameLen = 1;
    const next = new Map();
    changed = new Set();
    let lo = 0, hi = 0;
    G.forEach((g, i) => {
      g.i = i;
      g.pts = g.c.map((flat) => {
        const a = [];
        for (let k = 0; k < flat.length; k += 3) a.push({ x: flat[k], y: flat[k + 1], t: flat[k + 2] });
        return a;
      });
      g.d = g.pts.map(contourD).join("");
      g.np = g.pts.reduce((s, c) => s + c.length, 0);
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
      for (const c of g.pts) for (const p of c) {
        if (p.t === 0) continue; // on-curve extent is enough for framing
        x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x); y1 = Math.max(y1, p.y);
      }
      g.bb = isFinite(x0) ? [x0, y0, x1, y1] : null;
      if (g.bb) { lo = Math.min(lo, g.bb[1]); hi = Math.max(hi, g.bb[3]); }
      g.errs = D.errors.filter((p) => p.file && p.file === g.f);
      g.warns = D.warnings.filter((p) => p.file === g.f);
      byName.set(g.n, g);
      for (const u of g.u) if (!byCp.has(u)) byCp.set(u, g);
      if (nonAscii(g.n)) maxNameLen = Math.max(maxNameLen, [...g.n].length);
      const j = JSON.stringify([g.c, g.w, g.a, g.s, g.u]);
      next.set(g.n, j);
      if (lastJson.size && lastJson.get(g.n) !== j) changed.add(g.n);
    });
    for (const y of D.guides) { lo = Math.min(lo, y); hi = Math.max(hi, y); }
    if (hi - lo < 1) { lo = -250; hi = 850; }
    ext = { lo, hi };
    lastJson = next;
  }

  // ---- header and problems ----------------------------------------------

  function renderHeader() {
    $("#src").textContent = [D.title, ...D.settings].filter(Boolean).join("  ·  ");
    const e = D.errors.length, w = D.warnings.length;
    $("#stats").innerHTML =
      `<b>${G.length}</b> glyphs from <b>${D.files}</b> files · ` +
      `<span class="${e ? "e" : ""}">${e} error${e === 1 ? "" : "s"}</span> · ` +
      `<span class="${w ? "w" : ""}">${w} warning${w === 1 ? "" : "s"}</span>`;
    document.title = `${e ? "✗ " : ""}mpfont preview · ${D.title}`;
  }

  function fileLink(f) {
    return f ? `<button class="flink" data-file="${esc(f)}">${esc(f)}</button>` : "";
  }

  function renderProblems() {
    let h = "";
    if (D.errors.length) {
      h += `<details class="errors" open><summary>${D.errors.length} error${D.errors.length === 1 ? "" : "s"}</summary>`;
      for (const p of D.errors) h += `<div>${fileLink(p.file)}<pre>${esc(p.msg)}</pre></div>`;
      h += "</details>";
    }
    if (D.warnings.length) {
      h += `<details class="warnings"><summary>${D.warnings.length} warning${D.warnings.length === 1 ? "" : "s"}</summary><ul>`;
      for (const p of D.warnings) h += `<li>${fileLink(p.file)}: ${esc(p.msg)}</li>`;
      h += "</ul></details>";
    }
    $("#problems").innerHTML = h;
  }

  // ---- grid -------------------------------------------------------------

  function matches(g, q) {
    if (!q) return true;
    const ql = q.toLowerCase();
    if (g.n.toLowerCase().includes(ql) || g.f.toLowerCase().includes(ql)) return true;
    const h = q.match(/^(?:U\+|0x|uni)?([0-9a-fA-F]{4,6})$/);
    if (h && g.u.includes(parseInt(h[1], 16))) return true;
    const cs = [...q];
    return cs.length === 1 && g.u.includes(q.codePointAt(0));
  }

  function passes(g) {
    switch (st.filter) {
      case "encoded": return g.u.length > 0;
      case "unencoded": return g.u.length === 0;
      case "anchors": return g.a.length > 0;
      case "problems": return g.errs.length + g.warns.length > 0;
      case "changed": return changed.has(g.n);
      default: return true;
    }
  }

  const shown = () => G.filter((g) => passes(g) && matches(g, st.q.trim()));

  function tileSvg(g) {
    const H = ext.hi - ext.lo, pad = H * 0.06;
    const left = Math.min(0, g.bb ? g.bb[0] : 0), right = Math.max(g.w, g.bb ? g.bb[2] : 0);
    const W = Math.max(right - left, H), cx = (left + right) / 2;
    const x0 = cx - W / 2 - pad;
    return `<svg viewBox="${x0} ${-(ext.hi + pad)} ${W + 2 * pad} ${H + 2 * pad}" aria-hidden="true"><g transform="scale(1,-1)">` +
      `<rect class="adv" x="0" y="${ext.lo}" width="${g.w}" height="${H}"/>` +
      `<line class="base" x1="${x0}" x2="${x0 + W + 2 * pad}" y1="0" y2="0"/>` +
      `<path class="ink" d="${g.d}"/></g></svg>`;
  }

  function renderGrid() {
    document.documentElement.style.setProperty("--tile", st.gsize + "px");
    const list = shown();
    $("#count").textContent = list.length === G.length ? "" : `${list.length} of ${G.length} shown`;
    if (!list.length) { $("#grid").innerHTML = `<div class="empty">No glyphs match.</div>`; return; }
    $("#grid").innerHTML = list.map((g) => {
      const cls = ["tile"];
      if (g.n === st.sel) cls.push("sel");
      if (g.errs.length) cls.push("err"); else if (g.warns.length) cls.push("warn");
      if (changed.has(g.n)) cls.push("chg");
      const cp = g.u.length ? hex(g.u[0]) : "—";
      return `<button class="${cls.join(" ")}" data-n="${esc(g.n)}" title="${esc(g.n)} · ${esc(g.f)}">${tileSvg(g)}` +
        `<span class="nm">${esc(g.n)}</span><span class="cp">${cp}</span></button>`;
    }).join("");
  }

  // ---- detail -----------------------------------------------------------

  /** Default detail frame: advance box, outline, anchors, font extent. */
  function frame(g) {
    let left = Math.min(0, g.bb ? g.bb[0] : 0), right = Math.max(g.w, g.bb ? g.bb[2] : 0);
    for (const c of g.pts) for (const p of c) { left = Math.min(left, p.x); right = Math.max(right, p.x); }
    for (const a of g.a) { left = Math.min(left, a[1]); right = Math.max(right, a[1]); }
    let lo = ext.lo, hi = ext.hi;
    for (const c of g.pts) for (const p of c) { lo = Math.min(lo, p.y); hi = Math.max(hi, p.y); }
    for (const a of g.a) { lo = Math.min(lo, a[2]); hi = Math.max(hi, a[2]); }
    const span = Math.max(right - left, hi - lo), pad = span * 0.07;
    return { x: left - pad, y: -(hi + pad), w: right - left + 2 * pad, h: hi - lo + 2 * pad };
  }

  function detailSvg(g) {
    const H = ext.hi - ext.lo;
    const f = view && view.n === g.n ? view : frame(g);
    const vx = f.x, vy = f.y, vw = f.w, vh = f.h;
    const r = Math.max(vw, vh) * 0.0075;
    let s = `<svg viewBox="${vx} ${vy} ${vw} ${vh}" preserveAspectRatio="xMidYMid meet"><g transform="scale(1,-1)">`;
    s += `<rect class="adv" x="0" y="${ext.lo}" width="${g.w}" height="${H}"/>`;
    s += `<line class="base" x1="${vx}" x2="${vx + vw}" y1="0" y2="0"/>`;
    for (const y of D.guides) s += `<line class="guide" x1="${vx}" x2="${vx + vw}" y1="${y}" y2="${y}"/>`;
    s += `<path class="ink" d="${g.d}"/>`;
    if (st.strokes) for (const d of g.s) s += `<path class="stroke" d="${d}"/>`;
    if (st.points) {
      for (const c of g.pts) {
        const n = c.length;
        c.forEach((p, i) => {
          if (p.t !== 0) return;
          const prev = c[(i + n - 1) % n], next = c[(i + 1) % n];
          const q = prev.t !== 0 ? prev : next;
          s += `<line class="hl" x1="${q.x}" y1="${q.y}" x2="${p.x}" y2="${p.y}"/>`;
        });
      }
      for (const c of g.pts) {
        c.forEach((p, i) => {
          const tip = `<title>${r2(p.x)}, ${r2(p.y)} · ${["off-curve", "curve", "line", "point"][p.t]}${i === 0 ? " · start" : ""}</title>`;
          if (i === 0) s += `<circle class="start" cx="${p.x}" cy="${p.y}" r="${r * 2}"/>`;
          if (p.t === 0) s += `<circle class="off" cx="${p.x}" cy="${p.y}" r="${r * 0.8}">${tip}</circle>`;
          else if (p.t === 2) s += `<rect class="lpt" x="${p.x - r}" y="${p.y - r}" width="${2 * r}" height="${2 * r}">${tip}</rect>`;
          else s += `<circle class="on" cx="${p.x}" cy="${p.y}" r="${r}">${tip}</circle>`;
        });
      }
    }
    if (st.anchors) {
      for (const [name, x, y] of g.a) {
        const k = r * 2.4;
        s += `<path class="anc" d="M${x - k} ${y}h${2 * k}M${x} ${y - k}v${2 * k}"><title>${esc(name)}: ${r2(x)}, ${r2(y)}</title></path>`;
        s += `<text class="anct" x="${x + k * 1.2}" y="${-(y + k * 0.5)}" transform="scale(1,-1)" font-size="${r * 6}">${esc(name)}</text>`;
      }
    }
    return s + "</g></svg>";
  }

  function renderDetail() {
    const el = $("#detail");
    const g = st.sel != null ? byName.get(st.sel) : null;
    if (!g) { el.hidden = true; return; }
    el.hidden = false;
    el.classList.toggle("outline", !st.fill);
    const lsb = g.bb ? g.bb[0] : null, rsb = g.bb ? g.w - g.bb[2] : null;
    const chars = g.u.map((u) => `${esc(String.fromCodePoint(u))} ${hex(u)}`).join(", ") || "none";
    const tog = (k, label) => `<label><input type="checkbox" data-tog="${k}" ${st[k] ? "checked" : ""}> ${label}</label>`;
    let h = `<div class="dhead"><button data-step="-1" title="Previous (←)">←</button><h2>${esc(g.n)}</h2>` +
      `<button data-step="1" title="Next (→)">→</button><button data-close title="Close (Esc)">✕</button></div>`;
    h += `<div class="dsvg"><div class="wrap">${detailSvg(g)}</div><span class="cursor" id="cursor"></span></div>`;
    h += `<div class="hint">Scroll to zoom · drag to pan · double-click to reset</div>`;
    h += `<div class="toggles">${tog("fill", "Fill")}${tog("points", "Points")}${tog("anchors", "Anchors")}${tog("strokes", "Draw strokes")}</div>`;
    h += `<div class="legend"><i class="k-on">● curve</i><i class="k-l">■ line</i><i class="k-off">○ off-curve</i><i>◯ start point</i><i class="k-a">+ anchor</i><i class="k-s">- - draw (not exported)</i></div>`;
    h += `<table class="info">` +
      `<tr><th>Unicode</th><td>${chars}</td></tr>` +
      `<tr><th>File</th><td>${esc(g.f)}</td></tr>` +
      `<tr><th>Advance</th><td>${r2(g.w)}</td></tr>` +
      (g.bb ? `<tr><th>Side bearings</th><td>L ${r2(lsb)} · R ${r2(rsb)}</td></tr>` +
        `<tr><th>Bounds</th><td>x ${r2(g.bb[0])} … ${r2(g.bb[2])} · y ${r2(g.bb[1])} … ${r2(g.bb[3])}</td></tr>` : "") +
      `<tr><th>Outline</th><td>${g.pts.length} contour${g.pts.length === 1 ? "" : "s"} · ${g.np} points (${g.pts.map((c) => c.length).join(" + ") || 0})</td></tr>` +
      `<tr><th>Anchors</th><td>${g.a.map(([n, x, y]) => `${esc(n)} (${r2(x)}, ${r2(y)})`).join(", ") || "none"}</td></tr>` +
      (g.s.length ? `<tr><th>Draw strokes</th><td>${g.s.length} (preview only)</td></tr>` : "") +
      `</table>`;
    if (g.errs.length || g.warns.length) {
      h += `<div class="dprob">`;
      for (const p of g.errs) h += `<pre>${esc(p.msg)}</pre>`;
      if (g.warns.length) h += `<ul>${g.warns.map((p) => `<li>${esc(p.msg)}</li>`).join("")}</ul>`;
      h += `</div>`;
    }
    el.innerHTML = h;
    const wrap = el.querySelector(".wrap"), cur = el.querySelector("#cursor");
    const svgPoint = (ev) => {
      const m = wrap.querySelector("svg").getScreenCTM();
      return m ? new DOMPoint(ev.clientX, ev.clientY).matrixTransform(m.inverse()) : null;
    };
    const redraw = () => (wrap.innerHTML = detailSvg(g));
    const current = () => (view && view.n === g.n ? view : Object.assign({ n: g.n }, frame(g)));
    wrap.addEventListener("mousemove", (ev) => {
      const p = svgPoint(ev);
      if (p) cur.textContent = `${Math.round(p.x)}, ${Math.round(-p.y)}`;
    });
    wrap.addEventListener("mouseleave", () => (cur.textContent = ""));
    wrap.addEventListener("wheel", (ev) => {
      ev.preventDefault();
      const p = svgPoint(ev);
      if (!p) return;
      const v = current(), k = Math.exp(ev.deltaY * 0.0015);
      view = { n: g.n, x: p.x - (p.x - v.x) * k, y: p.y - (p.y - v.y) * k, w: v.w * k, h: v.h * k };
      redraw();
    }, { passive: false });
    let drag = null;
    wrap.addEventListener("pointerdown", (ev) => {
      const m = wrap.querySelector("svg").getScreenCTM();
      if (!m || ev.button !== 0) return;
      drag = { x: ev.clientX, y: ev.clientY, v: current(), u: 1 / m.a };
      wrap.setPointerCapture(ev.pointerId);
      wrap.classList.add("drag");
    });
    wrap.addEventListener("pointermove", (ev) => {
      if (!drag) return;
      const { v, u } = drag;
      view = { n: g.n, x: v.x - (ev.clientX - drag.x) * u, y: v.y - (ev.clientY - drag.y) * u, w: v.w, h: v.h };
      redraw();
    });
    const stop = () => { drag = null; wrap.classList.remove("drag"); };
    wrap.addEventListener("pointerup", stop);
    wrap.addEventListener("pointercancel", stop);
    wrap.addEventListener("dblclick", () => { view = null; redraw(); });
  }

  function select(name, scroll) {
    st.sel = name;
    save();
    for (const t of document.querySelectorAll(".tile.sel")) t.classList.remove("sel");
    const t = name != null ? document.querySelector(`.tile[data-n="${CSS.escape(name)}"]`) : null;
    if (t) { t.classList.add("sel"); if (scroll) t.scrollIntoView({ block: "nearest" }); }
    renderDetail();
    renderProof();
  }

  function step(k) {
    const list = shown();
    if (!list.length) return;
    const i = list.findIndex((g) => g.n === st.sel);
    const j = i < 0 ? 0 : (i + k + list.length) % list.length;
    select(list[j].n, true);
  }

  // ---- text proof -------------------------------------------------------

  function segment(text) {
    const cs = [...text], out = [];
    for (let i = 0; i < cs.length;) {
      let g = null, len = 1;
      for (let L = Math.min(maxNameLen, cs.length - i); L >= 2; L--) {
        const s = cs.slice(i, i + L).join("");
        if (nonAscii(s) && byName.has(s)) { g = byName.get(s); len = L; break; }
      }
      if (!g) g = byCp.get(cs[i].codePointAt(0)) || null;
      out.push({ g, ch: cs.slice(i, i + len).join("") });
      i += len;
    }
    return out;
  }

  function defaultText() {
    const has = (s) => [...s].every((c) => c === " " || byCp.has(c.codePointAt(0)) || byName.has(c));
    const samples = ["മലയാളം Hamburgefontsiv 0123456789", "Hamburgefontsiv 0123456789", "മലയാളം"];
    const ok = samples.find(has);
    if (ok) return ok;
    return G.filter((g) => g.u.length).slice(0, 40).map((g) => String.fromCodePoint(g.u[0])).join("");
  }

  function renderProof() {
    const text = st.text ?? defaultText();
    if ($("#text").value !== text) $("#text").value = text;
    const box = $("#line");
    const scale = st.tsize / UPM;
    const H = ext.hi - ext.lo;
    const maxW = Math.max(200, box.clientWidth - 4) / scale;
    const space = byCp.get(32) ? byCp.get(32).w : UPM / 4;
    // lay out by words, wrapping at the box width
    const lines = [[]];
    let x = 0;
    for (const word of text.split(/( )/)) {
      if (word === "") continue;
      const segs = word === " " ? [{ g: byCp.get(32) || null, ch: " ", space: true }] : segment(word);
      const w = segs.reduce((s, q) => s + (q.space ? space : q.g ? q.g.w : UPM / 2), 0);
      if (x + w > maxW && lines[lines.length - 1].length && word !== " ") { lines.push([]); x = 0; }
      if (word === " " && x === 0) continue;
      for (const q of segs) { lines[lines.length - 1].push(q); }
      x += w;
    }
    let svgs = "";
    for (const line of lines) {
      let s = "", px = 0;
      for (const q of line) {
        if (q.space) { px += space; continue; }
        if (q.g) {
          s += `<g class="g${q.g.n === st.sel ? " sel" : ""}" data-n="${esc(q.g.n)}" transform="translate(${px},0)"><title>${esc(q.g.n)}</title>` +
            `<rect x="0" y="${ext.lo}" width="${q.g.w}" height="${H}" fill="transparent"/><path class="ink" d="${q.g.d}"/></g>`;
          px += q.g.w;
        } else {
          const w = UPM / 2;
          s += `<g class="miss" transform="translate(${px},0)"><title>no glyph for ${esc(q.ch)}</title>` +
            `<rect x="${w * 0.1}" y="0" width="${w * 0.8}" height="${H * 0.6}"/>` +
            `<text x="${w / 2}" y="${-H * 0.25}" transform="scale(1,-1)" text-anchor="middle" font-size="${H * 0.3}">${esc(q.ch)}</text></g>`;
          px += w;
        }
      }
      const w = Math.max(px, 1);
      svgs += `<svg width="${w * scale}" height="${H * scale}" viewBox="0 ${-ext.hi} ${w} ${H}"><g transform="scale(1,-1)">${s}</g></svg>`;
    }
    box.innerHTML = svgs;
  }

  // ---- events -----------------------------------------------------------

  function renderAll() {
    renderHeader();
    renderProblems();
    renderGrid();
    renderDetail();
    renderProof();
  }

  $("#q").value = st.q;
  $("#filter").value = st.filter;
  $("#gsize").value = st.gsize;
  $("#tsize").value = st.tsize;

  $("#q").addEventListener("input", (e) => { st.q = e.target.value; save(); renderGrid(); });
  $("#filter").addEventListener("change", (e) => { st.filter = e.target.value; save(); renderGrid(); });
  $("#gsize").addEventListener("input", (e) => { st.gsize = +e.target.value; save(); document.documentElement.style.setProperty("--tile", st.gsize + "px"); });
  $("#tsize").addEventListener("input", (e) => { st.tsize = +e.target.value; save(); renderProof(); });
  $("#text").addEventListener("input", (e) => { st.text = e.target.value; save(); renderProof(); });
  $("#grid").addEventListener("click", (e) => { const t = e.target.closest(".tile"); if (t) select(t.dataset.n === st.sel ? null : t.dataset.n); });
  $("#line").addEventListener("click", (e) => { const t = e.target.closest(".g"); if (t) select(t.dataset.n, true); });
  $("#problems").addEventListener("click", (e) => {
    const b = e.target.closest(".flink");
    if (!b) return;
    const g = G.find((g) => g.f === b.dataset.file);
    if (g) select(g.n, true);
  });
  $("#detail").addEventListener("click", (e) => {
    if (e.target.closest("[data-close]")) select(null);
    const s = e.target.closest("[data-step]");
    if (s) step(+s.dataset.step);
  });
  $("#detail").addEventListener("change", (e) => {
    const k = e.target.dataset.tog;
    if (k) { st[k] = e.target.checked; save(); renderDetail(); }
  });
  document.addEventListener("keydown", (e) => {
    const typing = /^(INPUT|SELECT|TEXTAREA)$/.test(document.activeElement?.tagName) && document.activeElement.type !== "checkbox";
    if (e.key === "/" && !typing) { e.preventDefault(); $("#q").focus(); return; }
    if (typing) { if (e.key === "Escape") document.activeElement.blur(); return; }
    if (e.key === "Escape" && st.sel != null) select(null);
    else if (e.key === "ArrowRight" && st.sel != null) { e.preventDefault(); step(1); }
    else if (e.key === "ArrowLeft" && st.sel != null) { e.preventDefault(); step(-1); }
  });
  let resizeTimer;
  addEventListener("resize", () => { clearTimeout(resizeTimer); resizeTimer = setTimeout(renderProof, 100); });

  load(JSON.parse($("#data").textContent));
  if (st.sel != null && !byName.has(st.sel)) st.sel = null;
  renderAll();
  if (st.sel != null) document.querySelector(".tile.sel")?.scrollIntoView({ block: "nearest" });

  // ---- live updates (mpfont preview --watch) ----------------------------

  if (D.version != null) {
    const live = $("#live");
    live.hidden = false;
    live.textContent = "● live";
    let busy = false;
    setInterval(async () => {
      if (busy) return;
      busy = true;
      try {
        const v = +(await (await fetch("/version", { cache: "no-store" })).text());
        live.classList.remove("off");
        live.textContent = "● live";
        if (v !== D.version) {
          const data = await (await fetch("/data", { cache: "no-store" })).json();
          const y = scrollY;
          load(data);
          renderAll();
          scrollTo(0, y);
        }
      } catch (_) {
        live.classList.add("off");
        live.textContent = "● disconnected";
      } finally {
        busy = false;
      }
    }, 500);
  }
})();
