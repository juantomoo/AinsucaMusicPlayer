const RADIO_MIRRORS = [
  "https://de1.api.radio-browser.info",
  "https://at1.api.radio-browser.info",
  "https://fi1.api.radio-browser.info",
];
const EQ_FREQS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const EQ_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
const EQ_PRESETS = {
  Plano: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  Rock: [4, 3, 1.5, -1, -1.5, 0, 2, 3.5, 4, 3],
  Graves: [6, 5, 3.5, 1.5, 0, 0, 0, 0.5, 1, 1],
  Vocal: [-2, -1.5, 0, 2, 4, 4, 3, 1, 0, -1],
  Electrónica: [5, 4, 2, 0, -1.5, 0.5, 2, 3.5, 4.5, 4],
};
const ACCENTS = {
  Ámbar: "#f0a848",
  Esmeralda: "#34d399",
  Coral: "#f87171",
  Cielo: "#38bdf8",
  Amatista: "#a78bfa",
  Crema: "#f7f4ef",
};

const state = {
  page: "radio",
  stage: "cover",
  radioCat: "colombia",
  streamSource: "audius",
  radioItems: [],
  streamItems: [],
  remoteAlbum: null,
  localTracks: [],
  queue: [],
  queueIdx: -1,
  shuffle: false,
  now: null,
  lyrics: null,
  lyricsLoading: false,
  eqGains: JSON.parse(localStorage.getItem("ainsuca.eq") || "[0,0,0,0,0,0,0,0,0,0]"),
  accent: localStorage.getItem("ainsuca.accent") || "#f0a848",
  darkness: parseFloat(localStorage.getItem("ainsuca.darkness") || "0.78"),
};

const audio = document.getElementById("audio-el");
let audioCtx = null;
let analyser = null;
let eqNodes = [];
let vizRaf = 0;
let deferredInstall = null;

function applyPrefs() {
  document.documentElement.style.setProperty("--accent", state.accent);
  document.documentElement.style.setProperty("--backdrop-darkness", String(state.darkness));
}
applyPrefs();

