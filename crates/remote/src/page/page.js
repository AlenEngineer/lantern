"use strict";
const $ = id => document.getElementById(id);
const token = new URLSearchParams(location.search).get("t") || "";
let state = null;     // the last snapshot
let heard = 0;        // when it arrived, for counting a video or a start on
let picked = null;    // the step tapped in the menu, waiting for "Show now"
let dragging = null;  // seconds, while the time bar is held
let hit = null;       // the result tapped, waiting for Send
let typed = null;     // the timer that waits for typing to pause
let loud = 0;         // the volume the slider shows, 0 to 1
let loudHeld = false; // whether the volume slider is held
let loudLet = 0;      // when it was let go: the computer says so a moment later
let loudSent = 0;     // when a volume was last sent

const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};
function say(words) {
  $("said").textContent = words;
  $("said").style.bottom = $("transport").offsetHeight + 24 + "px";
  $("said").classList.add("shown");
  clearTimeout(say.timer);
  say.timer = setTimeout(() => $("said").classList.remove("shown"), 1600);
}
function send(command, quiet) {
  if (!quiet && navigator.vibrate) navigator.vibrate(8);
  fetch("/do?t=" + encodeURIComponent(token), { method: "POST", body: JSON.stringify(command) })
    .catch(() => link(false));
}
function clock(seconds) {
  seconds = Math.max(0, Math.floor(seconds));
  const h = Math.floor(seconds / 3600), m = Math.floor(seconds / 60) % 60, s = seconds % 60;
  const two = n => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}
function veil(title, text) {
  $("veil").classList.toggle("shown", !!title);
  $("veil-title").textContent = title || "";
  $("veil-text").textContent = text || "";
}
function link(up) { $("link").classList.toggle("up", up); }
// The phone's view of the computer: "plan" while it plans; in Show, "run"
// where a plan plays (the phone is its clicker) and "live" where none does
// (the phone looks things up and shows them).
const mode = () => !state || state.mode !== "show" ? "plan" : state.planned ? "run" : "live";

/* Where a playing video is now: the page counts on from what it was told. */
function position() {
  const t = state && state.live && state.live.timed;
  if (!t) return 0;
  const on = t.playing ? (Date.now() - heard) / 1000 : 0;
  const at = t.position + on;
  return t.length == null ? at : Math.min(at, t.length);
}
function drawTime() {
  const t = state && state.live && state.live.timed;
  $("time").hidden = !t;
  if (!t) return;
  const at = dragging == null ? position() : dragging;
  const track = $("bar").querySelector(".track");
  track.style.visibility = t.length ? "visible" : "hidden";
  if (t.length) {
    const part = Math.min(1, at / t.length) * 100 + "%";
    track.querySelector("i").style.width = part;
    track.querySelector("b").style.left = part;
  }
  $("times").textContent = t.length == null ? "live" : `${clock(at)} / ${clock(t.length)}`;
  $("play-icon").setAttribute("href", t.playing ? "#i-pause" : "#i-play");
}
function drawCountdown() {
  const starts = state && state.starts;
  const left = starts && starts.in_seconds != null ? starts.in_seconds - (Date.now() - heard) / 1000 : null;
  $("plan-start").textContent = !starts ? "No start time set" : left != null && left > 0 ? `Starts at ${starts.at}` : `Was to start at ${starts.at}`;
  $("countdown").hidden = !(left > 0);
  if (left > 0) $("countdown").textContent = clock(left);
}

