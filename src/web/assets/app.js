// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani
import {
  EditorState, StateField, StateEffect, RangeSetBuilder, EditorView, keymap, lineNumbers,
  Decoration, highlightActiveLine, drawSelection, history, defaultKeymap, historyKeymap,
  search, searchKeymap, openSearchPanel, highlightSelectionMatches, setDiagnostics, lintGutter,
} from "/assets/codemirror.js";

const token = document.querySelector('meta[name="session-token"]').content;
const $ = (id) => document.getElementById(id);
const FORMAT_NAMES = { plain: "plain text", yaml: "YAML", xml: "XML" };

let state = null;        // the overview sent by the server
let episode = null;      // the open episode
let parsed = null;       // last reading of the text
let jobs = [];
let view = null;         // the editor

// ---------------------------------------------------------------- helpers

async function api(method, path, body) {
  const options = { method, headers: { "x-session-token": token } };
  if (body instanceof FormData) {
    options.body = body;
  } else if (body !== undefined) {
    options.headers["content-type"] = "application/json";
    options.body = JSON.stringify(body);
  }
  const response = await fetch("/api" + path, options);
  const text = await response.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = { error: text }; }
  if (!response.ok) throw new Error((data && data.error) || text || response.statusText);
  return data;
}

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((c) => c !== null && c !== undefined));
  return node;
}

function button(label, action, props = {}) {
  return el("button", { type: "button", textContent: label, onclick: () => run(action), ...props });
}

let messageTimer = 0;
function say(text) {
  const box = $("message");
  // A message shown outside an open popup would be hidden behind it.
  const open = [...document.querySelectorAll("dialog[open]")].pop();
  (open || document.body).append(box);
  box.textContent = text;
  box.hidden = false;
  clearTimeout(messageTimer);
  messageTimer = setTimeout(() => (box.hidden = true), 8000);
}

async function run(action) {
  try { await action(); } catch (error) { say(error.message); }
}

function duration(seconds) {
  if (seconds < 60) return `${Math.round(seconds)} s`;
  if (seconds < 3600) return `${Math.round(seconds / 60)} min`;
  return `${(seconds / 3600).toFixed(1)} h`;
}

function money(usd) {
  return `${usd.toFixed(2)} USD`;
}

function table(head, rows) {
  return el("table", {},
    el("tr", {}, ...head.map((h) => el("th", { textContent: h }))),
    ...rows);
}

function cells(...values) {
  return values.map((v) => el("td", {}, v));
}

function play(url) {
  new Audio(`${url}?t=${Date.now()}`).play().catch(() => say("Nothing to play yet."));
}

// ---------------------------------------------------------------- editor

const setColours = StateEffect.define();
const colours = StateField.define({
  create: () => Decoration.none,
  update(value, transaction) {
    value = value.map(transaction.changes);
    for (const effect of transaction.effects) if (effect.is(setColours)) value = effect.value;
    return value;
  },
  provide: (field) => EditorView.decorations.from(field),
});

function createEditor(text) {
  const extensions = [
    lineNumbers(), history(), drawSelection(), highlightActiveLine(), highlightSelectionMatches(),
    search({ top: true }), lintGutter(), colours, EditorView.lineWrapping,
    keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap]),
    EditorView.updateListener.of((update) => { if (update.docChanged) textChanged(); }),
  ];
  if (view) view.destroy();
  view = new EditorView({ parent: $("editor"), state: EditorState.create({ doc: text, extensions }) });
}

function replaceText(text, cursor) {
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: text },
    selection: cursor === undefined ? undefined : { anchor: cursor },
    scrollIntoView: true,
  });
  view.focus();
}

let parseTimer = 0;
let saveTimer = 0;
let unsaved = false;

function textChanged() {
  unsaved = true;
  $("status-saved").textContent = "";
  clearTimeout(parseTimer);
  clearTimeout(saveTimer);
  parseTimer = setTimeout(() => run(readText), 300);
  saveTimer = setTimeout(() => run(save), 700);
}

function chosenFormat() {
  const value = $("format").value;
  return value === "auto" ? null : value;
}

async function save() {
  if (!episode || !unsaved) return;
  clearTimeout(saveTimer);
  unsaved = false;
  try {
    await api("PUT", `/episodes/${episode.id}`, {
      title: $("title").value,
      language: $("language").value,
      format: $("format").value,
      text: view.state.doc.toString(),
    });
    $("status-saved").textContent = "Saved";
  } catch (error) {
    unsaved = true;
    throw error;
  }
}

async function readText() {
  const text = view.state.doc.toString();
  const result = await api("POST", "/parse", { text, format: chosenFormat() });
  if (text !== view.state.doc.toString()) return; // the text has moved on
  parsed = result;
  const detected = chosenFormat() ? "chosen" : "detected";
  $("status-format").textContent = `Format: ${FORMAT_NAMES[parsed.format]} (${detected})`;
  $("status-turns").textContent = `${parsed.turns.length} turns`;
  $("status-marks").textContent = `${parsed.overlaps} overlaps, ${parsed.interruptions} interruptions`;
  $("status-length").textContent = `about ${duration(parsed.estimated_seconds)} of audio`;
  const count = parsed.diagnostics.length;
  $("status-problems").textContent = count ? `${count} to check` : "";
  paint();
}