function toast(msg) {
  const el = document.getElementById("toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.add("hidden"), 3200);
}

function fmtTime(sec) {
  if (!Number.isFinite(sec) || sec < 0) return "0:00";
  const s = Math.floor(sec);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function esc(str) {
  const d = document.createElement("div");
  d.textContent = str ?? "";
  return d.innerHTML;
}

function ensureAudioGraph() {
  if (audioCtx) {
    if (audioCtx.state === "suspended") audioCtx.resume().catch(() => {});
    return;
  }
  try {
    const Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return;
    audioCtx = new Ctx();
    const src = audioCtx.createMediaElementSource(audio);
    let prev = src;
    eqNodes = EQ_FREQS.map((freq, i) => {
      const f = audioCtx.createBiquadFilter();
      f.type = i === 0 ? "lowshelf" : i === EQ_FREQS.length - 1 ? "highshelf" : "peaking";
      f.frequency.value = freq;
      f.Q.value = 1.4;
      f.gain.value = state.eqGains[i] || 0;
      prev.connect(f);
      prev = f;
      return f;
    });
    analyser = audioCtx.createAnalyser();
    analyser.fftSize = 128;
    prev.connect(analyser);
    analyser.connect(audioCtx.destination);
  } catch {
    // Algunos streams sin CORS no permiten AudioContext; audio sigue sonando normal.
  }
}

function updateMediaSession() {
  if (!("mediaSession" in navigator) || !state.now) return;
  const art = state.now.art ? [{ src: state.now.art, sizes: "512x512" }] : [];
  try {
    navigator.mediaSession.metadata = new MediaMetadata({
      title: state.now.title || "Ainsuca",
      artist: state.now.artist || "",
      album: state.now.album || "Ainsuca",
      artwork: art,
    });
    navigator.mediaSession.setActionHandler("play", () => audio.play().catch(() => {}));
    navigator.mediaSession.setActionHandler("pause", () => audio.pause());
    navigator.mediaSession.setActionHandler("previoustrack", prevTrack);
    navigator.mediaSession.setActionHandler("nexttrack", nextTrack);
    navigator.mediaSession.setActionHandler("seekto", (d) => {
      if (!state.now?.isLive && Number.isFinite(d.seekTime)) audio.currentTime = d.seekTime;
    });
  } catch { /* ignore */ }
}

function playItem(item) {
  state.now = item;
  audio.src = item.url;
  audio.crossOrigin = item.isLocal ? null : "anonymous";
  audio.play().catch((err) => {
    // Fallback sin CORS si un stream radio bloquea Web Audio
    if (!item.isLocal && audio.crossOrigin) {
      audio.removeAttribute("crossorigin");
      audio.src = item.url;
      audio.play().catch(() => toast(`No se pudo reproducir: ${err.message || item.title}`));
    } else {
      toast(`No se pudo reproducir: ${item.title}`);
    }
  });
  updateMiniPlayer();
  updateAmbientBg();
  updateMediaSession();
  if (!item.isLive) loadLyrics(item.artist, item.title);
  else state.lyrics = null;
  if (state.page === "now") renderNow();
}

function updateMiniPlayer() {
  const titleEl = document.getElementById("mini-title");
  const artistEl = document.getElementById("mini-artist");
  const cov = document.getElementById("mini-cover");
  if (!state.now) {
    titleEl.textContent = "Ainsuca listo";
    artistEl.textContent = "Elige radio, streaming o archivos locales";
    cov.style.backgroundImage = "";
    cov.textContent = "A";
    return;
  }
  titleEl.textContent = state.now.title;
  artistEl.textContent = state.now.isLive ? `EN VIVO · ${state.now.artist}` : state.now.artist;
  if (state.now.art) {
    cov.style.backgroundImage = `url("${state.now.art}")`;
    cov.textContent = "";
  } else {
    cov.style.backgroundImage = "";
    cov.textContent = (state.now.title || "A")[0].toUpperCase();
  }
}

function updateAmbientBg() {
  const bg = document.getElementById("ambient-bg");
  if (state.now?.art) bg.style.backgroundImage = `url("${state.now.art}")`;
  else bg.style.backgroundImage = "";
}

function prevTrack() {
  if (audio.currentTime > 3 && !state.now?.isLive) {
    audio.currentTime = 0;
    return;
  }
  if (state.queue.length === 0) return;
  state.queueIdx = (state.queueIdx - 1 + state.queue.length) % state.queue.length;
  playItem(state.queue[state.queueIdx]);
}

function nextTrack() {
  if (state.queue.length === 0) return;
  state.queueIdx = state.shuffle
    ? Math.floor(Math.random() * state.queue.length)
    : (state.queueIdx + 1) % state.queue.length;
  playItem(state.queue[state.queueIdx]);
}

function setQueueAndPlay(list, idx = 0) {
  state.queue = list.slice();
  state.queueIdx = idx;
  playItem(state.queue[idx]);
  if (state.page === "queue") renderQueue();
}

function navigate(page) {
  state.page = page;
  document.querySelectorAll(".nav-btn").forEach((b) => b.classList.toggle("active", b.dataset.page === page));
  document.querySelectorAll(".view").forEach((v) => v.classList.toggle("active", v.id === `view-${page}`));
  if (page === "radio" && !state.radioItems.length) loadRadio();
  if (page === "streaming" && !state.streamItems.length) loadStreaming();
  if (page === "local") renderLocal();
  if (page === "now") renderNow();
  if (page === "queue") renderQueue();
  if (page === "eq") renderEq();
  if (page === "settings") renderSettings();
}

// --- Radio Browser + SomaFM ---
async function loadRadio(query = "") {
  const el = document.getElementById("view-radio");
  el.innerHTML = radioHeaderHtml() + `<div class="empty">Sintonizando emisoras…</div>`;
  bindRadioFilters();
  try {
    let items = [];
    if (state.radioCat === "somafm" && !query) {
      const r = await fetch("https://api.somafm.com/channels.json");
      const j = await r.json();
      items = (j.channels || []).map((c) => ({
        title: c.title,
        artist: "SomaFM",
        sub: c.genre || "Sin anuncios",
        art: c.largeimage || c.image || "",
        url: `https://ice2.somafm.com/${encodeURIComponent(c.id)}-128-mp3`,
        codec: "MP3 128k",
        isLive: true,
      }));
    } else {
      const path = query
        ? `/json/stations/search?name=${encodeURIComponent(query)}&limit=36&order=votes&reverse=true&hidebroken=true`
        : state.radioCat === "colombia"
          ? `/json/stations/bycountrycodeexact/CO?limit=36&order=votes&reverse=true&hidebroken=true`
          : state.radioCat === "top"
            ? `/json/stations/topvote/36?hidebroken=true`
            : `/json/stations/bytag/${encodeURIComponent(state.radioCat)}?limit=36&order=votes&reverse=true&hidebroken=true`;
      for (const m of RADIO_MIRRORS) {
        try {
          const r = await fetch(m + path);
          if (!r.ok) continue;
          const j = await r.json();
          items = j.filter((s) => s.url_resolved && /^https?:/.test(s.url_resolved)).map((s) => ({
            title: s.name || "Emisora",
            artist: s.countrycode || "Radio",
            sub: s.tags || s.codec || "",
            art: /^https?:/.test(s.favicon || "") ? s.favicon : "",
            url: s.url_resolved,
            codec: `${(s.codec || "MP3").toUpperCase()} ${s.bitrate || ""}k`,
            isLive: true,
          }));
          if (items.length) break;
        } catch { /* next mirror */ }
      }
    }
    state.radioItems = items;
    renderRadio();
  } catch (e) {
    el.innerHTML = radioHeaderHtml() + `<div class="error-txt">Error cargando emisoras: ${esc(e.message)}</div>`;
    bindRadioFilters();
  }
}

function radioHeaderHtml() {
  const cats = [
    ["colombia", "Colombia"], ["somafm", "SomaFM"], ["top", "Top Mundial"],
    ["rock", "Rock"], ["electronic", "Electrónica"], ["jazz", "Jazz"],
    ["salsa", "Salsa"], ["ambient", "Ambient"], ["classical", "Clásica"],
  ];
  return `
    <div class="view-header">
      <div><h1>Radio en vivo</h1><div class="subtitle">Radio Browser API & SomaFM</div></div>
    </div>
    <div class="pills">${cats.map(([k, l]) => `<button class="pill-btn ${state.radioCat === k ? "active" : ""}" data-rcat="${k}">${l}</button>`).join("")}</div>
  `;
}
function bindRadioFilters() {
  document.querySelectorAll("[data-rcat]").forEach((b) =>
    b.addEventListener("click", () => {
      state.radioCat = b.dataset.rcat;
      loadRadio();
    })
  );
}
function renderRadio() {
  const el = document.getElementById("view-radio");
  if (!state.radioItems.length) {
    el.innerHTML = radioHeaderHtml() + `<div class="empty">No se encontraron emisoras.</div>`;
    bindRadioFilters();
    return;
  }
  el.innerHTML =
    radioHeaderHtml() +
    `<div class="grid">${state.radioItems.map((it, i) => `
      <button class="card ${state.now?.url === it.url ? "playing" : ""}" data-ridx="${i}">
        ${it.art ? `<img class="cover" src="${esc(it.art)}" alt="" loading="lazy" />` : `<div class="cover">${esc(it.title[0] || "R")}</div>`}
        <div style="min-width:0;flex:1">
          <div class="card-title">${esc(it.title)}</div>
          <div class="card-sub">${esc(it.artist)} · ${esc(it.sub)}</div>
          <span class="badge live">EN VIVO · ${esc(it.codec)}</span>
        </div>
      </button>`).join("")}</div>`;
  bindRadioFilters();
  el.querySelectorAll("[data-ridx]").forEach((b) =>
    b.addEventListener("click", () => setQueueAndPlay(state.radioItems, Number(b.dataset.ridx)))
  );
}

// --- Streaming abierto (Audius / HearThis / Archive.org) ---
async function loadStreaming(query = "") {
  state.remoteAlbum = null;
  const el = document.getElementById("view-streaming");
  el.innerHTML = streamHeaderHtml() + `<div class="empty">Cargando catálogo abierto…</div>`;
  bindStreamFilters();
  try {
    let items = [];
    if (state.streamSource === "audius") {
      const host = "https://discoveryprovider.audius.co";
      const url = query
        ? `${host}/v1/tracks/search?query=${encodeURIComponent(query)}&app_name=ainsuca`
        : `${host}/v1/tracks/trending?limit=30&app_name=ainsuca`;
      const j = await (await fetch(url)).json();
      items = (j.data || []).map((t) => ({
        title: t.title,
        artist: t.user?.name || "Audius",
        album: t.genre || "Audius",
        art: t.artwork?.["480x480"] || t.artwork?.["150x150"] || "",
        url: `${host}/v1/tracks/${t.id}/stream?app_name=ainsuca`,
        duration: t.duration || 0,
        kind: "track",
        isLive: false,
      }));
    } else if (state.streamSource === "hearthis") {
      const url = query
        ? `https://api-v2.hearthis.at/search/?t=${encodeURIComponent(query)}&count=24`
        : `https://api-v2.hearthis.at/feed/?type=popular&count=24`;
      const j = await (await fetch(url)).json();
      items = (Array.isArray(j) ? j : []).filter((t) => t.stream_url).map((t) => ({
        title: t.title,
        artist: t.user?.username || "HearThis",
        album: t.genre || "Mix",
        art: t.artwork_url || t.thumb || "",
        url: t.stream_url,
        duration: Number(t.duration || 0),
        kind: "track",
        isLive: false,
      }));
    } else {
      const q = query
        ? `mediatype:audio AND (${query})`
        : "mediatype:audio AND collection:netlabels";
      const url = `https://archive.org/advancedsearch.php?q=${encodeURIComponent(q)}&fl[]=identifier&fl[]=title&fl[]=creator&rows=24&output=json`;
      const j = await (await fetch(url)).json();
      items = (j.response?.docs || []).map((d) => ({
        id: d.identifier,
        title: d.title || d.identifier,
        artist: Array.isArray(d.creator) ? d.creator[0] : (d.creator || "Archive.org"),
        album: "Archive.org",
        art: `https://archive.org/services/img/${encodeURIComponent(d.identifier)}`,
        kind: "album",
        isLive: false,
      }));
    }
    state.streamItems = items;
    renderStreaming();
  } catch (e) {
    el.innerHTML = streamHeaderHtml() + `<div class="error-txt">Error cargando streaming: ${esc(e.message)}</div>`;
    bindStreamFilters();
  }
}

async function openArchiveAlbum(album) {
  const el = document.getElementById("view-streaming");
  el.innerHTML = `<div class="empty">Cargando pistas de «${esc(album.title)}»…</div>`;
  try {
    const j = await (await fetch(`https://archive.org/metadata/${encodeURIComponent(album.id)}`)).json();
    const tracks = (j.files || [])
      .filter((f) => /\.(mp3|ogg|flac|m4a|opus)$/i.test(f.name || ""))
      .slice(0, 60)
      .map((f) => ({
        title: f.title || f.name.replace(/\.[^.]+$/, ""),
        artist: f.artist || album.artist,
        album: album.title,
        art: album.art,
        url: `https://archive.org/download/${encodeURIComponent(album.id)}/${encodeURIComponent(f.name)}`,
        kind: "track",
        isLive: false,
      }));
    state.remoteAlbum = { album, tracks };
    renderStreaming();
  } catch (e) {
    toast(`Error abriendo álbum: ${e.message}`);
    renderStreaming();
  }
}

function streamHeaderHtml() {
  const srcs = [["audius", "Audius"], ["hearthis", "HearThis"], ["archive", "Archive.org"]];
  return `
    <div class="view-header">
      <div><h1>Streaming abierto</h1><div class="subtitle">Audius · HearThis.at · Archive.org (compatible con navegador y APK)</div></div>
    </div>
    <div class="pills">${srcs.map(([k, l]) => `<button class="pill-btn ${state.streamSource === k ? "active" : ""}" data-ssrc="${k}">${l}</button>`).join("")}</div>
  `;
}
function bindStreamFilters() {
  document.querySelectorAll("[data-ssrc]").forEach((b) =>
    b.addEventListener("click", () => {
      state.streamSource = b.dataset.ssrc;
      loadStreaming();
    })
  );
}
function renderStreaming() {
  const el = document.getElementById("view-streaming");
  if (state.remoteAlbum) {
    const { album, tracks } = state.remoteAlbum;
    el.innerHTML = `
      <div class="view-header">
        <button class="pill-btn" id="btn-back-stream">← Volver</button>
        <div style="flex:1"><h1 style="font-size:18px">${esc(album.title)}</h1><div class="subtitle">${esc(album.artist)} · ${tracks.length} canciones</div></div>
      </div>
      ${tracks.map((t, i) => `
        <div class="list-row" data-aidx="${i}">
          <span class="idx">${i + 1}</span>
          <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist)}</div></div>
        </div>`).join("")}
    `;
    document.getElementById("btn-back-stream").addEventListener("click", () => {
      state.remoteAlbum = null;
      renderStreaming();
    });
    el.querySelectorAll("[data-aidx]").forEach((r) =>
      r.addEventListener("click", () => setQueueAndPlay(tracks, Number(r.dataset.aidx)))
    );
    return;
  }
  el.innerHTML =
    streamHeaderHtml() +
    `<div class="grid">${state.streamItems.map((it, i) => `
      <button class="card vertical ${state.now?.url === it.url ? "playing" : ""}" data-sidx="${i}">
        ${it.art ? `<img class="cover" src="${esc(it.art)}" alt="" loading="lazy" />` : `<div class="cover">${esc(it.title[0] || "♪")}</div>`}
        <div class="card-title">${esc(it.title)}</div>
        <div class="card-sub">${esc(it.artist)}</div>
        <span class="badge">${it.kind === "album" ? "ÁLBUM" : "CANCIÓN"}</span>
      </button>`).join("")}</div>`;
  bindStreamFilters();
  el.querySelectorAll("[data-sidx]").forEach((b) =>
    b.addEventListener("click", () => {
      const it = state.streamItems[Number(b.dataset.sidx)];
      if (it.kind === "album") openArchiveAlbum(it);
      else setQueueAndPlay(state.streamItems.filter((x) => x.kind === "track"), state.streamItems.filter((x) => x.kind === "track").indexOf(it));
    })
  );
}