function draw() {
  const s = state, m = mode();
  const colors = s.colors || {};
  const role = { ground: "surface", card: "container", raised: "highest", text: "on", dim: "on-var", accent: "primary", on_accent: "on-primary", live: "tertiary", danger: "error" };
  for (const [name, value] of Object.entries(colors))
    if (value && role[name]) document.documentElement.style.setProperty("--" + role[name], value);
  const planning = m === "plan";
  document.body.classList.toggle("in-live", m === "live");
  if (planning) { closeMenu(); closeVol(); }

  $("mode").textContent = planning ? "Plan" : "Show";
  $("mode").className = "chip " + (planning ? "plain" : "live");
  $("plan-name").textContent = s.plan ? s.plan.name || "Untitled plan" : "Lantern";
  $("planning").hidden = !planning;
  $("plan-plan").textContent = s.plan ? s.plan.name || "Untitled plan" : "";
  drawCountdown();
  $("stage").hidden = planning;
  for (const id of ["transport", "menu", "dim"]) $(id).hidden = m !== "run";
  if (m !== "run") closeMenu();
  if (m !== "live" && built) { built = null; view = { screen: "home" }; }
  $("upnext").hidden = planning || m === "live" || !s.next;
  $("live").hidden = m !== "live";

  const notes = s.notes || [];
  $("pace").hidden = planning || m === "live" || !notes.length;
  $("pace-text").textContent = notes.map(note => note.text).join(" · ");
  const worst = notes.some(note => note.pace === "over") ? "over" : notes.some(note => note.pace === "tight") ? "tight" : null;
  $("pace-word").hidden = !worst;
  $("pace-word").textContent = worst || "";
  $("pace-word").className = "chip " + (worst === "over" ? "danger" : "live");

  const live = s.live;
  const tag = s.blackout ? ["blackout", "danger"] : live ? ["● live", "live"] : ["empty", "plain"];
  for (const id of ["stage-tag", "stage-chip"]) {
    $(id).textContent = tag[0];
    $(id).className = `chip ${id === "stage-tag" ? "over " : ""}${tag[1]}`;
  }
  $("picture").style.visibility = s.blackout ? "hidden" : "visible";
  $("live-title").textContent = live ? live.title : "Nothing on stage";
  $("live-facts").textContent = live ? live.facts : "";
  $("live-facts").hidden = !(live && live.facts);
  $("live-failed").hidden = !(live && live.failed);
  $("live-failed").textContent = live && live.failed ? "Can't show this: " + live.failed : "";
  drawTime();
  drawSlides(live && !live.timed ? live.slides : null);
  drawExtras();

  $("lift").hidden = !s.blackout;
  $("black").textContent = s.blackout ? "Lift the blackout" : "Blackout";
  if (s.next) {
    $("upnext-title").textContent = s.next.title;
    $("upnext-detail").textContent = s.next.detail || "";
  }
  drawSound();
  drawSteps();
  drawLive();
  placeMenu();
}

/* A deck's slides as a row of numbers, the one on stage in its tint;
   a long deck shows the few around it. */
function drawSlides(slides) {
  $("slides").hidden = !(slides && slides.of && slides.of > 1);
  if ($("slides").hidden) return;
  const most = 9, of = slides.of, at = slides.at;
  const first = Math.max(1, Math.min(at - Math.floor(most / 2), of - most + 1));
  const numbers = [];
  for (let n = first; n <= Math.min(of, first + most - 1); n++) numbers.push(n);
  $("slides").replaceChildren(...numbers.map(n => el("span", n === at ? "on" : "", n)));
}

/* What the slide on stage plays or links to, the way back to the deck,
   and the way back to the plan. */
function drawExtras() {
  const s = state, live = s.live;
  const parts = [];
  for (const [n, item] of (live && !s.blackout ? live.attached || [] : []).entries()) {
    const button = el("button", "pill plain");
    button.innerHTML = `<svg class="i"><use href="#${item.picture ? "i-picture" : "i-attach"}"/></svg>`;
    button.append(item.name);
    button.onclick = () => { send({ do: "attachment", n }); say("On stage: " + item.name); };
    parts.push(button);
  }
  if (live && live.back) {
    const back = el("button", "pill plain", "Back to slide " + live.back);
    back.onclick = () => send({ do: "prev" });
    parts.push(back);
  }
  if (s.off_plan) {
    const resume = el("button", "pill next", "Back to the plan");
    resume.onclick = () => send({ do: "resume" });
    parts.push(resume);
  }
  $("extras").hidden = !parts.length;
  $("extras").replaceChildren(...parts);
}

/* The plan in the menu, with the desktop's markers. */
function drawSteps() {
  const box = $("steps"), plan = state.plan;
  const steps = plan ? plan.steps.filter(step => step.kind !== "section") : [];
  const at = steps.findIndex(step => step.place === "current");
  $("handle-text").textContent = document.body.classList.contains("menu-open") ? "Close"
    : !steps.length ? "Plan" : at >= 0 ? `Plan · step ${at + 1} of ${steps.length}` : `Plan · ${steps.length} steps`;
  if (!steps.length) {
    box.replaceChildren(el("div", "", plan ? "This plan has no steps yet." : "No plan is open. Next and Prev still move through what is on stage."));
    box.firstChild.id = "empty";
    return;
  }
  if (!plan.steps.some(step => step.id === picked)) picked = null;
  const next = at >= 0 ? steps[at + 1] : steps.find(step => step.place === "ahead");
  let number = 0, current = null;
  box.replaceChildren(...plan.steps.map(step => {
    if (step.kind === "section") {
      const head = el("div", "sec");
      head.append(el("span", "one", step.label));
      const word = step.pace === "over" ? "over" : step.pace === "tight" ? "tight" : step.detail;
      if (word) head.append(el("span", "chip " + (step.pace === "over" ? "danger" : step.pace === "tight" ? "live" : "plain"), word));
      return head;
    }
    number += 1;
    const place = step.place === "current" ? "cur" : step === next ? "nx" : step.place === "done" ? "done" : "";
    const row = el("button", `step ${place}${step.id === picked ? " picked" : ""}`);
    row.append(el("span", "dot", place === "cur" ? "●" : place === "nx" ? "○" : number), el("span", "one", step.label));
    if (step.id === picked) {
      const go = el("span", "pill live", "Show now");
      row.append(go);
    } else {
      row.append(el("span", "len" + (step.problem ? " problem" : ""), step.problem || step.detail));
    }
    row.onclick = () => {
      if (step.id === picked) { picked = null; send({ do: "go", step: step.id }); say("On stage: " + step.label); }
      else picked = step.id;
      drawSteps();
    };
    if (place === "cur") current = row;
    return row;
  }));
  // The step on stage stays in sight as the service moves on.
  if (current && drawSteps.last !== current.textContent) {
    drawSteps.last = current.textContent;
    current.scrollIntoView({ block: "center" });
  }
}