/** Colours the lines of each turn and underlines the problems. */
function paint() {
  if (!parsed) return;
  const doc = view.state.doc;
  const builder = new RangeSetBuilder();
  const turns = parsed.turns;
  turns.forEach((turn, index) => {
    const actor = state.actors.find((a) => a.name.toLowerCase() === turn.actor.toLowerCase());
    if (!actor) return;
    const end = index + 1 < turns.length ? turns[index + 1].line - 1 : doc.lines;
    for (let n = turn.line; n <= Math.min(end, doc.lines); n++) {
      const line = doc.line(n);
      builder.add(line.from, line.from, Decoration.line({ class: `actor-${actor.colour}` }));
    }
  });
  const diagnostics = parsed.diagnostics.map((d) => {
    const line = doc.line(Math.max(1, Math.min(d.line, doc.lines)));
    return { from: line.from, to: line.to, severity: d.severity, message: d.message };
  }).sort((a, b) => a.from - b.from);
  view.dispatch(setDiagnostics(view.state, diagnostics));
  view.dispatch({ effects: setColours.of(builder.finish()) });
}

async function newTurn(name) {
  const format = chosenFormat() || (parsed ? parsed.format : "plain");
  const result = await api("POST", "/new-turn", { text: view.state.doc.toString(), format, actor: name });
  replaceText(result.text, result.cursor);
}

// ---------------------------------------------------------------- episodes

async function openEpisode(id) {
  await save();
  episode = await api("GET", `/episodes/${id}`);
  $("title").value = episode.title;
  $("language").value = episode.language;
  $("format").value = episode.format || "auto";
  createEditor(episode.text);
  unsaved = false;
  localStorage.setItem("episode", id);
  await readText();
  renderEpisodes();
}

async function newEpisode() {
  await save();
  const created = await api("POST", "/episodes", { title: "New episode", language: $("language").value });
  await refresh();
  await openEpisode(created.id);
}

function renderEpisodes() {
  $("episode-list").replaceChildren(...state.episodes.map((e) =>
    el("option", { value: e.id, textContent: e.title || "Untitled", selected: episode && e.id === episode.id })));
}

// ---------------------------------------------------------------- actors

function renderActors() {
  $("actor-count").textContent = `Actors (${state.actors.length} of 5)`;
  $("actor-bar").replaceChildren(...state.actors.map((actor) =>
    button(actor.name, () => newTurn(actor.name), { className: `actor-${actor.colour}`, title: "Start a new turn" })));
  $("actor-list").replaceChildren(...state.actors.map((actor) => {
    const model = actor.voice.kind === "model";
    return el("li", {},
      el("strong", { className: `actor-${actor.colour}`, textContent: actor.name }),
      el("span", { className: "hint", textContent: model ? " model" : " described" }),
      el("div", {},
        button("Preview", () => preview(actor)),
        button("Edit", () => editActor(actor)),
        model ? button("Export model", () => exportVoice(actor.voice.voice_id)) : null,
        button("Remove", async () => {
          if (!confirm(`Remove ${actor.name}?`)) return;
          await api("DELETE", `/actors/${actor.id}`);
          await refresh();
        })));
  }));
  $("add-actor").disabled = state.actors.length >= 5;
}

async function preview(actor) {
  say(`Preparing a sample of ${actor.name}...`);
  const job = await api("POST", `/actors/${actor.id}/preview`);
  const done = await waitFor(job.id);
  if (done.state === "done") play(`/api/actors/${actor.id}/preview`);
  else say(done.message);
}

async function waitFor(id) {
  for (;;) {
    const job = await api("GET", `/jobs/${id}`);
    if (job.state !== "queued" && job.state !== "running") return job;
    await new Promise((resolve) => setTimeout(resolve, 700));
  }
}

let editing = null;
function editActor(actor) {
  editing = actor;
  $("actor-name").value = actor ? actor.name : "";
  const model = actor && actor.voice.kind === "model";
  document.querySelector(`input[name="voice-kind"][value="${model ? "model" : "description"}"]`).checked = true;
  $("actor-description").value = actor && !model ? actor.voice.description : "";
  $("actor-voice").replaceChildren(...state.voices.map((v) =>
    el("option", { value: v.id, textContent: v.name, selected: model && actor.voice.voice_id === v.id })));
  $("actor-dialog").showModal();
}

async function saveActor() {
  const kind = document.querySelector('input[name="voice-kind"]:checked').value;
  const input = { name: $("actor-name").value.trim() };
  if (kind === "model") input.voice_id = $("actor-voice").value || null;
  else input.description = $("actor-description").value;
  if (editing) {
    const result = await api("PUT", `/actors/${editing.id}`, input);
    const old = result.renamed_from;
    if (old && confirm(`Also change "${old}" to "${input.name}" in the text?`)) {
      const format = chosenFormat() || (parsed ? parsed.format : "plain");
      const changed = await api("POST", "/rename-text", { text: view.state.doc.toString(), format, old, new: input.name });
      replaceText(changed.text);
    }
  } else {
    await api("POST", "/actors", input);
  }
  $("actor-dialog").close();
  await refresh();
}

// ---------------------------------------------------------------- jobs

const KIND_PANELS = {
  generation: "encoding-jobs", cloud_render: "encoding-jobs", training: "training-jobs",
  install: "settings-jobs", speed_check: "settings-jobs", import: "import-jobs",
};