// --- Archivos locales en el dispositivo ---
function renderLocal() {
  const el = document.getElementById("view-local");
  el.innerHTML = `
    <div class="view-header">
      <div><h1>Canciones locales</h1><div class="subtitle">Reproduce MP3, FLAC, OGG, M4A o WAV desde tu teléfono o PC</div></div>
      <button class="pill-btn primary" id="btn-pick-files">Elegir archivos</button>
    </div>
    ${state.localTracks.length ? state.localTracks.map((t, i) => `
      <div class="list-row ${state.now?.url === t.url ? "active" : ""}" data-lidx="${i}">
        <span class="idx">${i + 1}</span>
        <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist)}</div></div>
      </div>`).join("") : `<div class="empty">Pulsa «Elegir archivos» para cargar música guardada en tu dispositivo.</div>`}
  `;
  document.getElementById("btn-pick-files").addEventListener("click", () =>
    document.getElementById("local-file-input").click()
  );
  el.querySelectorAll("[data-lidx]").forEach((r) =>
    r.addEventListener("click", () => setQueueAndPlay(state.localTracks, Number(r.dataset.lidx)))
  );
}

document.getElementById("local-file-input").addEventListener("change", (ev) => {
  const files = Array.from(ev.target.files || []);
  const added = files.map((f) => {
    const clean = f.name.replace(/\.[^.]+$/, "");
    const parts = clean.split(" - ");
    return {
      title: parts.length > 1 ? parts.slice(1).join(" - ").trim() : clean,
      artist: parts.length > 1 ? parts[0].trim() : "Archivo local",
      album: "Dispositivo",
      art: "",
      url: URL.createObjectURL(f),
      isLocal: true,
      isLive: false,
    };
  });
  state.localTracks = state.localTracks.concat(added);
  if (added.length) toast(`${added.length} canciones cargadas`);
  renderLocal();
});