/* The menu sits between the small stage card and the transport. */
function placeMenu() {
  const top = $("stage").getBoundingClientRect().bottom + 10;
  const bottom = document.body.getBoundingClientRect().bottom - $("transport").getBoundingClientRect().top - 1;
  document.body.style.setProperty("--menu-top", top + "px");
  document.body.style.setProperty("--menu-bottom", bottom + "px");
}
function openMenu() {
  if (mode() === "plan") return;
  closeVol();
  document.body.classList.add("menu-open");
  drawSteps.last = null;
  if (state) drawSteps();
  placeMenu();
}
function closeMenu() {
  document.body.classList.remove("menu-open");
  picked = null;
  if (state) drawSteps();
}
$("handle").onclick = () => document.body.classList.contains("menu-open") ? closeMenu() : openMenu();
$("dim").onclick = () => { closeMenu(); closeVol(); };
window.addEventListener("resize", placeMenu);
// Swipe the transport up to raise the menu, down to lower it.
let swipeFrom = null;
$("transport").addEventListener("pointerdown", event => { swipeFrom = event.clientY; });
$("transport").addEventListener("pointerup", event => {
  if (swipeFrom == null) return;
  const moved = event.clientY - swipeFrom;
  swipeFrom = null;
  if (moved < -24) openMenu();
  else if (moved > 24) closeMenu();
});
$("transport").addEventListener("pointercancel", () => { swipeFrom = null; });

/* The computer's volume. The slider shows where it is held, and for a
   moment after it is let go, until the computer has caught up. */
function drawSound() {
  const sound = state && state.sound;
  $("vol-pill").hidden = !sound || mode() === "plan";
  if (!sound) { closeVol(); return; }
  if (!loudHeld && Date.now() - loudLet > 1500) loud = Math.max(0, Math.min(1, sound.volume));
  const muted = sound.muted && !loudHeld;
  const part = loud * 100 + "%";
  $("loud").querySelector("i").style.width = part;
  $("loud").querySelector("b").style.left = part;
  $("loud").setAttribute("aria-valuenow", Math.round(loud * 100));
  $("vol-out").textContent = sound.output || "";
  $("vol-at").textContent = muted ? "muted" : Math.round(loud * 100) + "%";
  $("loud-at").textContent = Math.round(loud * 100) + "%";
  $("vol-pill").className = "pill " + (muted ? "danger" : "plain") + (document.body.classList.contains("vol-open") ? " open" : "");
  $("vol-icon").setAttribute("href", muted ? "#i-mute" : "#i-vol");
  $("vol").classList.toggle("muted", muted);
  $("mute-text").textContent = muted ? "Hear it" : "Mute";
}
function closeVol() { document.body.classList.remove("vol-open"); if (state) drawSound(); }
$("vol-pill").onclick = () => {
  const open = !document.body.classList.contains("vol-open");
  if (open) closeMenu();
  document.body.classList.toggle("vol-open", open);
  drawSound();
};
$("mute").onclick = () => {
  const muted = !!(state && state.sound && state.sound.muted);
  send({ do: "mute", on: !muted });
  say(muted ? "Sound on" : "Muted");
};
function stepLoud(by) {
  loud = Math.max(0, Math.min(1, Math.round((loud + by) * 20) / 20));
  loudLet = Date.now();
  sendLoud(true);
  drawSound();
}
$("softer").onclick = () => stepLoud(-0.05);
$("louder").onclick = () => stepLoud(0.05);

/* The volume: it follows the finger, a few times a second, and lands
   where it is let go. */
const loudBar = $("loud");
function loudAt(event) {
  const box = loudBar.getBoundingClientRect();
  return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width));
}
function sendLoud(last) {
  if (!last && Date.now() - loudSent < 120) return;
  loudSent = Date.now();
  send({ do: "volume", level: Math.round(loud * 100) / 100 }, !last);
}
loudBar.onpointerdown = event => {
  loudBar.setPointerCapture(event.pointerId);
  loudHeld = true;
  loud = loudAt(event);
  sendLoud(false);
  drawSound();
};
loudBar.onpointermove = event => {
  if (!loudHeld) return;
  loud = loudAt(event);
  sendLoud(false);
  drawSound();
};
loudBar.onpointerup = loudBar.onpointercancel = () => {
  if (!loudHeld) return;
  loudHeld = false;
  loudLet = Date.now();
  sendLoud(true);
  drawSound();
};