function jobCard(job) {
  const active = job.state === "queued" || job.state === "running";
  const rented = job.kind === "training" || job.kind === "cloud_render";
  return el("div", { className: "job" },
    el("strong", { textContent: `${job.title}: ${job.state}` }),
    active ? el("progress", { max: 1, value: job.progress }) : null,
    el("p", { textContent: active ? job.stage : job.message }),
    job.cost_usd === null ? null : el("p", { textContent: `Cost so far: about ${money(job.cost_usd)} (estimate)` }),
    job.estimate_usd === null ? null : el("p", { textContent: `Estimated before renting: ${money(job.estimate_usd)}. ` +
      (job.billed_usd === null ? (active ? "" : "Vast.ai has not given the bill yet.") : `Billed by Vast.ai: ${money(job.billed_usd)}.`) }),
    job.log.length ? el("details", {}, el("summary", { textContent: "Log" }),
      el("pre", { textContent: job.log.join("\n") })) : null,
    active ? button(rented ? "Stop and destroy" : "Stop", () => api("POST", `/jobs/${job.id}/cancel`)) : null,
    !active && !rented && job.state !== "done" ? button("Resume", () => api("POST", `/jobs/${job.id}/resume`)) : null);
}

function renderJobs() {
  const panels = { "encoding-jobs": [], "training-jobs": [], "settings-jobs": [], "import-jobs": [] };
  for (const job of jobs) {
    const panel = KIND_PANELS[job.kind];
    if (panel && panels[panel].length < 3) panels[panel].push(job);
  }
  for (const [id, list] of Object.entries(panels)) {
    const box = $(id);
    const open = [...box.querySelectorAll("details")].map((d) => d.open);
    box.replaceChildren(...list.map(jobCard));
    box.querySelectorAll("details").forEach((d, i) => (d.open = open[i] || false));
  }
  // The sidebar shows the progress while the popups are closed.
  const running = (kinds) => jobs.find((j) => kinds.includes(j.kind) && j.state === "running");
  const training = running(["training"]);
  const encoding = running(["generation", "cloud_render"]);
  $("open-training").textContent = training ? `Training ${Math.round(training.progress * 100)}%` : "Train a voice model";
  $("open-encoding").textContent = encoding ? `Encoding ${Math.round(encoding.progress * 100)}%` : "Encode episode";
}

let activeBefore = "";
async function poll() {
  try {
    jobs = await api("GET", "/jobs");
    renderJobs();
    const active = jobs.filter((j) => j.state === "running" || j.state === "queued").map((j) => j.id).join();
    if (active !== activeBefore) {
      activeBefore = active;
      await refresh();
      await showInstances();
      if ($("encoding-dialog").open) await showLines();
      if ($("training-dialog").open) {
        await showCandidates();
        await showImports();
      }
    }
    // Rented machines are looked at again every half minute.
    if (Date.now() - instancesAt > 30000) await showInstances();
  } catch { /* the app was closed, or Vast.ai did not answer */ }
  setTimeout(poll, 1000);
}

// ---------------------------------------------------------------- settings

function pronunciationText(list) {
  return list.map((p) => `${p.word} = ${p.say}`).join("\n");
}

function pronunciationList(text) {
  return text.split("\n").filter((line) => line.trim()).map((line) => {
    const at = line.indexOf("=");
    if (at < 0) throw new Error(`Write "word = how to say it": ${line}`);
    return { word: line.slice(0, at).trim(), say: line.slice(at + 1).trim() };
  });
}

const KEY_PLACES = {
  notset: "No key saved.",
  keyring: "A key is saved in the system keyring.",
  file: "A key is saved in a private file (no keyring is available).",
};

async function openSettings() {
  await refresh();
  const s = state.settings;
  $("key-status").textContent = KEY_PLACES[s.key];
  $("limit-price").value = s.limits.max_price_per_hour;
  $("limit-hours").value = s.limits.max_hours;
  $("limit-spend").value = s.limits.spending_limit;
  $("model-size").value = s.model_size;
  $("pron-it").value = pronunciationText(s.pronunciations.it);
  $("pron-en").value = pronunciationText(s.pronunciations.en);
  $("launcher").hidden = !s.launcher_supported;
  const { disk, speed } = await api("GET", "/disk");
  const free = disk.free_gb === null ? "unknown" : `${disk.free_gb.toFixed(0)} GB`;
  $("disk").textContent = [
    `Free disk space: ${free} (installing needs ${disk.required_gb} GB).`,
    s.installed ? "The speech software is installed." : "The speech software is not installed.",
    speed.ratio ? `Measured: ${speed.ratio.toFixed(1)} hours per hour of audio.` : "",
  ].join(" ");
  if (!$("settings-dialog").open) $("settings-dialog").showModal();
  await showCosts("settings-costs");
}

async function saveSettings() {
  await api("PUT", "/settings", {
    limits: {
      max_price_per_hour: Number($("limit-price").value),
      max_hours: Number($("limit-hours").value),
      spending_limit: Number($("limit-spend").value),
    },
    model_size: $("model-size").value,
    pronunciations: { it: pronunciationList($("pron-it").value), en: pronunciationList($("pron-en").value) },
  });
  say("Settings saved.");
  await refresh();
}

// ---------------------------------------------------------------- recording and training

let sentences = [];
let position = 0;
let recording = false;
let levelTimer = 0;

function selectedVoice() {
  return $("recording-list").value;
}

function showTab(name) {
  document.querySelectorAll("[data-panel]").forEach((p) => (p.hidden = p.dataset.panel !== name));
  document.querySelectorAll("[data-tab]").forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
  if (name === "choose") run(showCandidates);
}

const LANGUAGES = { it: "Italian", en: "English" };

function renderRecordings() {
  const current = selectedVoice() || localStorage.getItem("voice");
  $("recording-list").replaceChildren(...state.recordings.map((r) =>
    el("option", { value: r.id, textContent: r.name, selected: r.id === current })));
  const found = state.recordings.find((r) => r.id === selectedVoice());
  $("record-progress").textContent = found
    ? found.progress.map((p) =>
      `${LANGUAGES[p.language]}: ${p.minutes.toFixed(1)} minutes (at least ${p.target_minutes})`).join(" · ")
    : "Create a voice to start recording.";
  $("new-voice").open = state.recordings.length === 0 || $("new-voice").open;
  renderStyles(found);
  renderVoices();
}