// --- Letras sincronizadas (LRCLIB) ---
function parseLrc(raw) {
  const cues = [];
  for (const line of raw.split("\n")) {
    const m = line.match(/^\[(\d{2}):(\d{2})(?:\.(\d{1,3}))?\]\s*(.*)$/);
    if (!m) continue;
    const ms = Number(m[1]) * 60000 + Number(m[2]) * 1000 + Number((m[3] || "0").padEnd(3, "0").slice(0, 3));
    if (m[4].trim()) cues.push({ time: ms / 1000, text: m[4].trim() });
  }
  return cues.sort((a, b) => a.time - b.time);
}

async function loadLyrics(artist, title) {
  state.lyricsLoading = true;
  state.lyrics = null;
  try {
    const q = encodeURIComponent(`${artist} ${title}`.trim());
    const r = await fetch(`https://lrclib.net/api/search?q=${q}`);
    const list = await r.json();
    const best = Array.isArray(list) ? list.find((x) => x.syncedLyrics) || list[0] : null;
    if (best?.syncedLyrics) {
      state.lyrics = { synced: true, cues: parseLrc(best.syncedLyrics) };
    } else if (best?.plainLyrics) {
      state.lyrics = { synced: false, lines: best.plainLyrics.split("\n") };
    }
  } catch { /* ignore */ }
  state.lyricsLoading = false;
  if (state.page === "now" && state.stage === "lyrics") renderNow();
}