/* Live: a tile for each source, then a picker made for fingers. Whatever
   is picked opens Send: a tap sends it, holding it lines it up instead.
   Inputs are made once per screen so typing survives each snapshot. */
let view = { screen: "home" };
let asked = "";        // the search last sent, bang and all
let built = null;      // the screen the inputs were made for
const ICONS = { bible: "i-book", folder: "i-folder", youtube: "i-yt", text: "i-text", time: "i-clock", images: "i-picture" };
const icon = (name, cls) => { const span = el("span", cls); span.innerHTML = `<svg class="i"><use href="#${name}"/></svg>`; return span; };

function seek(text, enter) {
  clearTimeout(typed);
  if (text === asked && !enter) return;
  asked = text;
  send({ do: "search", text, enter: !!enter }, true);
  if (state) drawLive();
}
function seekSoon(text) { clearTimeout(typed); typed = setTimeout(() => seek(text), 350); }
function browseSoon() { clearTimeout(typed); typed = setTimeout(() => send({ do: "browse", folder: view.source.folder, filter: view.filter || "" }, true), 250); }
function answer() { const found = state.search; return found && found.text === asked ? found : null; }
function answers() { const found = answer(); return found ? found.groups.flatMap(group => group.hits) : []; }

/* What Send says: a result is named by its id; text and a clock are
   made here (`make`), so the computer is told what they are. */
const order = (result, later) => result.make ? Object.assign({ line_up: later }, result.make) : { do: later ? "line_up" : "show", id: result.id };
function sendIt(result) { send(order(result, false)); say("On stage: " + result.title); hit = null; drawLive(); }
function lineUp(result) { send(order(result, true)); say("Lined up next: " + result.title); }
function holdable(node, tap, hold) {
  let timer = null, held = false;
  node.addEventListener("pointerdown", () => {
    held = false;
    timer = setTimeout(() => { held = true; if (navigator.vibrate) navigator.vibrate(20); hold(); }, 550);
  });
  for (const end of ["pointerup", "pointercancel", "pointerleave"]) node.addEventListener(end, () => clearTimeout(timer));
  node.addEventListener("contextmenu", event => event.preventDefault());
  node.addEventListener("click", event => { event.stopPropagation(); if (held) held = false; else tap(); });
}
function sendButton(result, waiting) {
  const button = el("button", "pill live send");
  button.innerHTML = '<svg class="i"><use href="#i-send"/></svg>';
  button.append(result ? "Send to the stage" : waiting || "Pick something to send");
  button.disabled = !result;
  if (result) holdable(button, () => sendIt(result), () => lineUp(result));
  return button;
}
/* Results, one way for every kind and every source, in the layout kept
   for that source: a tap picks one and opens Send under it, a second tap
   sends it, holding lines it up. */
