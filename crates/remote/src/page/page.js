"use strict";
const $ = id => document.getElementById(id);
const token = new URLSearchParams(location.search).get("t") || "";
let state = null;   // the last snapshot
let asked = "";     // the search last sent, bang and all
let picked = null;  // the step or result tapped, whose buttons show
let current = null; // the step the service was last seen at
let typed;          // the timer that waits for typing to pause

function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
}
function button(cls, text, tap) {
  const node = el("button", cls, text);
  node.onclick = tap;
  return node;
}
function send(command) {
  fetch("/do?t=" + encodeURIComponent(token), { method: "POST", body: JSON.stringify(command) })
    .catch(() => link(false));
}
function link(up) { $("link").hidden = up; }
function notice(words) {
  $("notice").textContent = words;
  $("notice").hidden = !words;
}

function draw() {
  const s = state, planning = s.mode !== "show";
  for (const [name, value] of Object.entries(s.colors))
    if (value) document.documentElement.style.setProperty("--" + name.replace("_", "-"), value);
  $("mode").textContent = planning ? "Plan" : "Show";
  $("mode").className = "chip " + (planning ? "plain" : "live");
  $("plan-name").textContent = s.plan ? s.plan.name || "Untitled plan" : "Lantern";
  notice(planning ? "The computer is planning. This becomes the remote when the service runs." : "");
  document.querySelector("main").hidden = document.querySelector("footer").hidden = planning;

  const live = s.live;
  $("stage-chip").textContent = s.blackout ? "blackout" : live ? "● live" : "empty";
  $("stage-chip").className = "chip " + (s.blackout ? "danger" : live ? "live" : "plain");
  $("live-title").textContent = live ? live.title : "Nothing on stage";
  const slides = live && live.slides;
  $("live-facts").textContent = live
    ? [live.facts, slides && `${slides.at} / ${slides.of ?? "…"}`].filter(Boolean).join(" · ")
    : "";
  $("live-failed").textContent = live && live.failed ? "Can't show this: " + live.failed : "";
  const playing = live ? live.playing : null;
  $("play").hidden = playing == null;
  $("play").textContent = playing ? "Pause" : "Play";
  $("resume").hidden = !s.off_plan;
  $("blackout").textContent = s.blackout ? "Lift the blackout" : "Blackout";
  $("upnext").textContent = s.next ? ["○ Next: " + s.next.title, s.next.detail].filter(Boolean).join(" · ") : "";
  $("bangs").replaceChildren(...s.bangs.map(bang => button("pill plain", bang.name, () => {
    $("query").value = `!${bang.bang} ` + $("query").value.replace(/^!\S*\s*/, "");
    $("query").focus();
    search(false);
  })));
  drawResults();
  drawSteps();
}

function search(enter) {
  clearTimeout(typed);
  const text = $("query").value;
  if (text === asked && !enter) return;
  asked = text;
  picked = null;
  send({ do: "search", text, enter });
  drawResults();
}

/* A tap on a result opens what can be done with it. */
function resultRows(hit) {
  const row = button("item" + (state.live && state.live.id === hit.id ? " cur" : ""), null, () => {
    picked = picked === hit.id ? null : hit.id;
    drawResults();
  });
  row.append(el("span", "one", hit.title), el("span", "meta one" + (hit.warning ? " error" : ""), hit.warning || hit.facts));
  if (picked !== hit.id) return [row];
  const acts = el("div", "row");
  const verbs = [["live", "Show", "show"], ["next", "Line up", "line_up"]];
  if (state.plan) verbs.push(["plain", "Add to plan", "add"]);
  for (const [cls, label, verb] of verbs)
    acts.append(button("pill " + cls, label, () => {
      send({ do: verb, id: hit.id });
      picked = null;
      drawResults();
    }));
  return [row, acts];
}

function drawResults() {
  const box = $("results"), found = state && state.search;
  if (!asked.trim()) return box.replaceChildren();
  if (!found || found.text !== asked) return box.replaceChildren(el("p", "meta", "Searching…"));
  const parts = [];
  for (const group of found.groups) {
    if (!group.hits.length && !group.error) continue;
    const card = el("div", "card list");
    card.append(el("b", "meta", group.name));
    if (group.error) card.append(el("span", "meta error", group.error));
    card.append(...group.hits.flatMap(resultRows));
    parts.push(card);
  }
  if (found.waiting) parts.push(button("pill next", "Search", () => search(true)));
  else if (found.busy) parts.push(el("p", "meta", "Searching…"));
  else if (!parts.length) parts.push(el("p", "meta", "Nothing found."));
  box.replaceChildren(...parts);
}

/* The plan's steps: one tap picks, a second goes, so a brush against the
   screen changes nothing. */
function drawSteps() {
  const steps = state.planned && state.plan ? state.plan.steps : [];
  let here = null;
  $("steps").replaceChildren(...steps.map(step => {
    if (step.kind === "section") return el("div", "sec", [step.label, step.detail].filter(Boolean).join(" · "));
    const cls = { current: " cur", done: " done" }[step.place] || "";
    const row = button("item" + cls, null, () => {
      if (picked === step.id) send({ do: "go", step: step.id });
      picked = picked === step.id ? null : step.id;
      drawSteps();
    });
    const detail = picked === step.id
      ? el("span", "pill live", "Show now")
      : el("span", "meta" + (step.problem ? " error" : ""), step.problem || step.detail);
    row.append(el("span", "one", step.label), detail);
    if (step.place === "current") here = { id: step.id, row };
    return row;
  }));
  // The step on stage stays in sight as the service moves on.
  if (here && here.id !== current) {
    current = here.id;
    here.row.scrollIntoView({ block: "center" });
  }
}

$("query").oninput = () => {
  clearTimeout(typed);
  typed = setTimeout(() => search(false), 350);
};
$("find").onsubmit = event => {
  event.preventDefault();
  search(true);
  $("query").blur();
};
for (const node of document.querySelectorAll("[data-do]"))
  node.onclick = () => send({ do: node.dataset.do });

function listen() {
  const events = new EventSource("/events?t=" + encodeURIComponent(token));
  events.onopen = () => link(true);
  events.onmessage = event => {
    state = JSON.parse(event.data);
    link(true);
    draw();
  };
  events.onerror = () => {
    link(false);
    if (!state) notice("Can't reach Lantern. Check that the phone is on the same Wi-Fi as the computer, and that the remote is on in Lantern's settings.");
    // A refusal, such as a 503 while the remote is full, ends the stream
    // for good: ask again.
    if (events.readyState === EventSource.CLOSED) setTimeout(listen, 3000);
  };
}
if (token) listen();
else notice("Scan the code again: this page needs the address from Lantern's settings, under Phone.");