function renderNow() {
  const el = document.getElementById("view-now");
  const modeBtns = `
    <div class="pills" style="justify-content:center">
      ${[["cover", "Portada"], ["visuals", "Visuales"], ["lyrics", "Letras"]].map(([k, l]) =>
        `<button class="pill-btn ${state.stage === k ? "active" : ""}" data-stage="${k}">${l}</button>`
      ).join("")}
    </div>`;
  if (!state.now) {
    el.innerHTML = `${modeBtns}<div class="empty">Elige una canción o emisora para comenzar.</div>`;
    bindStageBtns();
    return;
  }
  let body = "";
  if (state.stage === "cover") {
    body = state.now.art
      ? `<img class="now-cover" src="${esc(state.now.art)}" alt="" />`
      : `<div class="now-cover">${esc((state.now.title || "A")[0].toUpperCase())}</div>`;
  } else if (state.stage === "visuals") {
    body = `<canvas id="viz-canvas" width="640" height="220"></canvas>`;
  } else {
    if (state.lyricsLoading) body = `<div class="empty">Buscando letra en LRCLIB…</div>`;
    else if (state.lyrics?.synced) {
      body = `<div class="lyrics-box" id="lyrics-box">${state.lyrics.cues.map((c, i) =>
        `<button class="lyric-line" data-ltime="${c.time}" data-lidx="${i}">${esc(c.text)}</button>`
      ).join("")}</div>`;
    } else if (state.lyrics?.lines) {
      body = `<div class="lyrics-box">${state.lyrics.lines.map((l) => `<div class="lyric-line near">${esc(l)}</div>`).join("")}</div>`;
    } else {
      body = `<div class="empty">${state.now.isLive ? "Las emisoras en vivo no tienen letra sincronizada." : "No se encontró letra para esta canción."}</div>`;
    }
  }
  el.innerHTML = `
    <div class="now-stage">
      ${modeBtns}
      ${body}
      <div>
        <h2 style="margin:6px 0 4px">${esc(state.now.title)}</h2>
        <div class="subtitle">${esc(state.now.artist)}${state.now.album ? " · " + esc(state.now.album) : ""}</div>
      </div>
    </div>`;
  bindStageBtns();
  el.querySelectorAll("[data-ltime]").forEach((b) =>
    b.addEventListener("click", () => {
      if (!state.now?.isLive) audio.currentTime = Number(b.dataset.ltime);
    })
  );
  if (state.stage === "visuals") startViz();
  else cancelAnimationFrame(vizRaf);
}