/** What a minimum still lacks, in words. */
function lacking(minutes, target) {
  return minutes >= target - 0.001 ? "complete" : `${(target - minutes).toFixed(1)} min missing`;
}

function renderStyles(found) {
  const progress = found && found.progress.find((p) => p.language === $("record-language").value);
  const rows = progress ? [
    { name: "All styles together", ...progress },
    ...progress.styles,
  ].map((s) => el("tr", { className: s.minutes >= s.target_minutes - 0.001 ? "" : "missing" },
    ...cells(s.name, `${s.minutes.toFixed(1)} of ${s.target_minutes} min`,
      lacking(s.minutes, s.target_minutes), `${s.sentences_done} of ${s.sentences_total} sentences`))) : [];
  $("style-progress").replaceChildren(...rows);
  const chosen = $("record-style").value;
  $("record-style").replaceChildren(el("option", { value: "", textContent: "All, in order" }),
    ...(progress ? progress.styles : []).map((s) => el("option", {
      value: s.style, selected: s.style === chosen,
      textContent: `${s.name} (${lacking(s.minutes, s.target_minutes)})`,
    })));
  showStyle();
}

/** The style of the sentence on screen, and how to read it. */
function showStyle() {
  const sentence = sentences[position];
  const found = state.recordings.find((r) => r.id === selectedVoice());
  const progress = found && found.progress.find((p) => p.language === $("record-language").value);
  const style = sentence && progress && progress.styles.find((s) => s.style === sentence.style);
  $("style-name").textContent = style ? `Read it: ${style.name}.` : "";
  $("style-direction").textContent = style ? style.direction : "";
}

/** Jumps to the first sentence still to record in the chosen style. */
function goToStyle() {
  if (recording) return;
  const style = $("record-style").value;
  const fits = (s) => !style || s.style === style;
  let next = sentences.findIndex((s) => fits(s) && !s.take);
  if (next < 0) next = sentences.findIndex(fits);
  position = Math.max(0, next);
  showSentence();
}

function renderVoices() {
  $("voice-list").replaceChildren(...state.voices.map((v) => el("li", {},
    el("strong", { textContent: v.name }),
    v.consent ? ` (consent of ${v.consent.person}, ${v.consent.date}) ` : " ",
    button("Export", () => exportVoice(v.id)),
    button("Delete", async () => {
      if (!confirm(`Delete the voice model ${v.name}? Export it first if you may need it.`)) return;
      await api("DELETE", `/voices/${v.id}`);
      await refresh();
    }))));
}

async function exportVoice(id) {
  const folder = prompt("Folder for the backup (full path, for example on your external disk):");
  if (!folder) return;
  say("Exporting...");
  const path = await api("POST", `/voices/${id}/export`, { folder });
  say(`Saved: ${path}`);
}

async function openTraining() {
  await refresh();
  $("training-dialog").showModal();
  showTab(jobs.some((j) => j.kind === "training" && j.state === "running") ? "progress" : "record");
  run(() => showCosts("training-costs"));
  const devices = await api("GET", "/devices").catch((e) => { say(e.message); return []; });
  const saved = localStorage.getItem("device");
  $("device").replaceChildren(...devices.map((d) =>
    el("option", { value: d.name, textContent: d.name, selected: d.name === saved })));
  $("device").onchange = () => {
    const device = devices.find((d) => d.name === $("device").value);
    const channels = device ? device.channels : 1;
    $("channel").replaceChildren(...Array.from({ length: channels }, (_, i) =>
      el("option", { value: i, textContent: i + 1, selected: String(i) === localStorage.getItem("channel") })));
    localStorage.setItem("device", $("device").value);
  };
  $("device").onchange();
  await loadSentences();
}

async function loadSentences() {
  renderRecordings();
  const voice = selectedVoice();
  $("training-offers").replaceChildren();
  $("training-quote").replaceChildren();
  $("check-result").replaceChildren();
  $("missing-list").hidden = true;
  if (!voice) { sentences = []; showSentence(); $("imported").replaceChildren(); return; }
  localStorage.setItem("voice", voice);
  $("missing-download").href = `/api/voices/${voice}/missing`;
  sentences = await api("GET", `/recordings/${voice}/${$("record-language").value}`);
  goToStyle();
  await showImports();
}

// ---------------------------------------------------------------- imported recordings

function importsPath() {
  return `/voices/${selectedVoice()}/imports/${$("record-language").value}`;
}

/** The imported files that are not takes yet, and what can be done with them. */
async function showImports() {
  if (!selectedVoice() || recording) return;
  const path = importsPath();
  const items = await api("GET", path);
  // New takes may have appeared.
  const current = sentences[position] && sentences[position].id;
  sentences = await api("GET", `/recordings/${selectedVoice()}/${$("record-language").value}`);
  position = Math.max(0, sentences.findIndex((s) => s.id === current));
  showSentence();
  $("imported").replaceChildren(...items.map((item) => el("li", {},
    el("strong", { textContent: item.name }), ` ${item.reason}. `,
    item.heard ? el("span", { className: "hint", textContent: `Heard: "${item.heard}" ` }) : null,
    button("Play", () => play(`/api${path}/${item.id}/audio`)),
    item.status === "unmatched" ? button("It is the sentence on screen", async () => {
      const sentence = sentences[position];
      if (!confirm(`Use this clip for: "${sentence.text}"?`)) return;
      await api("POST", `${path}/${item.id}/assign`, { sentence: sentence.id });
      await refresh();
      await showImports();
    }) : null,
    item.status === "waiting" || item.status === "failed"
      ? button("Process", () => api("POST", `${path}/${item.id}/process`)) : null,
    button("Discard", async () => {
      await api("DELETE", `${path}/${item.id}`);
      await showImports();
    }))));
}