const LAYOUTS = [["list", "v-list"], ["grid", "v-grid"], ["shapes", "v-shape"]];
function layoutOf(key) {
  try { return localStorage.getItem("layout:" + key) || "list"; } catch (_) { return "list"; }
}
function resultsHead(key, count) {
  const bar = el("div", "rhead");
  bar.append(el("span", "meta", count === 1 ? "1 result" : `${count} results`));
  const views = el("div", "views");
  for (const [name, glyph] of LAYOUTS) {
    const button = el("button", layoutOf(key) === name ? "on" : "");
    button.setAttribute("aria-label", name);
    button.innerHTML = `<svg class="i"><use href="#${glyph}"/></svg>`;
    button.onclick = () => { try { localStorage.setItem("layout:" + key, name); } catch (_) {} drawLive(); };
    views.append(button);
  }
  bar.append(views);
  return bar;
}
function picture(result, cls) {
  const kind = result.kind || "other";
  const box = el("div", "th " + (cls || ""));
  if (result.picture) {
    const img = el("img");
    img.src = `/thumb.jpg?t=${encodeURIComponent(token)}&id=${encodeURIComponent(result.id)}`;
    img.alt = "";
    box.append(img);
  } else if (kind === "passage" || kind === "text") {
    box.classList.add("words");
    box.textContent = (result.text || result.title).split(/\n\s*\n/)[0].slice(0, 90);
  } else if (kind === "time") {
    box.classList.add("time");
    box.textContent = result.size;
  } else {
    if (kind === "sound") box.classList.add("sound");
    box.innerHTML = `<svg class="i"><use href="#${{ sound: "i-music", video: "i-yt", picture: "i-picture", web: "i-cloud" }[kind] || "i-file"}"/></svg>`;
  }
  if (result.state) {
    const badge = el("span", "st " + result.state.tone, result.state.text);
    box.append(badge);
  }
  if (result.size && kind !== "time") box.append(el("span", "bd", result.size));
  if (result.progress != null) {
    const bar = el("span", "bar"), part = el("i");
    part.style.width = Math.round(result.progress * 100) + "%";
    bar.append(part);
    box.append(bar);
  }
  return box;
}
function lineOf(result, cls) {
  const warning = result.warning;
  return el("span", `${cls} one line ${warning ? warning.tone : "meta"}`, warning ? warning.text : result.facts);
}
const onStage = result => !!(state.live && state.live.id === result.id);
function pickable(node, result) {
  holdable(node, () => { if (hit === result.id) sendIt(result); else { hit = result.id; drawLive(); } }, () => lineUp(result));
}
function results(hits, key) {
  const layout = layoutOf(key);
  if (layout === "grid") {
    const grid = el("div", "g2");
    hits.forEach((result, n) => {
      const tile = el("div", "gt" + (result.id === hit ? " picked" : ""));
      tile.append(picture(result), el("span", "tt one", result.title), lineOf(result, ""));
      pickable(tile, result);
      grid.append(tile);
      const pickedHere = [hits[n - (n % 2)], hits[n - (n % 2) + 1]].some(h => h && h.id === hit);
      if (pickedHere && (n % 2 === 1 || n === hits.length - 1)) {
        const picked = hits.find(h => h.id === hit);
        const bar = sendButton(picked);
        bar.classList.add("wide");
        grid.append(bar);
      }
    });
    return grid;
  }
  if (layout === "shapes") {
    const box = el("div", "shapes");
    const width = ($("live").clientWidth || 340) - 18, tall = 104, gap = 4;
    const ratio = r => r.shape || (r.kind === "sound" ? 1 : 16 / 9);
    let row = [];
    const flush = last => {
      if (!row.length) return;
      const sum = row.reduce((total, r) => total + ratio(r), 0);
      const height = last ? Math.min(tall, (width - gap * (row.length - 1)) / sum) : (width - gap * (row.length - 1)) / sum;
      const line = el("div", "jrow");
      for (const result of row) {
        const tile = picture(result, "jt" + (result.id === hit ? " picked" : ""));
        tile.style.width = ratio(result) * height + "px";
        tile.style.height = height + "px";
        if (ratio(result) * height > 90) tile.append(el("span", "cap", result.title));
        pickable(tile, result);
        line.append(tile);
      }
      box.append(line);
      const picked = row.find(r => r.id === hit);
      if (picked) box.append(sendButton(picked));
      row = [];
    };
    for (const result of hits) {
      row.push(result);
      const sum = row.reduce((total, r) => total + ratio(r), 0);
      if (sum * tall + gap * (row.length - 1) >= width) flush(false);
    }
    flush(true);
    return box;
  }
  const list = el("div", "list");
  for (const result of hits) {
    const row = el("div", "r" + (result.id === hit ? " picked" : "") + (onStage(result) ? " sent" : ""));
    const words = el("div", "tx");
    words.append(el("span", "tt one", result.title), lineOf(result, ""));
    row.append(picture(result), words);
    pickable(row, result);
    if (result.id === hit) row.append(sendButton(result));
    list.append(row);
  }
  return list;
}
function head(title, right, back) {
  const bar = el("div", "head");
  const button = el("button", "round plain");
  button.setAttribute("aria-label", "Back");
  button.innerHTML = '<svg class="i"><use href="#i-back"/></svg>';
  button.onclick = back || (() => go("home"));
  bar.append(button, el("b", "one", title));
  if (right) bar.append(el("span", "meta", right));
  return bar;
}
function field(placeholder, value, oninput, onenter) {
  const box = el("label", "field");
  box.append(icon("i-find"));
  const input = el("input");
  Object.assign(input, { type: "search", placeholder, value: value || "", autocomplete: "off", autocapitalize: "off", spellcheck: false });
  input.setAttribute("enterkeyhint", "search");
  input.oninput = () => oninput(input.value);
  input.onkeydown = event => { if (event.key === "Enter") { onenter && onenter(input.value); input.blur(); } };
  box.append(input);
  return box;
}

function go(screen, extra) {
  if (view.screen === "folder" && screen !== "folder") send({ do: "browse", folder: null }, true);
  view = Object.assign({ screen }, extra || {});
  hit = null;
  if (screen === "home" && asked) seek("");
  built = null;
  drawLive();
  $("live").scrollTop = 0;
}

/* Each screen: `top` makes what holds typing, once; `body` the rest, on
   every snapshot. */
