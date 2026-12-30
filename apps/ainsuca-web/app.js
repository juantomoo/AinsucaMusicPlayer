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
  page: "local",
  stage: "cover",
  radioCat: "colombia",
  streamSource: "audius",
  radioItems: [],
  streamItems: [],
  remoteAlbum: null,
  localTracks: [],
  localFolders: [], // [{ id, name, source: 'android'|'idb'|'mem' }]
  queue: [],
  queueIdx: -1,
  shuffle: false,
  now: null,
  isPlaying: false,
  nativeLoaded: false,
  localScanning: false,
  curSec: 0,
  durSec: 0,
  pendingSeekSec: 0,
  lyrics: null,
  lyricsLoading: false,
  eqGains: JSON.parse(localStorage.getItem("ainsuca.eq") || "[0,0,0,0,0,0,0,0,0,0]"),
  accent: localStorage.getItem("ainsuca.accent") || "#f0a848",
  darkness: parseFloat(localStorage.getItem("ainsuca.darkness") || "0.78"),
};

const AUDIO_EXT_RE = /\.(mp3|flac|ogg|opus|m4a|aac|wav|alac|aiff)$/i;
const hasAndroidBridge = () => typeof window.AinsucaAndroid === "object" && window.AinsucaAndroid !== null;
const hasNativeAudio = () => hasAndroidBridge() && typeof window.AinsucaAndroid.hasNativeAudio === "function" && window.AinsucaAndroid.hasNativeAudio();

function saveSession() {
  try {
    const serializableQ = state.queue.filter((t) => t && t.url && !t.url.startsWith("blob:"));
    const nowUrl = state.now?.url;
    const idx = nowUrl ? serializableQ.findIndex((t) => t.url === nowUrl) : -1;
    localStorage.setItem("ainsuca.session", JSON.stringify({
      queue: serializableQ,
      queueIdx: idx,
      now: state.now && !state.now.url?.startsWith("blob:") ? state.now : null,
      positionSec: Number.isFinite(audio.currentTime) ? audio.currentTime : 0,
      shuffle: state.shuffle,
    }));
  } catch { /* quota */ }
}

function restoreSession() {
  try {
    const raw = localStorage.getItem("ainsuca.session");
    if (!raw) return;
    const s = JSON.parse(raw);
    state.shuffle = Boolean(s.shuffle);
    document.getElementById("btn-shuffle")?.classList.toggle("active", state.shuffle);
    if (Array.isArray(s.queue) && s.queue.length) {
      state.queue = s.queue;
      state.queueIdx = typeof s.queueIdx === "number" ? s.queueIdx : 0;
    }
    if (s.now && s.now.url) {
      state.now = s.now;
      state.pendingSeekSec = !s.now.isLive && Number.isFinite(s.positionSec) ? s.positionSec : 0;
      updateMiniPlayer();
      updateAmbientBg();
      updateMediaSession();
    }
  } catch { /* ignore */ }
}

// IndexedDB para persistir FileSystemDirectoryHandle en Chrome/Edge/PWA
function openFoldersDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("ainsuca-folders", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("handles", { keyPath: "id" });
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}
async function idbGetFolders() {
  try {
    const db = await openFoldersDb();
    return await new Promise((resolve) => {
      const tx = db.transaction("handles", "readonly");
      const r = tx.objectStore("handles").getAll();
      r.onsuccess = () => resolve(r.result || []);
      r.onerror = () => resolve([]);
    });
  } catch { return []; }
}
async function idbSaveFolder(entry) {
  try {
    const db = await openFoldersDb();
    await new Promise((resolve) => {
      const tx = db.transaction("handles", "readwrite");
      tx.objectStore("handles").put(entry);
      tx.oncomplete = resolve;
      tx.onerror = resolve;
    });
  } catch { /* ignore */ }
}
async function idbRemoveFolder(id) {
  try {
    const db = await openFoldersDb();
    await new Promise((resolve) => {
      const tx = db.transaction("handles", "readwrite");
      tx.objectStore("handles").delete(id);
      tx.oncomplete = resolve;
      tx.onerror = resolve;
    });
  } catch { /* ignore */ }
}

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
  // En Android APK usamos el Equalizer nativo vinculado a MediaPlayer (cero silencio CORS).
  // En navegadores web NUNCA interceptamos <audio> con createMediaElementSource por defecto
  // porque eso silencia permanentemente emisoras y streams sin cabeceras CORS.
  return;
}