async function importFiles() {
  const files = [...$("import-files").files];
  if (!selectedVoice()) throw new Error("Create or choose a voice first.");
  if (!files.length) throw new Error("Choose one or more audio files first.");
  const path = importsPath();
  for (const file of files) {
    say(`Reading ${file.name}...`);
    const form = new FormData();
    form.append("file", file);
    await api("POST", path, form);
  }
  $("import-files").value = "";
  await showImports();
}

async function showMissing() {
  if (!selectedVoice()) throw new Error("Create or choose a voice first.");
  const response = await fetch(`/api/voices/${selectedVoice()}/missing`);
  if (!response.ok) throw new Error("The list could not be made.");
  $("missing-list").textContent = await response.text();
  $("missing-list").hidden = false;
}

function showSentence() {
  const sentence = sentences[position];
  $("sentence").textContent = sentence ? sentence.text : "";
  $("sentence-number").textContent = sentence ? `Sentence ${position + 1} of ${sentences.length}` : "";
  const warnings = sentence && sentence.take ? sentence.take.warnings : [];
  $("warnings").replaceChildren(...warnings.map((w) => el("li", { textContent: w.message })));
  $("play").disabled = !(sentence && sentence.take);
  $("record").textContent = recording ? "Stop" : sentence && sentence.take ? "Redo" : "Record";
  showStyle();
}

async function toggleRecording() {
  const sentence = sentences[position];
  if (!sentence) throw new Error("Create or choose a voice first.");
  if (!recording) {
    localStorage.setItem("channel", $("channel").value);
    await api("POST", `/recordings/${selectedVoice()}/start`, {
      language: $("record-language").value, sentence: sentence.id,
      device: $("device").value, channel: Number($("channel").value),
    });
    recording = true;
    showSentence();
    levelTimer = setInterval(async () => {
      const level = await api("GET", "/recordings/level").catch(() => null);
      if (level) $("level").value = Math.max(-60, level.peak_dbfs);
    }, 80);
  } else {
    clearInterval(levelTimer);
    recording = false;
    $("level").value = -60;
    sentence.take = await api("POST", "/recordings/stop");
    showSentence();
    await refresh();
  }
}

function move(step) {
  if (recording || !sentences.length) return;
  position = (position + step + sentences.length) % sentences.length;
  showSentence();
}

async function createVoice() {
  const owner = $("voice-owner").checked;
  const consent = owner ? null : { person: $("consent-person").value, date: $("consent-date").value };
  const created = await api("POST", "/recordings", { name: $("voice-name").value, owner, consent });
  localStorage.setItem("voice", created.id);
  await refresh();
  $("recording-list").value = created.id;
  $("new-voice").open = false;
  await loadSentences();
}

// ---------------------------------------------------------------- renting

const RENTAL_FIELDS = [
  ["gpu_name", "GPU model", { placeholder: "any", maxLength: 40 },
    "For example RTX 3090. Empty means any model with enough memory."],
  ["min_gpu_ram_gb", "GPU memory, at least (GB)", { type: "number", min: 1 },
    "More memory means dearer machines. Too little and the job cannot run."],
  ["disk_gb", "Disk (GB)", { type: "number", min: 1 },
    "Room for the software, the models and the results. A larger disk adds a little to the price."],
  ["max_price_per_hour", "Maximum price per hour (USD)", { type: "number", step: "any", min: 0.01 },
    "Dearer offers are not shown. A higher limit finds more and faster machines."],
  ["max_hours", "Maximum run time (hours)", { type: "number", step: "any", min: 0.5 },
    "A job not finished by then is stopped and its machine destroyed. A finished one still waits for the download."],
  ["wait_hours", "Wait for the download (hours)", { type: "number", step: "any", min: 1, max: 24 },
    "If this computer is off or the app closed when the job ends, the machine waits this long, billed, " +
    "then destroys itself and the results are lost. A longer wait costs more only if it is used."],
];

function buildRentalForm(id) {
  $(id).append(...RENTAL_FIELDS.flatMap(([name, label, props, effect]) => [
    el("label", {}, `${label} `, el("input", { id: `${id}-${name}`, placeholder: "default", ...props })),
    el("p", { className: "hint", textContent: effect }),
  ]));
}

/** What the owner typed; an empty field means the default. */
function rentalChoices(id) {
  const choices = {};
  for (const [name, , props] of RENTAL_FIELDS) {
    const value = $(`${id}-${name}`).value.trim();
    if (value) choices[name] = props.type === "number" ? Number(value) : value;
  }
  return choices;
}

/** Writes the defaults used into the empty fields. */
function showDefaults(id, rental) {
  for (const [name] of RENTAL_FIELDS) {
    $(`${id}-${name}`).placeholder = rental[name] === null ? "any" : String(rental[name]);
  }
}