const SCREENS = {
  home: {
    top() {
      const box = field("Search everything", "", () => {});
      box.querySelector("input").onfocus = () => {
        go("find", { text: "", title: "Search everything", bang: "" });
        $("live").querySelector("input").focus();
      };
      return [box];
    },
    body() {
      const tiles = el("div", "tiles");
      for (const source of state.sources || []) {
        const tile = el("button", "card tile" + (source.kind === "folder" ? " folder" : ""));
        tile.append(icon(ICONS[source.kind], "ic"), el("div", "n one", source.name), el("div", "h meta one", source.hint));
        tile.onclick = () => open(source);
        tiles.append(tile);
      }
      const parts = [tiles];
      const shown = (state.shown || []).slice().reverse();
      if (shown.length) {
        parts.push(el("div", "label", "Shown this session"));
        for (const item of shown) {
          const row = el("button", "again" + (item.live ? " on" : ""));
          row.append(el("span", "meta", item.at), el("span", "one", (item.live ? "● " : "") + item.title));
          row.onclick = () => { send({ do: "again", n: item.n }); say("On stage: " + item.title); };
          parts.push(row);
        }
      }
      return parts;
    },
  },
  find: {
    top: () => [head(view.title), field(view.bang ? "Search " + view.title : "Search everything", view.text,
      text => { view.text = text; seekSoon(withBang(text)); }, text => seek(withBang(text), true))],
    body() {
      const found = answer();
      if (!view.text || !view.text.trim()) return [el("div", "hint", view.bang ? "Type what to look for, then Search." : "A verse (juan 3 16), a hymn, a file's name, a link.")];
      if (!found) return [el("div", "hint", "Searching…")];
      const parts = [];
      const key = view.bang || "everything";
      const count = found.groups.reduce((total, group) => total + group.hits.length, 0);
      if (count) parts.push(resultsHead(key, count));
      for (const group of found.groups) {
        if (!group.hits.length && !group.error) continue;
        const card = el("div", "card results");
        if (!view.bang) card.append(el("div", "label", group.name));
        if (group.error) card.append(el("div", "error", group.error));
        if (group.hits.length) card.append(results(group.hits, key));
        parts.push(card);
      }
      if (found.waiting) {
        const go = el("button", "pill next send", "Search");
        go.onclick = () => seek(withBang(view.text), true);
        parts.push(go);
      } else if (!parts.length) parts.push(el("div", "hint", found.busy ? "Searching…" : "Nothing found."));
      else if (found.busy) parts.push(el("div", "hint", "Still searching…"));
      if (hit) parts.push(el("div", "hint", "Tap it again, or Send. Hold it to line it up instead."));
      return parts;
    },
  },
  folder: {
    top() {
      const bar = head(view.source.name, " ");
      view.count = bar.lastChild;
      return [bar, field("Search " + view.source.name, view.filter, text => { view.filter = text; browseSoon(); drawLive(); })];
    },
    body() {
      // The computer narrows the folder by what was typed and sends the
      // first of what's left: a hymnal is too big to send whole.
      const listed = state.listed && state.listed.folder === view.source.folder ? state.listed : null;
      view.count.textContent = listed ? `${listed.files} files` : "";
      if (!listed) return [el("div", "hint", "Listing…")];
      if (listed.filter !== (view.filter || "")) return [el("div", "hint", "Searching…")];
      if (!listed.hits.length) return [el("div", "hint", listed.files ? "Nothing matches." : "This folder is empty.")];
      const layout = "folder:" + view.source.name;
      const card = el("div", "card results");
      card.append(results(listed.hits, layout));
      const parts = [resultsHead(layout, listed.matching), card];
      if (listed.matching > listed.hits.length) parts.push(el("div", "hint", `The first ${listed.hits.length} of ${listed.matching}. Type a number or a word to find the rest.`));
      return parts;
    },
  },
  text: {
    top() {
      const area = el("textarea");
      area.placeholder = "What to show. A blank line starts a new slide.";
      area.value = view.text || "";
      area.oninput = () => { view.text = area.value; drawLive(); };
      view.area = area;
      return [head("Text"), area];
    },
    body() {
      const slides = textSlides(view.text || "");
      const insert = what => {
        const area = view.area, at = area.selectionStart;
        area.value = area.value.slice(0, at) + what + area.value.slice(area.selectionEnd);
        area.selectionStart = area.selectionEnd = at + what.length;
        area.focus();
        area.oninput();
      };
      const tools = el("div", "trail");
      const line = el("button", "pill plain", "New line"), slide = el("button", "pill plain", "New slide");
      line.onclick = () => insert("\n");
      slide.onclick = () => insert("\n\n");
      tools.append(line, slide, el("span", "meta", slides.length === 1 ? "1 slide" : `${slides.length} slides`));
      tools.lastChild.style.marginLeft = "auto";
      tools.lastChild.style.alignSelf = "center";
      const made = slides.length ? { title: view.text.trim().replace(/\s+/g, " "), make: { do: "show_text", text: view.text } } : null;
      const foot = el("div", "foot");
      foot.append(sendButton(made, "Type what to show"));
      return [tools, foot];
    },
  },
  time: {
    top: () => [head("Time")],
    body() {
      const parts = [];
      const choose = (label, title, counts) => {
        const button = el("button", view.label === label ? "on" : "", label);
        button.onclick = () => { Object.assign(view, { label, title, counts }); drawLive(); };
        return button;
      };
      const group = (name, buttons, columns) => {
        const box = el("div", "buttons");
        box.style.gridTemplateColumns = `repeat(${columns}, 1fr)`;
        box.append(...buttons);
        parts.push(el("div", "label", name), box);
      };
      group("On stage", [choose("Clock", "Clock", { count: "now" }), choose("Timer from 0", "Timer", { count: "up" })], 2);
      group("Countdown", [1, 3, 5, 10, 15, 20, 30, 45].map(minutes => choose(`${minutes} min`, `Countdown ${minutes} min`, { count: "down", minutes })), 4);
      const now = new Date(), quarters = [];
      for (let n = 1; quarters.length < 3; n++) {
        const at = new Date(Math.ceil(now.getTime() / 900000) * 900000 + (n - 1) * 900000);
        if (at - now < 120000) continue;
        quarters.push(at);
      }
      group("Until a time", quarters.map(at => {
        const time = `${at.getHours()}:${String(at.getMinutes()).padStart(2, "0")}`;
        return choose(time, `Countdown to ${time}`, { count: "until", hour: at.getHours(), minute: at.getMinutes() });
      }), 3);
      if (view.label) {
        parts.push(el("div", "big", view.counts.count === "down" ? clock(view.counts.minutes * 60) : view.label));
        const foot = el("div", "foot");
        foot.append(sendButton({ title: view.title, make: { do: "show_clock", clock: view.counts } }));
        parts.push(foot);
      }
      return parts;
    },
  },
  bible: {
    top: () => [],
    body: bibleBody,
  },
};
const withBang = text => (view.bang ? `!${view.bang} ` : "") + text;
const textSlides = text => text.split(/\n\s*\n/).map(slide => slide.trim()).filter(Boolean);