function syncPlayIcon(playing) {
  state.isPlaying = playing;
  document.getElementById("icon-play").classList.toggle("hidden", playing);
  document.getElementById("icon-pause").classList.toggle("hidden", !playing);
}

function syncProgressUi(cur, dur) {
  state.curSec = cur;
  state.durSec = dur;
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
}

window.onAinsucaNativeState = (ev) => {
  if (!ev) return;
  if (ev.state === "playing") {
    syncPlayIcon(true);
    syncProgressUi(ev.currentTime || 0, ev.duration || 0);
  } else if (ev.state === "buffering") {
    syncPlayIcon(true);
  } else if (ev.state === "paused") {
    syncPlayIcon(false);
    syncProgressUi(ev.currentTime || 0, ev.duration || 0);
    saveSession();
  } else if (ev.state === "ended") {
    syncPlayIcon(false);
    state.nativeLoaded = false;
    if (!state.now?.isLive) nextTrack();
  } else if (ev.state === "error") {
    syncPlayIcon(false);
    state.nativeLoaded = false;
    toast(ev.error || "No se pudo reproducir el audio");
  }
};

window.onAinsucaNativeMeta = (meta) => {
  if (!meta) return;
  state.now = {
    title: meta.title || "Audio",
    artist: meta.artist || "Ainsuca",
    album: meta.album || "",
    url: meta.url || "",
    isLive: Boolean(meta.isLive),
    art: "",
  };
  state.nativeLoaded = true;
  updateMiniPlayer();
  updateAmbientBg();
  if (state.page === "now") renderNow();
};

window.onAinsucaNativeAction = (action) => {
  if (action === "next") nextTrack();
  else if (action === "prev") prevTrack();
};

window.ainsucaNavigate = (page) => navigate(page);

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