/** The list of offers. `pick` asks for the price of the one chosen. */
function showOffers(box, found, pick) {
  if (!found.offers.length) {
    box.replaceChildren(el("p", { textContent:
      "No machine fits these choices right now. Raise the price limit, change the choices or try later." }));
    return;
  }
  const radios = found.offers.map((o) => el("input", {
    type: "radio", name: `${box.id}-offer`, value: o.id, checked: o.id === found.selected,
  }));
  box.replaceChildren(
    el("p", { textContent: `Estimated time: ${found.estimated_hours.toFixed(1)} h` +
      (found.speed_measured ? " (from the speed of your last training)." : ".") }),
    found.presets.length ? table(["Detail", "Time", "About", "What it means"], found.presets.map((p) =>
      el("tr", {}, ...cells(p.detail, `${p.hours.toFixed(1)} h`, p.cost === null ? "-" : money(p.cost), p.effect)))) : "",
    table(["", "GPU", "GPU memory", "System memory", "Disk", "Reliability", "Where", "Per hour", "Estimated total"],
      found.offers.map((o, i) => el("tr", {}, ...cells(radios[i], o.gpu_name, `${o.gpu_ram_gb.toFixed(0)} GB`,
        `${o.cpu_ram_gb.toFixed(0)} GB`, `${o.disk_gb.toFixed(0)} GB`, `${(o.reliability * 100).toFixed(1)}%`,
        o.location, `${o.price_per_hour.toFixed(3)} USD`, money(o.estimated_total))))),
    button("Price of the chosen offer", () => pick(Number(radios.find((r) => r.checked).value))));
}

/** Shows a price; nothing is rented until the button under it is pressed. */
function showQuote(box, quote, confirmAction) {
  const accept = el("input", { type: "checkbox" });
  const needsAccept = !state.settings.upload_notice_accepted;
  box.replaceChildren(
    el("p", {}, el("strong", { textContent:
      `${quote.offer.gpu_name} ${quote.offer.location}: ${quote.offer.price_per_hour.toFixed(3)} USD per hour, ` +
      `${quote.disk_gb} GB of disk` })),
    el("p", { textContent: `Estimated: ${quote.estimated_hours.toFixed(1)} h, about ${money(quote.estimated_cost)}. ` +
      `At most ${quote.max_hours} h of running.` }),
    el("p", { textContent: `If the download has to wait, up to ${quote.waiting_hours} h more of billing, ` +
      `${money(quote.waiting_cost)}. Held against your spending limit: ${money(quote.worst_case_cost)}.` }),
    ...quote.notices.map((n) => el("p", { className: "hint", textContent: n })),
    needsAccept ? el("label", {}, accept, " I have read this") : null,
    button("Confirm and rent", async () => {
      await confirmAction({ quote_id: quote.id, accept_upload_notice: accept.checked });
      box.replaceChildren();
      await refresh();
    }, { className: "primary" }));
}

function trainingLanguages() {
  return [...document.querySelectorAll('input[name="train-language"]:checked')].map((i) => i.value);
}

function trainingChoices() {
  const number = (id) => ($(id).value.trim() ? Number($(id).value) : null);
  return {
    detail: $("train-detail").value,
    languages: trainingLanguages(),
    trial: $("train-trial").checked,
    checkpoints: number("train-checkpoints"),
    model_size: $("train-model").value || null,
    batch_size: number("train-batch"),
    learning_rate: number("train-rate"),
    ...rentalChoices("training-rental"),
  };
}

async function checkRecordings() {
  const report = await api("GET", `/training/${selectedVoice()}/check?languages=${trainingLanguages().join()}`);
  const ready = report.readiness;
  $("check-result").replaceChildren(
    el("p", { textContent: `${report.clips} good clips, ${report.minutes.toFixed(1)} minutes, ${report.held_out} kept for comparison.` }),
    el("p", {}, el("strong", { textContent: ready.passed
      ? "The recordings are complete: you can train."
      : "The training is offered once these are recorded:" })),
    el("ul", {}, ...ready.missing.map((m) => el("li", { textContent: m }))),
    el("ul", {}, ...report.problems.map((p) => el("li", { textContent: p }))));
  return ready.passed;
}

async function showTrainingOffers() {
  $("training-offers").replaceChildren();
  $("training-quote").replaceChildren();
  if (!await checkRecordings()) return;
  const voice = selectedVoice();
  const choices = trainingChoices();
  const found = await api("POST", `/training/${voice}/offers`, choices);
  showDefaults("training-rental", found.rental);
  showOffers($("training-offers"), found, async (offer) => {
    const quote = await api("POST", `/training/${voice}/quote`, { ...choices, offer_id: offer });
    showQuote($("training-quote"), quote, async (confirmation) => {
      await api("POST", "/training/start", confirmation);
      $("training-offers").replaceChildren();
      showTab("progress");
    });
  });
}

async function showRenderOffers() {
  $("cloud-quote").replaceChildren();
  const id = episode.id;
  const choices = rentalChoices("render-rental");
  const found = await api("POST", `/episodes/${id}/offers`, choices);
  showDefaults("render-rental", found.rental);
  showOffers($("render-offers"), found, async (offer) => {
    const quote = await api("POST", `/episodes/${id}/cloud-quote`, { ...choices, offer_id: offer });
    showQuote($("cloud-quote"), quote, async (confirmation) => {
      await api("POST", "/cloud-render", confirmation);
      $("render-offers").replaceChildren();
    });
  });
}

// ---------------------------------------------------------------- rented machines and costs