function open(source) {
  if (source.kind === "bible") go("bible", { book: null, chapter: null, first: null, last: null, nt: true });
  else if (source.kind === "folder") { go("folder", { source, filter: "" }); send({ do: "browse", folder: source.folder, filter: "" }, true); }
  else if (source.kind === "text") go("text", { text: "" });
  else if (source.kind === "time") go("time", {});
  else go("find", { title: source.name, bang: source.bang, text: "" });
}

/* The Bible by touch: book, then chapter, then verse, each grid sized
   from the translation. A passage is two taps, first verse and last. */
function bibleBody() {
  const bible = state.bible;
  if (!bible) return [head("Bible"), el("div", "hint", "No Bible is set up in Lantern's library.")];
  const book = view.book == null ? null : bible.books[view.book];
  const grid = (columns, numbers, cls, tap) => {
    const box = el("div", "grid");
    box.style.gridTemplateColumns = `repeat(${columns}, 1fr)`;
    for (const n of numbers) {
      const button = el("button", cls(n), n);
      button.onclick = () => tap(n);
      box.append(button);
    }
    return box;
  };
  if (book && view.chapter) {
    const count = book.verses[view.chapter - 1] || 0;
    const [a, b] = [view.first, view.last];
    const parts = [head(`${book.name} ${view.chapter}`, `${count} verses`, () => { view.chapter = null; view.first = view.last = null; seek(""); drawLive(); })];
    const numbers = Array.from({ length: count }, (_, n) => n + 1);
    parts.push(grid(7, numbers, n => n === a || n === b ? "on" : a && b && n > a && n < b ? "range" : "", n => {
      if (a == null || a !== b) view.first = view.last = n;
      else [view.first, view.last] = [Math.min(a, n), Math.max(a, n)];
      seek(`!b ${book.name} ${view.chapter}:${view.first}${view.last > view.first ? "-" + view.last : ""}`);
      drawLive();
    }));
    if (a) {
      const result = answers()[0];
      const words = el("div", "words");
      const verses = result && result.text ? result.text.split(/\n\s*\n/) : [];
      verses.forEach((verse, n) => { words.append(el("b", null, `${a + n} `), verse + " "); });
      if (verses.length) parts.push(words);
      const span = b > a ? `${a}–${b}` : `${a}`, slides = b - a + 1;
      parts.push(el("div", "meta", `Tap one verse, or two for a passage: ${span} · ${slides === 1 ? "1 slide" : slides + " slides"}`));
      const foot = el("div", "foot");
      foot.append(sendButton(result, "Finding it…"));
      parts.push(foot);
    } else parts.push(el("div", "meta", "Tap one verse, or two for a passage."));
    return parts;
  }
  const parts = [head("Bible", bible.name)];
  if (book) {
    const trail = el("div", "trail");
    const pill = el("button", "pill next", book.name);
    pill.onclick = () => { view.book = null; drawLive(); };
    trail.append(pill, el("span", "pill plain", "chapter"));
    parts.push(trail);
  }
  const seg = el("div", "seg");
  for (const [name, nt] of [["Old Testament", false], ["New Testament", true]]) {
    const button = el("button", view.nt === nt ? "on" : "", name);
    button.onclick = () => { view.nt = nt; drawLive(); };
    seg.append(button);
  }
  parts.push(seg);
  const shown = bible.books.map((b, n) => [b, n]).filter(([b, n]) => (n >= 39) === view.nt && b.verses.length);
  const books = el("div", "grid");
  books.style.gridTemplateColumns = "repeat(5, 1fr)";
  for (const [b, n] of shown) {
    const button = el("button", n === view.book ? "on" : "", b.short);
    button.onclick = () => { view.book = n; view.chapter = null; drawLive(); };
    books.append(button);
  }
  parts.push(books);
  if (book) {
    parts.push(el("div", "label", `${book.name} · chapter`));
    parts.push(grid(7, book.verses.map((_, n) => n + 1), () => "", n => { view.chapter = n; view.first = view.last = null; drawLive(); $("live").scrollTop = 0; }));
  }
  return parts;
}