function playItem(item, startAtSec = 0) {
  state.now = item;
  state.pendingSeekSec = 0;
  state.curSec = startAtSec > 0 ? startAtSec : 0;
  state.durSec = 0;
  if (hasNativeAudio()) {
    const targetSrc = item.docUri || item.url;
    state.nativeLoaded = true;
    window.AinsucaAndroid.setEqGains(JSON.stringify(state.eqGains));
    window.AinsucaAndroid.playMedia(
      targetSrc,
      item.title || "Ainsuca",
      item.artist || "",
      item.album || "",
      Boolean(item.isLive),
      startAtSec > 0 ? startAtSec : 0
    );
    syncPlayIcon(true);
  } else {
    audio.removeAttribute("crossorigin");
    audio.src = item.url;
    if (startAtSec > 0 && !item.isLive) {
      const applySeek = () => {
        try { audio.currentTime = startAtSec; } catch { /* ignore */ }
        audio.removeEventListener("loadedmetadata", applySeek);
      };
      audio.addEventListener("loadedmetadata", applySeek);
    }
    audio.play().catch((err) => {
      syncPlayIcon(false);
      toast(`No se pudo reproducir: ${err.message || item.title}`);
    });
  }
  updateMiniPlayer();
  updateAmbientBg();
  updateMediaSession();
  saveSession();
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
  if (state.curSec > 3 && !state.now?.isLive) {
    if (hasNativeAudio()) window.AinsucaAndroid.seekMedia(0);
    else audio.currentTime = 0;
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
  saveSession();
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
function coverHtml(art, label) {
  const ch = esc((label || "A")[0].toUpperCase());
  if (!art) return `<div class="cover">${ch}</div>`;
  return `<div class="cover-wrap"><img class="cover" src="${esc(art)}" alt="" loading="lazy" onerror="const s=this.nextElementSibling;if(s)s.style.display='grid';this.remove()" /><div class="cover cover-fb" style="display:none">${ch}</div></div>`;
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
    `<div class="grid radio-grid">${state.radioItems.map((it, i) => `
      <button class="card ${state.now?.url === it.url ? "playing" : ""}" data-ridx="${i}">
        ${coverHtml(it.art, it.title)}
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
        ${coverHtml(it.art, it.title)}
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

// --- Carpetas explícitas seleccionadas por el usuario (sin escaneo global del dispositivo) ---
async function walkDirHandle(dirHandle, folderId, label, out, depth = 0) {
  if (depth > 8 || out.length >= 4000) return;
  for await (const [name, handle] of dirHandle.entries()) {
    if (out.length >= 4000) break;
    if (handle.kind === "directory") {
      await walkDirHandle(handle, folderId, name, out, depth + 1);
    } else if (handle.kind === "file" && AUDIO_EXT_RE.test(name)) {
      const file = await handle.getFile();
      const clean = name.replace(/\.[^.]+$/, "");
      const parts = clean.split(" - ");
      out.push({
        title: parts.length > 1 ? parts.slice(1).join(" - ").trim() : clean,
        artist: parts.length > 1 ? parts[0].trim() : label,
        album: label,
        art: "",
        url: URL.createObjectURL(file),
        folderUri: folderId,
        isLocal: true,
        isLive: false,
      });
    }
  }
}

async function refreshLocalFoldersAndTracks(forceScan = true) {
  if (hasAndroidBridge()) {
    try {
      const folders = JSON.parse(window.AinsucaAndroid.getFolders() || "[]");
      state.localFolders = folders.map((f) => ({ id: f.uri, name: f.name, source: "android" }));
      if (typeof window.AinsucaAndroid.getCachedTracks === "function") {
        const cached = JSON.parse(window.AinsucaAndroid.getCachedTracks() || "[]");
        state.localTracks = Array.isArray(cached) ? cached : [];
      } else {
        state.localTracks = JSON.parse(window.AinsucaAndroid.scanFolders() || "[]");
      }
      if (state.page === "local") renderLocal();
      if (forceScan && state.localFolders.length && typeof window.AinsucaAndroid.scanFoldersAsync === "function") {
        state.localScanning = true;
        if (state.page === "local") renderLocal();
        window.AinsucaAndroid.scanFoldersAsync();
      }
    } catch {
      state.localFolders = [];
      state.localTracks = [];
      state.localScanning = false;
      if (state.page === "local") renderLocal();
    }
    return;
  }
  const saved = await idbGetFolders();
  state.localFolders = saved.map((e) => ({ id: e.id, name: e.name, source: "idb" }));
  const collected = [];
  for (const entry of saved) {
    try {
      const perm = await entry.handle.queryPermission({ mode: "read" });
      if (perm === "granted") {
        await walkDirHandle(entry.handle, entry.id, entry.name, collected);
      }
    } catch { /* user must re-grant */ }
  }
  if (collected.length || saved.length) state.localTracks = collected;
  if (state.page === "local") renderLocal();
}

window.onAinsucaTracksReady = (tracks) => {
  state.localScanning = false;
  state.localTracks = Array.isArray(tracks) ? tracks : [];
  if (state.page === "local") renderLocal();
  if (window._ainsucaNotifyScan) {
    window._ainsucaNotifyScan = false;
    toast(`Escaneo listo: ${state.localTracks.length} canciones`);
  }
};

window.onAinsucaFoldersChanged = () => {
  window._ainsucaNotifyScan = true;
  refreshLocalFoldersAndTracks(true);
};

async function addLocalFolder() {
  if (hasAndroidBridge()) {
    window.AinsucaAndroid.pickFolder();
    return;
  }
  if (typeof window.showDirectoryPicker === "function") {
    try {
      const handle = await window.showDirectoryPicker({ mode: "read" });
      const id = `idb:${handle.name}:${Date.now()}`;
      await idbSaveFolder({ id, name: handle.name, handle });
      await refreshLocalFoldersAndTracks();
      toast(`Carpeta agregada: ${handle.name} (${state.localTracks.length} canciones)`);
    } catch { /* cancelled */ }
    return;
  }
  document.getElementById("local-file-input").click();
}

async function removeLocalFolder(id) {
  if (hasAndroidBridge()) {
    window.AinsucaAndroid.removeFolder(id);
    await refreshLocalFoldersAndTracks();
    toast("Carpeta quitada (archivos del teléfono intactos)");
    return;
  }
  if (id.startsWith("idb:")) {
    await idbRemoveFolder(id);
    await refreshLocalFoldersAndTracks();
  } else {
    state.localFolders = state.localFolders.filter((f) => f.id !== id);
    state.localTracks = state.localTracks.filter((t) => t.folderUri !== id);
    renderLocal();
  }
  toast("Carpeta quitada (archivos intactos)");
}

function renderLocal() {
  const el = document.getElementById("view-local");
  const folderHtml = state.localFolders.length
    ? state.localFolders.map((f) => `
      <div class="list-row" style="background:rgba(255,255,255,0.03)">
        <div class="grow"><div class="card-title">${esc(f.name)}</div><div class="card-sub">${f.source === "android" ? "Carpeta del teléfono (SAF)" : "Carpeta seleccionada"}</div></div>
        <button class="pill-btn" data-rfolder="${esc(f.id)}">Quitar</button>
      </div>`).join("")
    : `<div class="subtitle">Ninguna carpeta agregada todavía. Solo se indexará lo que tú selecciones (no se escanea todo el dispositivo).</div>`;

  el.innerHTML = `
    <div class="view-header">
      <div><h1>Carpetas locales</h1><div class="subtitle">Agrega una o varias carpetas; Ainsuca nunca escanea todo tu dispositivo</div></div>
      <div style="display:flex;gap:6px">
        <button class="pill-btn primary" id="btn-add-folder">Agregar carpeta</button>
        ${state.localFolders.length ? `<button class="pill-btn" id="btn-rescan-folders">Reescanear</button>` : ""}
      </div>
    </div>
    <div class="settings-card">${folderHtml}</div>
    ${state.localTracks.length ? state.localTracks.map((t, i) => `
      <div class="list-row ${state.now?.url === t.url ? "active" : ""}" data-lidx="${i}">
        <span class="idx">${i + 1}</span>
        <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist)} · ${esc(t.album || "")}</div></div>
      </div>`).join("") : `
      <div class="empty">
        ${state.localScanning
          ? "Indexando tus carpetas seleccionadas en segundo plano…"
          : "Pulsa «Agregar carpeta» para elegir qué carpetas de música reproducir."}
        <div style="display:flex;gap:8px;justify-content:center;margin-top:14px">
          <button class="pill-btn accent" id="btn-go-stream">Explorar Stream</button>
          <button class="pill-btn" id="btn-go-radio">Ir a Radio</button>
        </div>
      </div>`}
  `;
  document.getElementById("btn-go-stream")?.addEventListener("click", () => navigate("streaming"));
  document.getElementById("btn-go-radio")?.addEventListener("click", () => navigate("radio"));
  document.getElementById("btn-add-folder").addEventListener("click", addLocalFolder);
  document.getElementById("btn-rescan-folders")?.addEventListener("click", async () => {
    if (hasAndroidBridge() && typeof window.AinsucaAndroid.scanFoldersAsync === "function") {
      window._ainsucaNotifyScan = true;
      state.localScanning = true;
      renderLocal();
      window.AinsucaAndroid.scanFoldersAsync();
      return;
    }
    await refreshLocalFoldersAndTracks();
    toast(`Escaneo listo: ${state.localTracks.length} canciones`);
  });
  el.querySelectorAll("[data-rfolder]").forEach((b) =>
    b.addEventListener("click", () => removeLocalFolder(b.dataset.rfolder))
  );
  el.querySelectorAll("[data-lidx]").forEach((r) =>
    r.addEventListener("click", () => setQueueAndPlay(state.localTracks, Number(r.dataset.lidx)))
  );
}

document.getElementById("local-file-input").addEventListener("change", (ev) => {
  const files = Array.from(ev.target.files || []).filter((f) => AUDIO_EXT_RE.test(f.name) || f.type.startsWith("audio/"));
  if (!files.length) return;
  const rel = files[0].webkitRelativePath || "Carpeta";
  const folderName = rel.split("/")[0] || "Carpeta";
  const folderId = `mem:${folderName}:${Date.now()}`;
  const added = files.map((f) => {
    const clean = f.name.replace(/\.[^.]+$/, "");
    const parts = clean.split(" - ");
    return {
      title: parts.length > 1 ? parts.slice(1).join(" - ").trim() : clean,
      artist: parts.length > 1 ? parts[0].trim() : folderName,
      album: folderName,
      art: "",
      url: URL.createObjectURL(f),
      folderUri: folderId,
      isLocal: true,
      isLive: false,
    };
  });
  state.localFolders.push({ id: folderId, name: folderName, source: "mem" });
  state.localTracks = state.localTracks.concat(added);
  toast(`Carpeta «${folderName}»: ${added.length} canciones`);
  ev.target.value = "";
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
      if (!state.now?.isLive) {
        if (hasNativeAudio()) window.AinsucaAndroid.seekMedia(Number(b.dataset.ltime));
        else audio.currentTime = Number(b.dataset.ltime);
      }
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
    const playing = hasNativeAudio() ? state.isPlaying : !audio.paused;
    if (analyser && playing) analyser.getByteFrequencyData(bins);
    const barW = canvas.width / 32;
    const t = performance.now() / 350;
    for (let i = 0; i < 32; i++) {
      const val = analyser && playing && bins[i] > 0
        ? bins[i] / 255
        : (!playing ? 0.08 : 0.25 + 0.2 * Math.abs(Math.sin(t + i * 0.45)));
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
    saveSession();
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
      if (hasNativeAudio()) window.AinsucaAndroid.setEqGains(JSON.stringify(state.eqGains));
      localStorage.setItem("ainsuca.eq", JSON.stringify(state.eqGains));
      renderEq();
    })
  );
  el.querySelectorAll("[data-eqi]").forEach((inp) =>
    inp.addEventListener("input", () => {
      const i = Number(inp.dataset.eqi);
      const val = Number(inp.value);
      state.eqGains[i] = val;
      if (hasNativeAudio()) window.AinsucaAndroid.setEqGains(JSON.stringify(state.eqGains));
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
document.getElementById("btn-brand").addEventListener("click", () => navigate("local"));
document.getElementById("btn-open-now").addEventListener("click", () => navigate("now"));
document.getElementById("btn-lyrics-shortcut").addEventListener("click", () => {
  state.stage = "lyrics";
  navigate("now");
});
document.getElementById("btn-play").addEventListener("click", () => {
  if (hasNativeAudio()) {
    if (state.isPlaying) {
      window.AinsucaAndroid.pauseMedia();
    } else if (state.nativeLoaded && !state.pendingSeekSec) {
      window.AinsucaAndroid.resumeMedia();
    } else if (state.now) {
      playItem(state.now, state.pendingSeekSec || 0);
    } else if (state.queue.length) {
      playItem(state.queue[0]);
    }
    return;
  }
  if (audio.paused) {
    if (!audio.src) {
      if (state.now?.url) playItem(state.now, state.pendingSeekSec || 0);
      else if (state.queue.length) playItem(state.queue[0]);
    } else {
      audio.play().catch((err) => toast(`No se pudo reproducir: ${err.message}`));
    }
  } else audio.pause();
});
document.getElementById("btn-prev").addEventListener("click", prevTrack);
document.getElementById("btn-next").addEventListener("click", nextTrack);
document.getElementById("btn-shuffle").addEventListener("click", (e) => {
  state.shuffle = !state.shuffle;
  e.currentTarget.classList.toggle("active", state.shuffle);
  saveSession();
});
document.getElementById("btn-mute").addEventListener("click", () => {
  const nextMuted = hasNativeAudio() ? !Boolean(window._ainsucaMuted) : !audio.muted;
  window._ainsucaMuted = nextMuted;
  if (hasNativeAudio()) window.AinsucaAndroid.setMuted(nextMuted);
  else audio.muted = nextMuted;
  toast(nextMuted ? "Silenciado" : "Sonido activo");
});
document.getElementById("vol-slider").addEventListener("input", (e) => {
  const v = Number(e.target.value) / 100;
  if (hasNativeAudio()) window.AinsucaAndroid.setVolume(v);
  else audio.volume = v;
});
document.getElementById("seek-slider").addEventListener("input", (e) => {
  if (!state.now?.isLive && state.durSec > 0) {
    const t = (Number(e.target.value) / 1000) * state.durSec;
    if (hasNativeAudio()) window.AinsucaAndroid.seekMedia(t);
    else audio.currentTime = t;
  }
});
document.getElementById("global-search").addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  const q = e.target.value.trim();
  if (state.page === "radio") {
    loadRadio(q);
  } else {
    navigate("streaming");
    loadStreaming(q);
  }
});

audio.addEventListener("play", () => {
  syncPlayIcon(true);
});
audio.addEventListener("pause", () => {
  syncPlayIcon(false);
  saveSession();
});
audio.addEventListener("error", () => {
  if (!hasNativeAudio() && state.now) {
    syncPlayIcon(false);
    toast(`Error reproduciendo: ${state.now.title}`);
  }
});
window.addEventListener("pagehide", saveSession);
window.addEventListener("beforeunload", saveSession);
audio.addEventListener("ended", () => {
  if (!state.now?.isLive) nextTrack();
});
audio.addEventListener("timeupdate", () => {
  if (!hasNativeAudio()) {
    syncProgressUi(audio.currentTime || 0, state.now?.isLive ? 0 : (audio.duration || 0));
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

// Carga inicial: Biblioteca local primero → Streaming → Radio
restoreSession();
renderLocal();
refreshLocalFoldersAndTracks();