let instancesAt = 0;
async function showInstances() {
  instancesAt = Date.now();
  await showLost();
  const list = await api("GET", "/instances");
  const idle = list.filter((i) => i.state === "idle");
  const ending = (i) => i.minutes_left !== null && i.minutes_left < 30;
  // A machine that still holds results stays until they are downloaded or its time ends.
  const bound = (i) => (i.minutes_left === null || !(i.can_reconnect || ending(i)) ? null
    : el("span", { className: "warning", textContent:
      (i.can_reconnect ? "It keeps billing until the results are downloaded. " : "") +
      `It destroys itself in ${i.minutes_left} minutes at most: results not downloaded by then are lost.` }));
  $("instances").hidden = list.length === 0;
  $("instances").replaceChildren(
    el("strong", { textContent: idle.length
      ? "Rented machines are costing money while doing nothing:"
      : "Rented machines:" }),
    ...list.map((i) => el("div", {},
      el("span", { textContent: `Machine ${i.id}${i.title ? ` (${i.title})` : ""}: ` +
        `${i.state === "idle" ? "IDLE" : "working"}, ${i.reason}. ` +
        `${i.price_per_hour.toFixed(2)} USD per hour, about ${money(i.cost_so_far)} so far` +
        (i.billed === null ? " (estimate)." : `, billed ${money(i.billed)}.`) }),
      bound(i),
      i.can_reconnect ? button("Reconnect", async () => {
        await api("POST", "/catch-up");
        await showInstances();
      }, { className: "primary" }) : null,
      i.state === "idle" ? button("Destroy", async () => {
        if (!confirm(`Destroy machine ${i.id}? Anything on it that was not downloaded is lost.`)) return;
        await api("POST", `/instances/${i.id}/destroy`);
        await showInstances();
      }) : null)));
}

/** Results that were lost because their machine ended before the download. */
async function showLost() {
  const list = await api("GET", "/lost");
  $("lost").hidden = list.length === 0;
  $("lost").replaceChildren(...list.map((r) => el("div", {},
    el("span", { textContent: `${r.title || "A rented job"}, ${new Date(r.started * 1000).toLocaleString()}: ` +
      "the machine ended before its results were downloaded, so they are lost. It cost about " +
      `${money(r.billed === null ? r.spent || 0 : r.billed)}.` }),
    button("Dismiss", async () => {
      await api("POST", `/lost/${r.job}/dismiss`);
      await showLost();
    }))));
}

async function showCosts(box) {
  const costs = await api("GET", "/costs");
  const total = costs.total_billed === null
    ? `Spent so far: about ${money(costs.total)} (estimate).`
    : `Spent so far: ${money(costs.total)}. Billed by Vast.ai: ${money(costs.total_billed)}.`;
  $(box).replaceChildren(
    el("p", { textContent: total }),
    costs.note ? el("p", { className: "hint", textContent: costs.note }) : "",
    costs.rentals.length ? el("details", {}, el("summary", { textContent: "Each rental" }),
      table(["Date", "Job", "Estimated before", "Computed here", "Billed by Vast.ai"], costs.rentals.map((r) =>
        el("tr", {}, ...cells(r.started ? new Date(r.started * 1000).toLocaleDateString() : "-",
          r.title || "-", money(r.estimate), r.spent === null ? "running" : money(r.spent),
          r.billed === null ? "not yet" : money(r.billed)))))) : "");
}

let shownCandidates = "";
async function showCandidates() {
  const voice = selectedVoice();
  const found = voice && state.recordings.find((r) => r.id === voice && r.has_candidates);
  const key = found ? voice : "";
  if (key && key === shownCandidates) return;
  shownCandidates = key;
  if (!found) {
    $("candidates").replaceChildren(el("p", { textContent: "Nothing to listen to yet." }));
    return;
  }
  const candidates = await api("GET", `/training/${voice}/candidates`);
  const actor = el("select", {}, el("option", { value: "", textContent: "no actor" }),
    ...state.actors.map((a) => el("option", { value: a.id, textContent: a.name })));
  $("candidates").replaceChildren(
    el("label", {}, "Give the voice to ", actor),
    ...candidates.checkpoints.map((c) => el("div", { className: "job" },
      el("strong", { textContent: c.name }),
      el("div", {}, ...c.samples.map((_, i) => el("p", {},
        button("Play", () => play(`/api/training/${voice}/candidates/${c.name}/${i}`)),
        ` ${candidates.sentences[i] || ""}`))),
      button("Choose this one", async () => {
        await api("POST", `/training/${voice}/choose`, { checkpoint: c.name, actor_id: actor.value || null });
        shownCandidates = "";
        say("The voice is saved.");
        await refresh();
        await showCandidates();
      }, { className: "primary" }))));
}

async function importVoice() {
  const person = $("import-person").value;
  const consent = person ? { person, date: $("import-date").value } : null;
  say("Importing...");
  await api("POST", "/voices/import", { file: $("import-file").value, consent });
  say("The voice is imported.");
  await refresh();
}

// ---------------------------------------------------------------- encoding

async function openEncoding() {
  if (!episode) return;
  await save();
  const options = await api("GET", `/episodes/${episode.id}/options`);
  $("encode-summary").textContent = `About ${duration(options.audio_seconds)} of audio. ` +
    [options.warning, options.speed_advice].filter(Boolean).join(" ");
  $("encode-errors").replaceChildren(...options.errors.map((e) => el("li", { textContent: e })));
  $("local-estimate").textContent = options.local_seconds === null
    ? "free; time unknown until you measure the speed in Settings"
    : `free, about ${duration(options.local_seconds)}`;
  $("cloud-estimate").textContent =
    `about ${duration(options.cloud_hours * 3600)}, at most about ${options.cloud_max_cost_usd.toFixed(2)} USD`;
  $("encode").disabled = options.errors.length > 0;
  $("cloud-quote").replaceChildren();
  $("render-offers").replaceChildren();
  // This laptop is always the default.
  document.querySelector('input[name="where"][value="local"]').checked = true;
  chooseWhere();
  $("encoding-dialog").showModal();
  run(() => showCosts("encoding-costs"));
  await showLines();
}

function chooseWhere() {
  const cloud = document.querySelector('input[name="where"]:checked').value === "cloud";
  $("cloud-choices").hidden = !cloud;
  $("encode").textContent = cloud ? "Show offers and cost" : "Start";
  if (!cloud) {
    $("render-offers").replaceChildren();
    $("cloud-quote").replaceChildren();
  }
}

