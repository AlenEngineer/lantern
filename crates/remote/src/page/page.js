"use strict";
const $ = id => document.getElementById(id);
const query = new URLSearchParams(location.search);
let code = query.get("pair");  // pairs this phone, once
let token = stored() || query.get("t") || "";
let events = null;  // the stream the snapshots come on
let state = null;   // the last snapshot
let asked = "";     // the search last sent, bang and all
let picked = null;  // the step or result tapped, whose buttons show
let current = null; // the step the service was last seen at
let typed;          // the timer that waits for typing to pause
let denying;        // the timer that takes a refusal's words away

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
/* The token this browser keeps, after keeping `next` if given: "" forgets it.
   A browser that keeps nothing still has the one in the page's address. */
function stored(next) {
  try {
    if (next != null) localStorage.setItem("token", next);
    return localStorage.getItem("token");
  } catch { return ""; }
}
function at(path) { return path + "?t=" + encodeURIComponent(token); }
function send(command) {
  denied("");
  fetch(at("/do"), { method: "POST", body: JSON.stringify(command) })
    .then(async answer => {
      if (answer.status !== 403) return;
      const why = await answer.text();
      if (await removed()) unpaired();
      else denied(why);
    }).catch(() => link(false));
}
/* Whether Lantern doesn't know this phone any more. A command's 403 may only
   say it isn't for this phone's role; `GET /do` is a 403 to a stranger alone. */
function removed() {
  return fetch(at("/do")).then(answer => answer.status === 403, () => false);
}
/* Why the last press did nothing, for as long as it takes to read. */
function denied(why) {
  clearTimeout(denying);
  $("denied").textContent = why;
  if (why) denying = setTimeout(() => denied(""), 4000);
}
/* Lantern knows this phone: the address has its token, in place of a code it
   has no more use for. A page saved to the home screen may not share what the
   browser keeps. */
function known() {
  code = null;
  history.replaceState(null, "", at("/"));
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
  $("live-facts").textContent = live
    ? [live.facts, live.slides].filter(Boolean).join(" · ")
    : "";
  $("live-failed").textContent = live && live.failed ? "Can't show this: " + live.failed : "";
  const playing = live ? live.playing : null;
  $("play").hidden = playing == null;
  $("play").textContent = playing ? "Pause" : "Play";
  $("resume").hidden = !s.off_plan;
  $("blackout").textContent = s.blackout ? "Lift the blackout" : "Blackout";
  const clicker = s.role.kind === "clicker", lock = clicker && s.role.section;
  document.body.classList.toggle("clicker", clicker);
  $("section").hidden = !lock;
  if (lock) {
    const section = s.plan && s.plan.steps.find(step => step.lock === lock);
    $("section").textContent = section ? "Your section: " + section.label : "Your section isn't in this plan";
  }
  $("upnext").textContent = s.next ? ["○ Next: " + s.next.title, s.next.detail].filter(Boolean).join(" · ") : "";
  $("bangs").replaceChildren(...s.bangs.map(bang => button("pill plain", bang.name, () => {
    $("query").value = `!${bang.bang} ` + $("query").value.replace(/^!\S*\s*/, "");
    $("query").focus();
    search(false);
  })));
  drawResults();
  // Hidden from a clicker: once it is an owner again, the step on is found anew.
  if (clicker) current = null;
  else drawSteps();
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

/* This phone was never paired, or was removed: only a code lets it in. */
function unpaired() {
  if (events) events.close();
  // Another tab may have paired this phone again since: its token stays.
  if (stored() === token) stored("");
  state = null;
  link(true);
  document.querySelector("main").hidden = document.querySelector("footer").hidden = true;
  $("pair").hidden = !code;
  notice(code ? "" : "This phone isn't paired. Scan the code in Lantern's status menu on the computer.");
}
$("pair").onsubmit = async event => {
  event.preventDefault();
  $("refused").textContent = "";
  try {
    const answer = await fetch("/pair", { method: "POST", body: JSON.stringify({ pair: code, name: $("name").value }) });
    if (!answer.ok) return $("refused").textContent = await answer.text();
    token = (await answer.json()).token;
  } catch {
    return $("refused").textContent = "Can't reach Lantern. Try again.";
  }
  stored(token);
  known();
  $("pair").hidden = true;
  notice("Connecting…");
  listen();
};

function listen() {
  events = new EventSource(at("/events"));
  events.onopen = () => {
    link(true);
    known();
  };
  events.onmessage = event => {
    state = JSON.parse(event.data);
    link(true);
    draw();
  };
  events.onerror = () => {
    link(false);
    if (!state) notice("Can't reach Lantern. Check that the phone is on the same Wi-Fi as the computer, and that the remote is on in its status menu.");
    // A refusal, such as a 503 while the remote is full, ends the stream
    // for good: ask again, unless it is this phone that is refused.
    if (events.readyState === EventSource.CLOSED)
      removed().then(gone => gone ? unpaired() : setTimeout(listen, 3000));
  };
}
if (token) listen();
else unpaired();