function bindStageBtns() {
  document.querySelectorAll("[data-stage]").forEach((b) =>
    b.addEventListener("click", () => {
      state.stage = b.dataset.stage;
      renderNow();
    })
  );
}

function startViz() {
  cancelAnimationFrame(vizRaf);
  const canvas = document.getElementById("viz-canvas");
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  const bins = new Uint8Array(analyser ? analyser.frequencyBinCount : 48);
  const draw = () => {
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (analyser && !audio.paused) analyser.getByteFrequencyData(bins);
    const barW = canvas.width / 32;
    const t = performance.now() / 350;
    for (let i = 0; i < 32; i++) {
      const val = analyser && !audio.paused && bins[i] > 0
        ? bins[i] / 255
        : (audio.paused ? 0.08 : 0.25 + 0.2 * Math.abs(Math.sin(t + i * 0.45)));
      const h = Math.max(8, val * (canvas.height - 24));
      ctx.fillStyle = state.accent;
      ctx.globalAlpha = 0.4 + val * 0.6;
      ctx.fillRect(i * barW + 3, canvas.height - h - 10, barW - 6, h);
    }
    ctx.globalAlpha = 1;
    vizRaf = requestAnimationFrame(draw);
  };
  draw();
}

function renderQueue() {
  const el = document.getElementById("view-queue");
  el.innerHTML = `
    <div class="view-header">
      <h1>Cola (${state.queue.length})</h1>
      <button class="pill-btn" id="btn-clear-q">Vaciar</button>
    </div>
    ${state.queue.length ? state.queue.map((t, i) => `
      <div class="list-row ${i === state.queueIdx ? "active" : ""}" data-qidx="${i}">
        <span class="idx">${i + 1}</span>
        <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist)}</div></div>
      </div>`).join("") : `<div class="empty">La cola está vacía.</div>`}
  `;
  document.getElementById("btn-clear-q").addEventListener("click", () => {
    state.queue = [];
    state.queueIdx = -1;
    renderQueue();
  });
  el.querySelectorAll("[data-qidx]").forEach((r) =>
    r.addEventListener("click", () => {
      state.queueIdx = Number(r.dataset.qidx);
      playItem(state.queue[state.queueIdx]);
      renderQueue();
    })
  );
}