function drawLive() {
  if (mode() !== "live" || !state) return;
  const screen = SCREENS[view.screen];
  const box = $("live");
  if (built !== view.screen) {
    box.replaceChildren(...screen.top(), el("div", "live-body"));
    built = view.screen;
  }
  const body = box.querySelector(".live-body");
  body.style.display = "contents";
  body.replaceChildren(...screen.body());
}

/* The stage's picture, asked for again about once a second while the
   remote shows it, which is also what has Lantern make it. */
function fetchPicture() {
  if (mode() === "plan" || document.visibilityState !== "visible" || !token) return;
  const next = new Image();
  next.onload = () => { $("picture").src = next.src; $("picture").hidden = false; };
  next.src = `/stage.jpg?t=${encodeURIComponent(token)}&n=${Date.now()}`;
}
setInterval(fetchPicture, 1000);

$("prev").onclick = () => send({ do: "prev" });
$("step-up").onclick = () => send({ do: "prev" });
$("step-down").onclick = () => send({ do: "next" });
$("next-step").onclick = () => send({ do: "next" });
$("play").onclick = () => send({ do: "play_pause" });
$("black").onclick = () => { send({ do: "blackout" }); closeMenu(); };
$("clear").onclick = () => { send({ do: "clear" }); closeMenu(); };
$("lift").onclick = () => send({ do: "blackout" });

/* The time bar: hold and slide, let go to jump. */
const bar = $("bar");
function held(event) {
  const t = state && state.live && state.live.timed;
  if (!t || !t.length) return null;
  const box = bar.getBoundingClientRect();
  return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width)) * t.length;
}
bar.onpointerdown = event => { bar.setPointerCapture(event.pointerId); dragging = held(event); drawTime(); };
bar.onpointermove = event => { if (dragging != null) { dragging = held(event); drawTime(); } };
bar.onpointerup = () => {
  if (dragging != null) send({ do: "seek", seconds: dragging });
  dragging = null;
};
bar.onpointercancel = () => { dragging = null; drawTime(); };
setInterval(() => { drawTime(); drawCountdown(); }, 500);

if (!token) {
  veil("Scan the code again", "This page needs the address from Lantern's settings, under Phone.");
} else {
  veil("Connecting…", "");
  const events = new EventSource("/events?t=" + encodeURIComponent(token));
  let ever = false;
  events.onopen = () => { ever = true; link(true); veil(); };
  events.onmessage = event => { state = JSON.parse(event.data); heard = Date.now(); link(true); veil(); draw(); };
  events.onerror = () => {
    link(false);
    if (!ever) veil("Can't reach Lantern", "Check that the phone is on the same Wi-Fi as the computer, and that the remote is on in Lantern's settings.");
    else if (!state) veil("Reconnecting…", "");
  };
  // An address ending in #q=juan 3 16 opens Live on that search; #menu
  // or #sound opens that panel.
  const start = new URLSearchParams(location.hash.slice(1));
  if (start.get("q")) events.addEventListener("message", () => {
    go("find", { text: start.get("q"), title: "Search everything", bang: "" });
    seek(start.get("q"));
  }, { once: true });
  if (start.has("menu")) events.addEventListener("message", () => openMenu(), { once: true });
  if (start.has("sound")) events.addEventListener("message", () => $("vol-pill").click(), { once: true });
  // Keeps the screen on where the browser allows it.
  const awake = () => navigator.wakeLock && navigator.wakeLock.request("screen").catch(() => {});
  awake();
  document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && awake());
}