async function encode() {
  await save();
  if (document.querySelector('input[name="where"]:checked').value === "local") {
    await api("POST", `/episodes/${episode.id}/encode`);
  } else {
    await showRenderOffers();
  }
}

async function showLines() {
  if (!episode) return;
  const manifest = await api("GET", `/episodes/${episode.id}/lines`);
  const lines = manifest ? manifest.lines : [];
  const base = `/api/episodes/${episode.id}`;
  $("lines").replaceChildren(...lines.map((line, i) => el("li", { className: line.state },
    el("strong", { textContent: `${line.actor}: ` }), line.text,
    line.flags.length ? el("em", { textContent: ` (${line.flags.join(", ")})` }) : null,
    line.state === "pending" ? null : button("Play", () => play(`${base}/lines/${i}/audio`)),
    line.state === "pending" ? null : button("Redo", () => api("POST", `/episodes/${episode.id}/lines/${i}/redo`)))));
  const ready = lines.length > 0 && lines.every((l) => l.state !== "pending");
  $("downloads").replaceChildren(...(ready ? [["mp3", "Download MP3"], ["wav", "Download WAV"], ["notes", "Download the note"]]
    .map(([kind, label]) => el("a", { href: `${base}/export/${kind}`, textContent: label + " ", download: "" })) : []));
}

// ---------------------------------------------------------------- start

async function refresh() {
  state = await api("GET", "/state");
  renderActors();
  renderEpisodes();
  renderRecordings();
  paint();
}

function wire() {
  $("new-episode").onclick = () => run(newEpisode);
  $("episode-list").onchange = () => run(() => openEpisode($("episode-list").value));
  $("title").oninput = textChanged;
  $("language").onchange = textChanged;
  $("format").onchange = () => { textChanged(); run(readText); };
  $("find").onclick = () => openSearchPanel(view);
  $("add-actor").onclick = () => editActor(null);
  $("actor-save").onclick = () => run(saveActor);
  // Closing a popup never stops a job.
  document.querySelectorAll("dialog .close").forEach((b) => (b.onclick = () => b.closest("dialog").close()));
  $("open-settings").onclick = () => run(openSettings);
  $("settings-save").onclick = () => run(saveSettings);
  $("key-save").onclick = () => run(async () => {
    await api("PUT", "/key", { key: $("key").value });
    $("key").value = "";
    await api("POST", "/catch-up");
    await openSettings();
    await showInstances();
  });
  $("key-delete").onclick = () => run(async () => { await api("DELETE", "/key"); await openSettings(); });
  $("credit-show").onclick = () => run(async () => {
    const credit = await api("GET", "/credit");
    $("credit").textContent = `${credit.usd.toFixed(2)} USD. ${credit.reminder}`;
  });
  $("install").onclick = () => run(() => api("POST", "/install"));
  $("speed").onclick = () => run(() => api("POST", "/speed-check"));
  $("launcher").onclick = () => run(async () => say(`Added: ${await api("POST", "/launcher")}`));
  $("quit").onclick = () => run(async () => {
    if (!confirm("Quit? Jobs on this laptop stop and can be resumed later. A rented machine goes on " +
      "working and costing money. Once it has finished it waits for your download, for the time you " +
      "chose, then destroys itself and the results are lost.")) return;
    await save();
    await api("POST", "/quit");
    document.body.replaceChildren(el("p", { textContent: "Voice Podcast is closed. You can close this page." }));
  });
  $("open-training").onclick = () => run(openTraining);
  document.querySelectorAll("[data-tab]").forEach((b) => (b.onclick = () => showTab(b.dataset.tab)));
  $("recording-list").onchange = () => run(loadSentences);
  $("record-language").onchange = () => run(loadSentences);
  $("record-style").onchange = goToStyle;
  buildRentalForm("training-rental");
  buildRentalForm("render-rental");
  $("voice-owner").onchange = () => ($("consent").hidden = $("voice-owner").checked);
  $("voice-create").onclick = () => run(createVoice);
  $("record").onclick = () => run(toggleRecording);
  $("play").onclick = () => play(`/api/recordings/${selectedVoice()}/${$("record-language").value}/${sentences[position].id}/audio`);
  $("next").onclick = () => move(1);
  $("import-upload").onclick = () => run(importFiles);
  $("missing-show").onclick = () => run(showMissing);
  $("previous").onclick = () => move(-1);
  $("check").onclick = () => run(checkRecordings);
  $("training-offers-show").onclick = () => run(showTrainingOffers);
  // A price shown for other answers is no longer the right one.
  $("training-form").onchange = $("training-rental").onchange = () => {
    $("training-offers").replaceChildren();
    $("training-quote").replaceChildren();
  };
  document.querySelectorAll('input[name="where"]').forEach((i) => (i.onchange = chooseWhere));
  $("render-rental").onchange = () => {
    $("render-offers").replaceChildren();
    $("cloud-quote").replaceChildren();
  };
  $("import").onclick = () => run(importVoice);
  $("open-encoding").onclick = () => run(openEncoding);
  $("encode").onclick = () => run(encode);
  window.addEventListener("beforeunload", (event) => { if (unsaved) { run(save); event.preventDefault(); } });
}

async function start() {
  wire();
  await refresh();
  const last = localStorage.getItem("episode");
  const found = state.episodes.find((e) => e.id === last) || state.episodes[0];
  if (found) await openEpisode(found.id);
  else await newEpisode();
  poll();
  await showInstances();
}

run(start);