function renderEq() {
  const el = document.getElementById("view-eq");
  el.innerHTML = `
    <div class="view-header"><h1>Ecualizador de 10 bandas</h1></div>
    <div class="pills">${Object.keys(EQ_PRESETS).map((name) =>
      `<button class="pill-btn" data-eqp="${name}">${name}</button>`
    ).join("")}</div>
    <div class="eq-grid">${EQ_LABELS.map((lbl, i) => `
      <div class="eq-band">
        <header><span>${lbl} Hz</span><span id="eql-${i}">${(state.eqGains[i] >= 0 ? "+" : "") + state.eqGains[i].toFixed(1)} dB</span></header>
        <input type="range" min="-12" max="12" step="0.5" value="${state.eqGains[i]}" data-eqi="${i}" />
      </div>`).join("")}</div>
  `;
  el.querySelectorAll("[data-eqp]").forEach((b) =>
    b.addEventListener("click", () => {
      state.eqGains = EQ_PRESETS[b.dataset.eqp].slice();
      state.eqGains.forEach((g, i) => { if (eqNodes[i]) eqNodes[i].gain.value = g; });
      localStorage.setItem("ainsuca.eq", JSON.stringify(state.eqGains));
      renderEq();
    })
  );
  el.querySelectorAll("[data-eqi]").forEach((inp) =>
    inp.addEventListener("input", () => {
      const i = Number(inp.dataset.eqi);
      const val = Number(inp.value);
      state.eqGains[i] = val;
      if (eqNodes[i]) eqNodes[i].gain.value = val;
      document.getElementById(`eql-${i}`).textContent = `${val >= 0 ? "+" : ""}${val.toFixed(1)} dB`;
      localStorage.setItem("ainsuca.eq", JSON.stringify(state.eqGains));
    })
  );
}

function renderSettings() {
  const el = document.getElementById("view-settings");
  el.innerHTML = `
    <div class="view-header"><h1>Ajustes y apariencia</h1></div>
    <div class="settings-card">
      <strong>Color de acento</strong>
      <div class="pills">${Object.entries(ACCENTS).map(([name, hex]) =>
        `<button class="pill-btn ${state.accent === hex ? "active" : ""}" data-acc="${hex}">${name}</button>`
      ).join("")}</div>
      <strong>Oscuridad del fondo ambiental (${Math.round(state.darkness * 100)}%)</strong>
      <input id="dark-slider" type="range" min="0.35" max="0.96" step="0.02" value="${state.darkness}" />
    </div>
    <div class="settings-card">
      <strong>Ainsuca PWA v0.1.0-alpha.0</strong>
      <span class="subtitle">Licencia MIT · Funciona en PC, Android (Redmi 10), iOS y Smart TVs. En Android usa «Añadir a pantalla de inicio» o instala la APK nativa WebView.</span>
    </div>
  `;
  el.querySelectorAll("[data-acc]").forEach((b) =>
    b.addEventListener("click", () => {
      state.accent = b.dataset.acc;
      localStorage.setItem("ainsuca.accent", state.accent);
      applyPrefs();
      renderSettings();
    })
  );
  document.getElementById("dark-slider").addEventListener("input", (e) => {
    state.darkness = Number(e.target.value);
    localStorage.setItem("ainsuca.darkness", String(state.darkness));
    applyPrefs();
  });
}

// Eventos globales
document.querySelectorAll(".nav-btn").forEach((b) =>
  b.addEventListener("click", () => navigate(b.dataset.page))
);
document.getElementById("btn-brand").addEventListener("click", () => navigate("radio"));
document.getElementById("btn-open-now").addEventListener("click", () => navigate("now"));
document.getElementById("btn-lyrics-shortcut").addEventListener("click", () => {
  state.stage = "lyrics";
  navigate("now");
});
document.getElementById("btn-play").addEventListener("click", () => {
  ensureAudioGraph();
  if (audio.paused) {
    if (!audio.src && state.queue.length) playItem(state.queue[0]);
    else audio.play().catch(() => {});
  } else audio.pause();
});
document.getElementById("btn-prev").addEventListener("click", prevTrack);
document.getElementById("btn-next").addEventListener("click", nextTrack);
document.getElementById("btn-shuffle").addEventListener("click", (e) => {
  state.shuffle = !state.shuffle;
  e.currentTarget.classList.toggle("active", state.shuffle);
});
document.getElementById("btn-mute").addEventListener("click", () => {
  audio.muted = !audio.muted;
  toast(audio.muted ? "Silenciado" : "Sonido activo");
});
document.getElementById("vol-slider").addEventListener("input", (e) => {
  audio.volume = Number(e.target.value) / 100;
});
document.getElementById("seek-slider").addEventListener("input", (e) => {
  if (!state.now?.isLive && Number.isFinite(audio.duration) && audio.duration > 0) {
    audio.currentTime = (Number(e.target.value) / 1000) * audio.duration;
  }
});
document.getElementById("global-search").addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  const q = e.target.value.trim();
  if (state.page === "streaming") loadStreaming(q);
  else {
    navigate("radio");
    loadRadio(q);
  }
});

audio.addEventListener("play", () => {
  ensureAudioGraph();
  document.getElementById("icon-play").classList.add("hidden");
  document.getElementById("icon-pause").classList.remove("hidden");
});
audio.addEventListener("pause", () => {
  document.getElementById("icon-play").classList.remove("hidden");
  document.getElementById("icon-pause").classList.add("hidden");
});
audio.addEventListener("ended", () => {
  if (!state.now?.isLive) nextTrack();
});
audio.addEventListener("timeupdate", () => {
  const cur = audio.currentTime || 0;
  const dur = state.now?.isLive ? 0 : (audio.duration || 0);
  document.getElementById("time-cur").textContent = state.now?.isLive ? "LIVE" : fmtTime(cur);
  document.getElementById("time-dur").textContent = state.now?.isLive ? "∞" : fmtTime(dur);
  if (dur > 0) {
    document.getElementById("seek-slider").value = String(Math.round((cur / dur) * 1000));
  }
  if (state.page === "now" && state.stage === "lyrics" && state.lyrics?.synced) {
    const cues = state.lyrics.cues;
    let activeIdx = 0;
    for (let i = 0; i < cues.length; i++) {
      if (cues[i].time <= cur) activeIdx = i;
      else break;
    }
    const box = document.getElementById("lyrics-box");
    if (box) {
      box.querySelectorAll(".lyric-line").forEach((el, i) => {
        el.classList.toggle("active", i === activeIdx);
        el.classList.toggle("near", Math.abs(i - activeIdx) === 1);
      });
      const activeEl = box.querySelector(".lyric-line.active");
      if (activeEl) activeEl.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  }
});

// PWA install prompt + Service Worker
window.addEventListener("beforeinstallprompt", (e) => {
  e.preventDefault();
  deferredInstall = e;
  document.getElementById("btn-install").classList.remove("hidden");
});
document.getElementById("btn-install").addEventListener("click", async () => {
  if (!deferredInstall) return;
  deferredInstall.prompt();
  await deferredInstall.userChoice;
  deferredInstall = null;
  document.getElementById("btn-install").classList.add("hidden");
});

if ("serviceWorker" in navigator && (location.protocol === "https:" || location.hostname === "localhost")) {
  navigator.serviceWorker.register("./sw.js").catch(() => {});
}

// Carga inicial
loadRadio();
