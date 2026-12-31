import {
  loadTaste,
  getReaction,
  toggleReaction,
  clearReactionByUid,
  isDisliked,
  summarizeTaste,
  exportTasteJson,
  mergeTasteJson,
  normKey,
} from "./taste.js";
import {
  t,
  LANG_PREFS,
  getLangPref,
  setLangPref,
  getEffectiveLang,
  applyStaticI18n,
} from "./i18n.js";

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
const THEMES = {
  obsidian: "Obsidian",
  oled: "OLED puro",
  emerald: "Esmeralda",
  violet: "Amatista",
  slate: "Pizarra",
  sepia: "Sepia oscuro",
};
const ACCENTS = {
  amber: { label: "Ámbar", hex: "#f59e0b", light: "#fccd5e", soft: "rgba(245,158,11,0.18)" },
  emerald: { label: "Esmeralda", hex: "#25c78b", light: "#6be8b8", soft: "rgba(37,199,139,0.18)" },
  coral: { label: "Coral", hex: "#f46363", light: "#fd9c94", soft: "rgba(244,99,99,0.18)" },
  violet: { label: "Violeta", hex: "#a855f7", light: "#cb94fc", soft: "rgba(168,85,247,0.18)" },
  cyan: { label: "Cian", hex: "#26bee4", light: "#7adef7", soft: "rgba(38,190,228,0.18)" },
  cream: { label: "Crema", hex: "#f1e9da", light: "#fcf9f1", soft: "rgba(241,233,218,0.18)" },
};
const CARD_STYLES = { open: "Abierto", tonal: "Tonal", bordered: "Con borde" };
const RADIUS_PRESETS = { sharp: "Rectas", normal: "Normales", round: "Suaves" };
const MUSICMP3_CATS = [
  ["top", "Destacados"],
  ["new", "Nuevos"],
  ["rock", "Rock"],
  ["post-punk", "Post-Punk"],
  ["ambient", "Ambient"],
  ["electronic", "Electrónica"],
  ["bolero", "Bolero"],
  ["salsa", "Salsa"],
  ["metal", "Metal"],
  ["jazz", "Jazz"],
  ["latin", "Latino"],
];

const hasAndroidBridge = () => typeof window.AinsucaAndroid === "object" && window.AinsucaAndroid !== null;
const hasNativeAudio = () => hasAndroidBridge() && typeof window.AinsucaAndroid.hasNativeAudio === "function" && window.AinsucaAndroid.hasNativeAudio();
const hasNativeSources = () => hasAndroidBridge() && typeof window.AinsucaAndroid.hasNativeSources === "function" && window.AinsucaAndroid.hasNativeSources();

function loadAccentKey() {
  const saved = localStorage.getItem("ainsuca.accentKey");
  if (saved && ACCENTS[saved]) return saved;
  const hex = (localStorage.getItem("ainsuca.accent") || "").toLowerCase();
  const match = Object.entries(ACCENTS).find(([, v]) => v.hex.toLowerCase() === hex);
  return match ? match[0] : "amber";
}

const state = {
  page: "local",
  stage: "cover",
  radioCat: "colombia",
  streamSource: hasNativeSources() ? "explore" : "audius",
  streamStatus: "",
  streamError: "",
  debugEvents: [],
  musicMp3Cat: "",
  streamQuery: "",
  streamFilter: "all",
  streamSort: "relevance",
  streamSelectMode: false,
  selectedStreamIds: new Set(),
  radioItems: [],
  streamItems: [],
  remoteAlbum: null,
  localTracks: [],
  localFolders: [], // [{ id, name, source: 'android'|'idb'|'mem' }]
  queue: [],
  queueIdx: -1,
  shuffle: false,
  repeat: "off", // 'off' | 'all' | 'one'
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
  themePreset: localStorage.getItem("ainsuca.theme") || "obsidian",
  accentKey: loadAccentKey(),
  cardStyle: localStorage.getItem("ainsuca.cardStyle") || "tonal",
  radiusPreset: localStorage.getItem("ainsuca.radius") || "normal",
  backdropEnabled: localStorage.getItem("ainsuca.backdropEnabled") !== "0",
  haloIntensity: parseFloat(localStorage.getItem("ainsuca.halo") || "0.9"),
  darkness: parseFloat(localStorage.getItem("ainsuca.darkness") || "0.78"),
  tasteData: loadTaste(),
  skipOnDislike: localStorage.getItem("ainsuca.skipOnDislike") !== "0",
  partyMode: localStorage.getItem("ainsuca.partyMode") === "1",
  confirmDeleteDislikedUid: null,
  exploreData: null,
  exploreQuery: "",
  exploreSeeds: [],
  exploreArtist: null,
  exploreAlbum: null,
  explorePlaylist: null,
  updateInfo: null,
  updateStatus: "",
  updateChecking: false,
  swWaiting: null,
  downloads: [],
  dlSeq: 1,
};

const _dlAborts = new Map();
function fmtBytes(n) {
  if (!n || n <= 0) return "0 B";
  if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MiB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KiB`;
  return `${n} B`;
}
const hasNativeDownloads = () =>
  hasAndroidBridge() && typeof window.AinsucaAndroid.startDownload === "function";

window.onAinsucaLocalTrackAdded = (track) => {
  if (!track || !track.url) return;
  if (!state.localTracks.some((t) => t.url === track.url)) {
    state.localTracks.push(track);
    if (state.page === "local") renderLocal();
  }
};

window.onAinsucaDownloadProgress = (ev) => {
  const entry = state.downloads.find((d) => d.id === ev?.reqId);
  if (!entry) return;
  if (ev.status === "import_failed") {
    entry.importing = false;
    entry.indexError = ev.error || "No se pudo importar";
    toast(`Error importando «${entry.title}»: ${entry.indexError}`);
  } else {
    entry.status = ev.status || entry.status;
    if (typeof ev.bytesDone === "number" && ev.bytesDone >= 0) entry.bytesDone = ev.bytesDone;
    if (typeof ev.bytesTotal === "number" && ev.bytesTotal > 0) entry.bytesTotal = ev.bytesTotal;
    if (ev.localUrl) entry.localUrl = ev.localUrl;
    if (ev.docUri) entry.docUri = ev.docUri;
    if (ev.folderName) entry.folderName = ev.folderName;
    if (ev.imported) {
      entry.imported = true;
      entry.importing = false;
      entry.indexError = null;
    }
    if (ev.error) entry.error = ev.error;
    if (ev.status === "completed") {
      if (ev.imported) toast(`Descargada e importada a Biblioteca: ${entry.title}`);
      else toast(`Descargada (${fmtBytes(entry.bytesDone)}): ${entry.title}`);
    } else if (ev.status === "failed") {
      toast(`Error descargando «${entry.title}»: ${entry.error || "fallo de red"}`);
    } else if (ev.status === "cancelled") {
      toast(`Descarga cancelada: ${entry.title}`);
    }
  }
  if (state.page === "queue") renderQueue();
  if (state.page === "streaming") {
    const b = document.getElementById("btn-open-dlq");
    if (b) b.textContent = dlQueueLabel();
  }
};

function dlQueueLabel() {
  const act = state.downloads.filter((d) => d.status === "downloading" || d.status === "queued").length;
  return act > 0 ? `Descargas (${act} activas)` : `Descargas (${state.downloads.length})`;
}

async function runBrowserDownload(entry) {
  const ctrl = new AbortController();
  _dlAborts.set(entry.id, ctrl);
  entry.status = "downloading";
  if (state.page === "queue") renderQueue();
  try {
    const resp = await fetch(entry.url, { signal: ctrl.signal });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const ct = (resp.headers.get("content-type") || "").toLowerCase();
    if (ct.includes("text/html") || ct.includes("application/json")) {
      throw new Error(`Respuesta no-audio (${ct})`);
    }
    const tot = Number(resp.headers.get("content-length") || 0);
    entry.bytesTotal = tot > 0 ? tot : -1;
    const reader = resp.body?.getReader();
    const chunks = [];
    let done = 0;
    let lastUi = 0;
    if (reader) {
      while (true) {
        const { done: fin, value } = await reader.read();
        if (fin) break;
        chunks.push(value);
        done += value.byteLength;
        entry.bytesDone = done;
        if (done - lastUi >= 128 * 1024) {
          lastUi = done;
          if (state.page === "queue") renderQueue();
        }
      }
    } else {
      const buf = await resp.arrayBuffer();
      chunks.push(new Uint8Array(buf));
      done = buf.byteLength;
      entry.bytesDone = done;
    }
    const ext = ct.includes("flac") ? "flac" : ct.includes("ogg") ? "ogg" : ct.includes("mp4") ? "m4a" : "mp3";
    const blob = new Blob(chunks, { type: ct || "audio/mpeg" });
    const objUrl = URL.createObjectURL(blob);
    entry.localUrl = objUrl;
    entry.status = "completed";
    const a = document.createElement("a");
    a.href = objUrl;
    a.download = `${entry.artist || "Artista"} - ${entry.title || "Cancion"}.${ext}`.replace(/[\\/:*?"<>|]/g, " ");
    a.click();
    toast(`Descargada (${fmtBytes(done)}): ${entry.title}`);
  } catch (e) {
    if (ctrl.signal.aborted) {
      entry.status = "cancelled";
      toast(`Descarga cancelada: ${entry.title}`);
    } else {
      entry.status = "failed";
      entry.error = e.message || "Error de descarga";
      toast(`Error descargando «${entry.title}»: ${entry.error}`);
    }
  } finally {
    _dlAborts.delete(entry.id);
    if (state.page === "queue") renderQueue();
  }
}

function enqueueDownload(item, organizeInLibrary = true) {
  if (!item || !item.url || item.isLive || item.isLocal) {
    toast("Esta canción no tiene enlace directo de descarga.");
    return;
  }
  const existing = state.downloads.find(
    (d) => d.url === item.url && (d.status === "queued" || d.status === "downloading")
  );
  if (existing) {
    toast("Esta canción ya está en la cola de descargas.");
    return;
  }
  const id = state.dlSeq++;
  const entry = {
    id,
    title: item.title || "Canción",
    artist: item.artist || "Artista",
    album: item.album || "Singles",
    source: item.source || "Stream",
    art: item.art || "",
    url: item.url,
    referer: item.referer || "",
    userAgent: item.userAgent || "",
    organizeInLibrary,
    status: "queued",
    bytesDone: 0,
    bytesTotal: -1,
    imported: false,
    importing: false,
    localUrl: "",
    docUri: "",
    folderName: organizeInLibrary ? "Biblioteca" : "Descargas",
    error: "",
    indexError: "",
  };
  state.downloads.unshift(entry);
  toast(`Añadida a cola de descargas: «${entry.title}»`);
  if (hasNativeDownloads()) {
    entry.status = "downloading";
    window.AinsucaAndroid.startDownload(
      id,
      entry.url,
      entry.title,
      entry.artist,
      entry.album,
      entry.source,
      entry.referer,
      entry.userAgent,
      organizeInLibrary
    );
  } else {
    runBrowserDownload(entry);
  }
  if (state.page === "queue") renderQueue();
  else if (state.page === "streaming") {
    const b = document.getElementById("btn-open-dlq");
    if (b) b.textContent = dlQueueLabel();
  }
}

function cancelDownloadById(id) {
  const entry = state.downloads.find((d) => d.id === id);
  if (!entry) return;
  if (hasNativeDownloads()) window.AinsucaAndroid.cancelDownload(id);
  else _dlAborts.get(id)?.abort();
  if (entry.status === "queued") entry.status = "cancelled";
  if (state.page === "queue") renderQueue();
}

function retryDownloadById(id) {
  const entry = state.downloads.find((d) => d.id === id);
  if (!entry) return;
  entry.status = "queued";
  entry.bytesDone = 0;
  entry.bytesTotal = -1;
  entry.error = "";
  entry.indexError = "";
  if (hasNativeDownloads()) {
    entry.status = "downloading";
    window.AinsucaAndroid.startDownload(
      entry.id,
      entry.url,
      entry.title,
      entry.artist,
      entry.album,
      entry.source,
      entry.referer,
      entry.userAgent,
      entry.organizeInLibrary
    );
  } else {
    runBrowserDownload(entry);
  }
  if (state.page === "queue") renderQueue();
}

const AUDIO_EXT_RE = /\.(mp3|flac|ogg|opus|m4a|aac|wav|alac|aiff)$/i;

function saveSession() {
  try {
    const serializableQ = state.queue.filter((t) => t && t.url && !t.url.startsWith("blob:"));
    const nowUrl = state.now?.url;
    const idx = nowUrl ? serializableQ.findIndex((t) => t.url === nowUrl) : -1;
    localStorage.setItem("ainsuca.session", JSON.stringify({
      queue: serializableQ,
      queueIdx: idx,
      now: state.now && !state.now.url?.startsWith("blob:") ? state.now : null,
      positionSec: hasNativeAudio() ? state.curSec : (Number.isFinite(audio.currentTime) ? audio.currentTime : 0),
      shuffle: state.shuffle,
      repeat: state.repeat,
    }));
  } catch { /* quota */ }
}

function syncRepeatUi() {
  const btn = document.getElementById("btn-repeat");
  const icAll = document.getElementById("icon-repeat");
  const icOne = document.getElementById("icon-repeat-one");
  if (!btn || !icAll || !icOne) return;
  btn.classList.toggle("active", state.repeat !== "off");
  icAll.classList.toggle("hidden", state.repeat === "one");
  icOne.classList.toggle("hidden", state.repeat !== "one");
  btn.title = state.repeat === "one"
    ? t("player.repeat_one")
    : state.repeat === "all"
      ? t("player.repeat_all")
      : t("player.repeat_off");
}

function cycleRepeat() {
  state.repeat = state.repeat === "off" ? "all" : state.repeat === "all" ? "one" : "off";
  syncRepeatUi();
  saveSession();
  toast(state.repeat === "one" ? t("player.repeat_one") : state.repeat === "all" ? t("player.repeat_all") : t("player.repeat_off"));
}

function restoreSession() {
  try {
    const raw = localStorage.getItem("ainsuca.session");
    if (!raw) return;
    const s = JSON.parse(raw);
    state.shuffle = Boolean(s.shuffle);
    state.repeat = s.repeat === "all" || s.repeat === "one" ? s.repeat : "off";
    document.getElementById("btn-shuffle")?.classList.toggle("active", state.shuffle);
    syncRepeatUi();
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
  const acc = ACCENTS[state.accentKey] || ACCENTS.amber;
  document.documentElement.dataset.theme = state.themePreset;
  document.documentElement.dataset.cardStyle = state.cardStyle;
  document.documentElement.dataset.radius = state.radiusPreset;
  document.documentElement.style.setProperty("--accent", acc.hex);
  document.documentElement.style.setProperty("--accent-light", acc.light);
  document.documentElement.style.setProperty("--accent-soft", acc.soft);
  document.documentElement.style.setProperty("--backdrop-darkness", String(state.darkness));
  document.documentElement.style.setProperty("--halo-intensity", String(state.haloIntensity));
  updateAmbientBg();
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
  const isLive = Boolean(state.now?.isLive);
  const tCur = document.getElementById("time-cur");
  const tDur = document.getElementById("time-dur");
  tCur.textContent = isLive ? "LIVE" : fmtTime(cur);
  tCur.classList.toggle("live", isLive);
  tDur.textContent = isLive ? "∞" : fmtTime(dur);

  const ratio = !isLive && dur > 0 ? Math.max(0, Math.min(1, cur / dur)) : 0;
  const pct = (ratio * 100).toFixed(2) + "%";
  const fill = document.getElementById("moodbar-fill");
  const cursor = document.getElementById("moodbar-cursor");
  const live = document.getElementById("moodbar-live");
  if (fill) {
    fill.classList.toggle("hidden", isLive);
    fill.style.width = pct;
  }
  if (cursor) {
    cursor.classList.toggle("hidden", isLive);
    cursor.style.left = pct;
  }
  if (live) live.classList.toggle("hidden", !isLive);
  if (!isLive && dur > 0) {
    document.getElementById("seek-slider").value = String(Math.round(ratio * 1000));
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
    state.streamStatus = "";
    state.streamError = "";
    syncPlayIcon(true);
    syncProgressUi(ev.currentTime || 0, ev.duration || 0);
    updateMiniPlayer();
  } else if (ev.state === "buffering") {
    state.streamStatus = ev.error || t("stream.buffering");
    syncPlayIcon(true);
    updateMiniPlayer();
  } else if (ev.state === "paused") {
    state.streamStatus = "";
    syncPlayIcon(false);
    syncProgressUi(ev.currentTime || 0, ev.duration || 0);
    updateMiniPlayer();
    saveSession();
  } else if (ev.state === "ended") {
    state.streamStatus = "";
    syncPlayIcon(false);
    state.nativeLoaded = false;
    if (!state.now?.isLive) handleTrackEnded();
  } else if (ev.state === "error") {
    state.streamStatus = "error";
    state.streamError = ev.error || "No se pudo reproducir el audio";
    logDebug("ERROR", state.streamError);
    syncPlayIcon(false);
    state.nativeLoaded = false;
    updateMiniPlayer();
    toast(state.streamError);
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

const _nativeReqs = new Map();
let _nativeReqSeq = 1;
function callNativeCatalog(fn) {
  return new Promise((resolve, reject) => {
    const id = _nativeReqSeq++;
    const timer = setTimeout(() => {
      _nativeReqs.delete(id);
      reject(new Error("Tiempo de espera agotado"));
    }, 20000);
    _nativeReqs.set(id, { resolve, reject, timer });
    fn(id);
  });
}
function settleNativeReq(wrap) {
  const entry = _nativeReqs.get(wrap?.reqId);
  if (!entry) return;
  clearTimeout(entry.timer);
  _nativeReqs.delete(wrap.reqId);
  if (wrap.error) entry.reject(new Error(wrap.error));
  else entry.resolve(wrap.data || []);
}
window.onAinsucaNativeCatalog = settleNativeReq;
window.onAinsucaNativeAlbum = settleNativeReq;

window.ainsucaNavigate = (page) => navigate(page);
window.ainsucaOpenStreamSource = (src) => {
  if (["explore", "musicmp3", "soundcloud", "audius", "hearthis", "archive"].includes(src)) {
    state.streamSource = src;
    state.remoteAlbum = null;
    state.exploreArtist = null;
    state.exploreAlbum = null;
    state.explorePlaylist = null;
    navigate("streaming");
    if (src === "explore") loadExplore(state.exploreQuery || "");
    else loadStreaming();
  }
};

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

function logDebug(level, msg) {
  const line = `[${new Date().toISOString().slice(11, 23)}] [${level}] ${msg}`;
  state.debugEvents.push(line);
  if (state.debugEvents.length > 40) state.debugEvents.shift();
}

async function playItem(item, startAtSec = 0) {
  if (!item) return;
  if (item.needsResolve && !item.url) {
    const local = findLocalMatch(item.artist, item.title);
    if (local) {
      item = local;
    } else {
      state.now = { ...item };
      state.streamStatus = t("stream.resolving");
      state.streamError = "";
      updateMiniPlayer();
      toast(t("stream.resolving"));
      try {
        const hit = await resolveStreamCandidate(item);
        if (!hit) {
          state.streamStatus = "error";
          state.streamError = `Sin fuente completa para «${item.title}»`;
          logDebug("ERROR", state.streamError);
          updateMiniPlayer();
          toast(state.streamError);
          return;
        }
        if (hit.isPreview) {
          toast(`${t("stream.preview_warn")}: ${item.title}`);
        }
        item = { ...item, ...hit, needsResolve: false };
        if (state.queueIdx >= 0 && state.queue[state.queueIdx]) {
          state.queue[state.queueIdx] = item;
        }
      } catch (e) {
        state.streamStatus = "error";
        state.streamError = e.message || "Error resolviendo audio";
        logDebug("ERROR", state.streamError);
        updateMiniPlayer();
        toast(state.streamError);
        return;
      }
    }
  }
  state.streamStatus = item.isLocal ? "" : t("stream.buffering");
  state.streamError = "";
  state.now = item;
  state.pendingSeekSec = 0;
  state.curSec = startAtSec > 0 ? startAtSec : 0;
  state.durSec = item.duration || 0;
  if (hasNativeAudio()) {
    state.nativeLoaded = true;
    window.AinsucaAndroid.setEqGains(JSON.stringify(state.eqGains));
    if (typeof window.AinsucaAndroid.setCurrentArtwork === "function") {
      const artUrl = (item.cover && /^https?:\/\//i.test(item.cover)) ? item.cover : "";
      window.AinsucaAndroid.setCurrentArtwork(artUrl);
    }
    if (item.scTranscoding && typeof window.AinsucaAndroid.playSoundCloud === "function") {
      window.AinsucaAndroid.playSoundCloud(
        item.scTranscoding,
        item.title || "Audio",
        item.artist || "",
        item.album || ""
      );
    } else if ((item.referer || item.userAgent) && typeof window.AinsucaAndroid.playMediaWithHeaders === "function") {
      window.AinsucaAndroid.playMediaWithHeaders(
        item.docUri || item.url,
        item.title || "Ainsuca",
        item.artist || "",
        item.album || "",
        Boolean(item.isLive),
        startAtSec > 0 ? startAtSec : 0,
        item.referer || "",
        item.userAgent || ""
      );
    } else {
      window.AinsucaAndroid.playMedia(
        item.docUri || item.url,
        item.title || "Ainsuca",
        item.artist || "",
        item.album || "",
        Boolean(item.isLive),
        startAtSec > 0 ? startAtSec : 0
      );
    }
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
  syncProgressUi(state.curSec, state.now?.isLive ? 0 : (state.durSec || 0));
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
  const badgeEl = document.getElementById("mini-badge");
  const cov = document.getElementById("mini-cover");
  if (!state.now) {
    titleEl.textContent = "Ainsuca listo";
    artistEl.textContent = "Biblioteca local · Stream · Radio";
    if (badgeEl) badgeEl.classList.add("hidden");
    cov.style.backgroundImage = "";
    cov.textContent = "A";
    return;
  }
  titleEl.textContent = state.now.title;
  artistEl.textContent = state.now.isLive ? `EN VIVO · ${state.now.artist}` : state.now.artist;
  if (badgeEl) {
    if (state.streamStatus === "error") {
      badgeEl.textContent = "ERROR";
      badgeEl.className = "mini-badge live";
    } else if (state.streamStatus) {
      badgeEl.textContent = state.streamStatus;
      badgeEl.className = "mini-badge remote";
    } else if (state.now.isPreview) {
      badgeEl.textContent = "PREVIEW 30s";
      badgeEl.className = "mini-badge live";
    } else {
      const label = state.now.isLive ? "EN VIVO" : state.now.isLocal ? "LOCAL" : (state.now.source || "STREAM").toUpperCase();
      badgeEl.textContent = label;
      badgeEl.className = `mini-badge ${state.now.isLive ? "live" : state.now.isLocal ? "" : "remote"}`;
    }
  }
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
  if (!bg) return;
  if (state.backdropEnabled && state.now?.art) {
    bg.style.backgroundImage = `url("${state.now.art}")`;
    bg.classList.add("has-art");
  } else {
    bg.style.backgroundImage = "";
    bg.classList.remove("has-art");
  }
}

function handleTrackEnded() {
  if (!state.now || state.now.isLive) return;
  if (state.repeat === "one") {
    playItem(state.now, 0);
    return;
  }
  if (state.queue.length === 0) return;
  if (state.shuffle) {
    nextTrack();
    return;
  }
  if (state.queueIdx + 1 < state.queue.length || state.repeat === "all") {
    nextTrack();
  }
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
  if (state.shuffle) {
    const candidates = state.partyMode
      ? state.queue.map((_, i) => i)
      : state.queue.map((t, i) => (!isDisliked(state.tasteData, t) ? i : -1)).filter((i) => i >= 0);
    const pool = candidates.length ? candidates : state.queue.map((_, i) => i);
    state.queueIdx = pool[Math.floor(Math.random() * pool.length)];
    playItem(state.queue[state.queueIdx]);
    return;
  }
  let idx = state.queueIdx;
  for (let step = 0; step < state.queue.length; step++) {
    idx = (idx + 1) % state.queue.length;
    if (state.partyMode || !isDisliked(state.tasteData, state.queue[idx])) {
      state.queueIdx = idx;
      playItem(state.queue[state.queueIdx]);
      return;
    }
  }
  state.queueIdx = (state.queueIdx + 1) % state.queue.length;
  playItem(state.queue[state.queueIdx]);
}

function findLocalMatch(artist, title) {
  const na = normKey(artist);
  const nt = normKey(title);
  if (!na || !nt) return null;
  return state.localTracks.find((t) => normKey(t.artist) === na && normKey(t.title) === nt) || null;
}

function rxToMetaItem(rx) {
  return {
    title: rx.title || "",
    artist: rx.artist || "",
    album: rx.album || "",
    art: rx.artwork_url || "",
    url: rx.stream_url || "",
    source: rx.source || "stream",
    duration: Math.round((rx.duration_ms || 0) / 1000),
    isLocal: rx.source === "local",
    isLive: rx.source === "radio",
  };
}

const VERSION_WORDS = new Set([
  "live", "remastered", "remaster", "version", "edit", "radio", "mix", "mono", "stereo",
  "deluxe", "bonus", "demo", "acoustic", "instrumental", "session", "sessions", "original",
  "album", "single", "explicit", "clean", "hd", "hq", "official", "audio", "video",
  "lyric", "lyrics", "feat", "ft",
]);

function stripParens(s) {
  return String(s || "").replace(/\([^)]*\)|\[[^\]]*\]|\{[^}]*\}/g, " ");
}

function coreTitleKey(s) {
  const n = normKey(stripParens(s));
  const toks = n.split(/\s+/).filter(Boolean);
  const kept = toks.filter((w) => !VERSION_WORDS.has(w) && !/^\d{4}$/.test(w));
  return (kept.length ? kept : toks).join(" ");
}

function wordBoundedContains(hay, needle) {
  if (!hay || !needle) return false;
  return ` ${hay} `.includes(` ${needle} `);
}

function matchesArtistTitleStrict(meta, candTitle, candArtist, allowArtistInTitle = false) {
  const qa = normKey(meta.artist || "");
  const qtRaw = normKey(meta.title || "");
  const qtCore = coreTitleKey(meta.title || "");
  const ctRaw = normKey(candTitle || "");
  const ca = normKey(candArtist || "");

  for (const bad of ["cover", "tribute", "karaoke", "parody", "ringtone", "lullaby"]) {
    if (wordBoundedContains(ctRaw, bad) && !wordBoundedContains(qtRaw, bad)) return false;
  }

  let artistInTitle = false;
  if (qa) {
    const artistOk = ca === qa || (qa.length >= 3 && wordBoundedContains(ca, qa)) || (ca.length >= 3 && wordBoundedContains(qa, ca));
    if (!artistOk) {
      if (allowArtistInTitle && ctRaw.startsWith(`${qa} `)) {
        artistInTitle = true;
      } else {
        return false;
      }
    }
  }

  if (!qtCore) return true;
  const head = String(candTitle || "").split(/\s+[-—–|]\s+/)[0] || candTitle || "";
  const tail = String(candTitle || "").split(/\s+[-—–]\s+/).slice(1).join(" ");
  const cands = [ctRaw, coreTitleKey(candTitle || ""), coreTitleKey(head)];
  if (artistInTitle && tail) cands.push(coreTitleKey(tail));
  if (artistInTitle && ctRaw.startsWith(`${qa} `)) cands.push(coreTitleKey(ctRaw.slice(qa.length).trim()));

  return cands.some((c) => {
    if (!c) return false;
    if (c === qtRaw || c === qtCore) return true;
    if (qtCore.length >= 4 && (wordBoundedContains(c, qtCore) || wordBoundedContains(qtCore, c))) {
      const qLen = qtCore.split(/\s+/).filter(Boolean).length;
      const cLen = c.split(/\s+/).filter(Boolean).length;
      return Math.min(qLen, cLen) * 100 >= Math.max(qLen, cLen, 1) * 55;
    }
    return false;
  });
}

async function resolveStreamCandidate(meta) {
  if (meta.url && !meta.url.startsWith("blob:") && (meta.url.startsWith("http://") || meta.url.startsWith("https://"))) {
    return meta;
  }
  const cleanArtist = (meta.artist || "").trim();
  const cleanTitle = (meta.title || "").trim();
  const shortTitle = cleanTitle.split(/[(\[]/)[0].trim() || cleanTitle;
  const q = `${cleanArtist} ${cleanTitle}`.trim();
  if (!q) return null;
  const na = normKey(cleanArtist);

  let previewFallback = null;
  if (hasNativeSources()) {
    const queries = [q];
    if (shortTitle !== cleanTitle) queries.push(`${cleanArtist} ${shortTitle}`.trim());
    if (shortTitle && !queries.includes(shortTitle)) queries.push(shortTitle);
    const albumCands = [];
    for (const mq of queries) {
      try {
        const m3 = await callNativeCatalog((id) =>
          window.AinsucaAndroid.fetchMusicMp3Catalog(id, "", mq, 100)
        );
        const arr = Array.isArray(m3) ? m3 : [];
        const trackHit = arr.find((x) =>
          x.kind === "track" && x.url && matchesArtistTitleStrict(meta, x.title, x.artist, false)
        );
        if (trackHit) {
          logDebug("INFO", `MusicMP3 match verificado para '${mq}'`);
          return { ...trackHit, art: trackHit.art || meta.art || "", album: meta.album || trackHit.album || "Singles", duration: trackHit.duration || meta.duration || 0 };
        }
        for (const a of arr) {
          if (a.kind === "album" && a.id && albumCands.length < 2) {
            const aa = normKey(a.artist);
            if (!na || aa === na || (na.length >= 3 && wordBoundedContains(aa, na)) || (aa.length >= 3 && wordBoundedContains(na, aa))) {
              albumCands.push(a);
            }
          }
        }
      } catch (e) {
        logDebug("WARN", `MusicMP3 '${mq}': ${e.message}`);
        break;
      }
    }
    for (const albumHit of albumCands) {
      try {
        const tracks = await callNativeCatalog((id) =>
          window.AinsucaAndroid.fetchMusicMp3Album(id, albumHit.id, albumHit.artist || "", albumHit.title || "", albumHit.art || "")
        );
        const chosen = (Array.isArray(tracks) ? tracks : []).find((x) =>
          x.url && matchesArtistTitleStrict(meta, x.title, x.artist || albumHit.artist || "", false)
        );
        if (chosen?.url) {
          logDebug("INFO", `MusicMP3 match en álbum '${albumHit.title}'`);
          return { ...chosen, art: chosen.art || meta.art || "", album: meta.album || chosen.album || "Singles", duration: chosen.duration || meta.duration || 0 };
        }
      } catch (e) {
        logDebug("WARN", `MusicMP3 álbum '${albumHit.title}': ${e.message}`);
      }
    }
    try {
      const sc = await callNativeCatalog((id) =>
        window.AinsucaAndroid.fetchSoundCloudCatalog(id, q, 8)
      );
      for (const scHit of (Array.isArray(sc) ? sc : [])) {
        if (!scHit.url || !matchesArtistTitleStrict(meta, scHit.title, scHit.artist, true)) continue;
        const isPrev = String(scHit.url).includes("/preview/") || (Number(scHit.duration || 0) > 0 && Number(scHit.duration || 0) <= 35);
        if (isPrev) {
          if (!previewFallback) previewFallback = { ...scHit, isPreview: true, art: scHit.art || meta.art || "", album: meta.album || "Singles" };
        } else {
          logDebug("INFO", `Audio comunitario completo verificado para '${q}'`);
          return { ...scHit, art: scHit.art || meta.art || "", album: meta.album || "Singles", duration: scHit.duration || meta.duration || 0 };
        }
      }
    } catch (e) {
      logDebug("WARN", `API comunitaria: ${e.message}`);
    }
  }
  const aud = await (await fetch(`https://discoveryprovider.audius.co/v1/tracks/search?query=${encodeURIComponent(q)}&app_name=ainsuca`)).json();
  const aHit = (aud.data || []).find((x) =>
    x?.id &&
    matchesArtistTitleStrict(meta, x.title, x.user?.name || "", true) &&
    !(Number(meta.duration || 0) > 60 && Number(x.duration || 0) > 0 && Number(x.duration || 0) <= 35)
  );
  if (aHit?.id) {
    return {
      title: aHit.title || meta.title,
      artist: aHit.user?.name || meta.artist,
      album: meta.album || aHit.genre || "Audius",
      source: "Audius",
      art: aHit.artwork?.["480x480"] || meta.art || "",
      url: `https://discoveryprovider.audius.co/v1/tracks/${aHit.id}/stream?app_name=ainsuca`,
      duration: aHit.duration || meta.duration || 0,
      kind: "track",
      isLive: false,
    };
  }
  const ht = await (await fetch(`https://api-v2.hearthis.at/search/?t=${encodeURIComponent(q)}&count=6`)).json();
  const hHit = (Array.isArray(ht) ? ht : []).find((x) =>
    x.stream_url &&
    matchesArtistTitleStrict(meta, x.title, x.user?.username || "", true) &&
    !(Number(meta.duration || 0) > 60 && Number(x.duration || 0) > 0 && Number(x.duration || 0) <= 35)
  );
  if (hHit) {
    return {
      title: hHit.title || meta.title,
      artist: hHit.user?.username || meta.artist,
      album: meta.album || hHit.genre || "HearThis",
      source: "HearThis",
      art: hHit.artwork_url || meta.art || "",
      url: hHit.stream_url,
      duration: Number(hHit.duration || meta.duration || 0),
      kind: "track",
      isLive: false,
    };
  }
  if (previewFallback) {
    logDebug("WARN", `Usando vista previa ~30s para '${q}'`);
    return previewFallback;
  }
  return null;
}

async function resolveAndDownloadMeta(meta) {
  toast(`Buscando fuente descargable para «${meta.title}»…`);
  try {
    const resolved = await resolveStreamCandidate(meta);
    if (!resolved) {
      toast(`No se encontró enlace descargable para «${meta.title}»`);
      return false;
    }
    enqueueDownload(resolved, true);
    return true;
  } catch (e) {
    toast(`Error resolviendo descarga: ${e.message}`);
    return false;
  }
}

async function resolveAndDownloadCatalogList(label, items) {
  if (!items.length) return;
  toast(`Resolviendo ${items.length} canciones de «${label}» para descargar…`);
  let ok = 0;
  for (const meta of items) {
    try {
      const r = await resolveStreamCandidate(meta);
      if (r?.url) {
        enqueueDownload(r, true);
        ok++;
      }
    } catch { /* skip missing */ }
  }
  toast(ok ? `En cola: ${ok}/${items.length} canciones de «${label}»` : `Sin fuentes descargables para «${label}»`);
  if (state.page === "queue") renderQueue();
}

async function resolveAndPlayMetaList(list, index) {
  if (!list.length) return;
  const q = list.map((m) => ({
    title: m.title || "",
    artist: m.artist || "",
    album: m.album || "",
    art: m.art || "",
    duration: m.duration || 0,
    source: "Explorar",
    needsResolve: true,
    isLocal: false,
    isLive: false,
  }));
  state.queue = q;
  state.queueIdx = Math.min(Math.max(0, index), q.length - 1);
  playItem(state.queue[state.queueIdx]);
}

async function resolveAndPlayMeta(meta) {
  return resolveAndPlayMetaList([meta], 0);
}

function toggleNowReaction(mode) {
  if (!state.now) return;
  const entry = toggleReaction(state.tasteData, state.now, mode);
  if (mode === "fav") toast(entry?.is_favorite ? "Añadida a Favoritas" : "Quitada de Favoritas");
  else if (mode === "like") toast(entry?.vote > 0 ? "Me gusta guardado" : "Reacción eliminada");
  else if (mode === "dislike") {
    toast(entry?.vote < 0 ? "Marcada como No me gusta (disponible para Modo fiesta)" : "Quitada de No me gusta");
    if (entry?.vote < 0 && state.skipOnDislike && !state.partyMode && !state.now.isLive && state.queue.length > 1) {
      nextTrack();
      return;
    }
  }
  renderNow();
  if (state.page === "queue") renderQueue();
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
  if (page === "streaming") {
    if (state.streamSource === "explore") {
      if (!state.exploreData) loadExplore(state.exploreQuery || "");
      else renderExplore();
    } else if (!state.streamItems.length) {
      loadStreaming();
    }
  }
  if (page === "local") renderLocal();
  if (page === "now") renderNow();
  if (page === "queue") renderQueue();
  if (page === "eq") renderEq();
  if (page === "settings") renderSettings();
}

// --- Radio Browser + SomaFM ---
async function loadRadio(query = "") {
  const el = document.getElementById("view-radio");
  el.innerHTML = radioHeaderHtml() + `<div class="empty">${esc(t("radio.tuning"))}</div>`;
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
    el.innerHTML = radioHeaderHtml() + `<div class="error-txt">${esc(t("radio.error", { msg: e.message }))}</div>`;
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
      <div><h1>${esc(t("radio.title"))}</h1><div class="subtitle">Radio Browser API & SomaFM</div></div>
    </div>
    <div class="pills">${cats.map(([k, l]) => `<button class="pill-btn ${state.radioCat === k ? "active" : ""}" data-rcat="${k}" title="${esc(t("tip.radio_cat"))}">${l}</button>`).join("")}</div>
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
    el.innerHTML = radioHeaderHtml() + `<div class="empty">${esc(t("radio.empty"))}</div>`;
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

// --- Streaming (MusicMP3 ★ + SoundCloud en APK nativo; Audius / HearThis / Archive.org en todas) ---
async function loadStreaming(query = "") {
  state.remoteAlbum = null;
  state.streamQuery = (query || "").trim();
  state.selectedStreamIds.clear();
  const el = document.getElementById("view-streaming");
  el.innerHTML = streamHeaderHtml() + `<div class="empty">Cargando catálogo de streaming…</div>`;
  bindStreamFilters();
  try {
    let items = [];
    if (state.streamSource === "musicmp3") {
      if (!hasNativeSources()) {
        throw new Error("MusicMP3 requiere cabeceras HTTP bloqueadas por navegadores. Úsala en Ainsuca Android APK o Ainsuca Linux.");
      }
      items = await callNativeCatalog((id) =>
        window.AinsucaAndroid.fetchMusicMp3Catalog(id, state.musicMp3Cat || "", state.streamQuery || "", 140)
      );
    } else if (state.streamSource === "soundcloud") {
      if (!hasNativeSources()) {
        throw new Error("Audio comunitario requiere la APK Android o Ainsuca Linux (bloqueado por CORS en navegador).");
      }
      items = await callNativeCatalog((id) =>
        window.AinsucaAndroid.fetchSoundCloudCatalog(id, query || "", 24)
      );
    } else if (state.streamSource === "audius") {
      const host = "https://discoveryprovider.audius.co";
      const url = query
        ? `${host}/v1/tracks/search?query=${encodeURIComponent(query)}&app_name=ainsuca`
        : `${host}/v1/tracks/trending?limit=30&app_name=ainsuca`;
      const j = await (await fetch(url)).json();
      items = (j.data || []).map((t) => ({
        title: t.title,
        artist: t.user?.name || "Audius",
        album: t.genre || "Audius",
        source: "Audius",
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
        source: "HearThis",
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
        source: "Archive.org",
        title: d.title || d.identifier,
        artist: Array.isArray(d.creator) ? d.creator[0] : (d.creator || "Archive.org"),
        album: "Archive.org",
        art: `https://archive.org/services/img/${encodeURIComponent(d.identifier)}`,
        kind: "album",
        isLive: false,
      }));
    }
    state.streamItems = Array.isArray(items) ? items : [];
    renderStreaming();
  } catch (e) {
    el.innerHTML = streamHeaderHtml() + `<div class="error-txt">Error cargando streaming: ${esc(e.message)}</div>`;
    bindStreamFilters();
  }
}

async function openRemoteAlbum(album) {
  const el = document.getElementById("view-streaming");
  el.innerHTML = `<div class="empty">Cargando canciones de «${esc(album.title)}»…</div>`;
  try {
    let tracks = [];
    if (album.source === "MusicMP3" && hasNativeSources()) {
      tracks = await callNativeCatalog((id) =>
        window.AinsucaAndroid.fetchMusicMp3Album(id, album.id, album.artist || "", album.title || "", album.art || "")
      );
    } else {
      const j = await (await fetch(`https://archive.org/metadata/${encodeURIComponent(album.id)}`)).json();
      tracks = (j.files || [])
        .filter((f) => /\.(mp3|ogg|flac|m4a|opus)$/i.test(f.name || ""))
        .slice(0, 60)
        .map((f) => ({
          title: f.title || f.name.replace(/\.[^.]+$/, ""),
          artist: f.artist || album.artist,
          album: album.title,
          source: "Archive.org",
          art: album.art,
          url: `https://archive.org/download/${encodeURIComponent(album.id)}/${encodeURIComponent(f.name)}`,
          kind: "track",
          isLive: false,
        }));
    }
    state.remoteAlbum = { album, tracks: Array.isArray(tracks) ? tracks : [] };
    renderStreaming();
  } catch (e) {
    toast(`Error abriendo álbum: ${e.message}`);
    renderStreaming();
  }
}

function classifyStreamItem(it) {
  if (!it || it.kind === "track") return "track";
  if (it.releaseType) return it.releaseType;
  const m = String(it.album || "").toLowerCase();
  const t = String(it.title || "").toLowerCase();
  const id = String(it.id || "").toLowerCase();
  if (m.includes("sencillo") || m.includes("single") || m.includes(" ep") || id.includes("-single.html") || id.includes("-ep.html") || t.endsWith(" ep") || t.includes("(ep)")) return "single";
  if (m.includes("compilaci") || t.includes("greatest hits") || t.includes("best of") || t.includes("the singles")) return "compilation";
  if (m.includes("en vivo") || t.includes(": live") || t.includes("(live") || t.endsWith(" live")) return "live";
  if (m.includes("remix") || t.includes("remix")) return "remix";
  return "album";
}
function itemYear(it) {
  const src = `${it?.year || ""} ${it?.album || ""} ${it?.title || ""}`;
  const m = src.match(/\b(19\d{2}|20\d{2})\b/);
  return m ? Number(m[1]) : 0;
}
function releaseLabel(type) {
  if (type === "single") return "SENCILLO / EP";
  if (type === "compilation") return "COMPILACIÓN";
  if (type === "live") return "EN VIVO";
  if (type === "remix") return "REMIX";
  if (type === "track") return "CANCIÓN";
  return "ÁLBUM";
}
function sectionHeading(type) {
  if (type === "single") return "Sencillos / EP";
  if (type === "compilation") return "Compilaciones";
  if (type === "live") return "En vivo";
  if (type === "remix") return "Remixes";
  if (type === "track") return "Canciones";
  return "Álbumes de estudio";
}
async function resolveAlbumTracks(album) {
  if (album.source === "MusicMP3" && hasNativeSources()) {
    const tr = await callNativeCatalog((id) =>
      window.AinsucaAndroid.fetchMusicMp3Album(id, album.id, album.artist || "", album.title || "", album.art || "")
    );
    return Array.isArray(tr) ? tr : [];
  }
  if (album.source === "Archive.org") {
    const j = await (await fetch(`https://archive.org/metadata/${encodeURIComponent(album.id)}`)).json();
    return (j.files || [])
      .filter((f) => /\.(mp3|ogg|flac|m4a|opus)$/i.test(f.name || ""))
      .slice(0, 60)
      .map((f) => ({
        title: f.title || f.name.replace(/\.[^.]+$/, ""),
        artist: f.artist || album.artist,
        album: album.title,
        source: "Archive.org",
        art: album.art,
        url: `https://archive.org/download/${encodeURIComponent(album.id)}/${encodeURIComponent(f.name)}`,
        kind: "track",
        isLive: false,
      }));
  }
  return [];
}
async function enqueueBatchDownload(items, organizeInLibrary = true) {
  const tracks = [];
  const albums = [];
  for (const it of items) {
    if (!it) continue;
    if (it.kind === "album") albums.push(it);
    else if (it.url) tracks.push(it);
  }
  for (const t of tracks) enqueueDownload(t, organizeInLibrary);
  if (!albums.length) return;
  toast(`Resolviendo ${albums.length} álbum(es) para descargar en lote…`);
  let added = 0;
  for (const alb of albums) {
    try {
      const trs = await resolveAlbumTracks(alb);
      for (const t of trs) {
        if (t?.url) {
          enqueueDownload(t, organizeInLibrary);
          added++;
        }
      }
    } catch { /* skip broken album */ }
  }
  if (added) toast(`En cola ${added} canciones de ${albums.length} álbum(es)`);
  if (state.page === "queue") renderQueue();
}

function streamHeaderHtml() {
  const srcs = hasNativeSources()
    ? [["explore", "Explorar", true], ["musicmp3", "MusicMP3", false], ["soundcloud", "Comunidad", false], ["audius", "Audius", false], ["hearthis", "HearThis", false], ["archive", "Archive.org", false]]
    : [["audius", "Audius", false], ["hearthis", "HearThis", false], ["archive", "Archive.org", false]];
  const subtitle = hasNativeSources()
    ? "Explorar · MusicMP3 · Comunidad · Audius · HearThis · Archive"
    : "Audius · HearThis.at · Archive.org (Explorar y MusicMP3 activos en APK Android / Linux)";
  const subCats = state.streamSource === "musicmp3"
    ? `<div class="pills">
        <button class="pill-btn tonal ${!state.musicMp3Cat ? "accent" : ""}" data-m3cat="">Sin filtro</button>
        ${MUSICMP3_CATS.map(([k, l]) =>
          `<button class="pill-btn tonal ${state.musicMp3Cat === k ? "accent" : ""}" data-m3cat="${k}">${l}</button>`
        ).join("")}
      </div>`
    : "";
  const dlShortcut = state.downloads.length
    ? `<button class="pill-btn tonal" id="btn-open-dlq">${dlQueueLabel()}</button>`
    : "";
  return `
    <div class="view-header">
      <div><h1>Streaming</h1><div class="subtitle">${subtitle}${state.streamQuery ? ` · Búsqueda global: «${esc(state.streamQuery)}»` : ""}</div></div>
      <div style="display:flex;gap:6px;flex-wrap:wrap">
        ${dlShortcut}
        <button class="pill-btn tonal" id="btn-reload-stream">Recargar</button>
      </div>
    </div>
    <div class="pills">${srcs.map(([k, l, star]) =>
      `<button class="pill-btn ${star ? "star" : ""} ${state.streamSource === k ? "active" : ""}" data-ssrc="${k}">${l}</button>`
    ).join("")}</div>
    ${subCats}
  `;
}
function bindStreamFilters() {
  document.querySelectorAll("[data-ssrc]").forEach((b) =>
    b.addEventListener("click", () => {
      state.streamSource = b.dataset.ssrc;
      state.remoteAlbum = null;
      state.exploreArtist = null;
      state.exploreAlbum = null;
      state.explorePlaylist = null;
      state.streamSelectMode = false;
      state.selectedStreamIds.clear();
      if (state.streamSource === "explore") loadExplore(state.exploreQuery || "");
      else loadStreaming();
    })
  );
  document.querySelectorAll("[data-m3cat]").forEach((b) =>
    b.addEventListener("click", () => {
      const next = b.dataset.m3cat;
      state.musicMp3Cat = (next && state.musicMp3Cat === next) ? "" : next;
      state.streamQuery = "";
      loadStreaming();
    })
  );
  document.getElementById("btn-open-dlq")?.addEventListener("click", () => navigate("queue"));
  document.getElementById("btn-reload-stream")?.addEventListener("click", () => {
    if (state.streamSource === "explore") loadExplore(state.exploreQuery || "");
    else loadStreaming(state.streamQuery);
  });
}

async function deezerGet(pathAndQuery) {
  if (!hasAndroidBridge() || typeof window.AinsucaAndroid.fetchDeezerJson !== "function") {
    throw new Error("Explorar catálogo global requiere la APK Android o Ainsuca Linux.");
  }
  const data = await callNativeCatalog((id) => window.AinsucaAndroid.fetchDeezerJson(id, pathAndQuery));
  if (data && data.error) throw new Error(data.error.message || "Error de catálogo");
  return data || {};
}

function computeExploreSeeds() {
  if (!state.localTracks.length && !state.tasteData.reactions.length) {
    return { seeds: [], dislikedArtists: new Set(), dislikedTracks: new Set() };
  }
  const scores = new Map();
  const dislikedTracks = new Set();
  for (const r of state.tasteData.reactions) {
    const ak = normKey(r.artist);
    const tk = normKey(r.title);
    if (r.vote < 0 && !state.partyMode) {
      dislikedTracks.add(`${ak}::${tk}`);
      if (ak) scores.set(ak, { s: (scores.get(ak)?.s || 0) - 5, name: r.artist });
    } else if (ak) {
      const w = r.is_favorite ? 8 : r.vote > 0 ? 4 : 0;
      scores.set(ak, { s: (scores.get(ak)?.s || 0) + w, name: r.artist });
    }
  }
  for (const t of state.localTracks) {
    const ak = normKey(t.artist);
    if (!ak || ak === "various artists" || ak === "artista desconocido" || ak === "desconocido") continue;
    scores.set(ak, { s: (scores.get(ak)?.s || 0) + 1, name: t.artist });
  }
  const dislikedArtists = new Set();
  const positives = [];
  for (const [k, v] of scores.entries()) {
    if (v.s < -1) dislikedArtists.add(k);
    else if (v.s > 0) positives.push(v);
  }
  positives.sort((a, b) => b.s - a.s);
  return { seeds: positives.slice(0, 4).map((x) => x.name), dislikedArtists, dislikedTracks };
}

async function loadExplore(query = "") {
  state.exploreQuery = query.trim();
  state.exploreArtist = null;
  state.exploreAlbum = null;
  state.explorePlaylist = null;
  state.exploreSeeds = [];
  const el = document.getElementById("view-streaming");
  el.innerHTML = streamHeaderHtml() + `<div class="empty">${state.exploreQuery ? `Buscando «${esc(state.exploreQuery)}» en catálogo…` : "Cargando listas y recomendaciones…"}</div>`;
  bindStreamFilters();
  try {
    if (!state.exploreQuery) {
      const { seeds, dislikedArtists, dislikedTracks } = computeExploreSeeds();
      const tracks = [];
      const albums = [];
      const artists = [];
      const playlists = [];
      const seenT = new Set(), seenAl = new Set(), seenAr = new Set(), seenP = new Set();
      const usedSeeds = [];
      const isBadTr = (t) => dislikedTracks.has(`${normKey(t.artist?.name)}::${normKey(t.title)}`);

      const [seedBatches, chartRes] = await Promise.all([
        Promise.all(
          seeds.map(async (seed) => {
            try {
              const sr = await deezerGet(`/search/artist?q=${encodeURIComponent(seed)}&limit=1`);
              const a = sr.data?.[0];
              if (!a?.id) return null;
              const [rel, albs, top, pls] = await Promise.all([
                deezerGet(`/artist/${a.id}/related?limit=6`).catch(() => ({})),
                deezerGet(`/artist/${a.id}/albums?limit=6`).catch(() => ({})),
                deezerGet(`/artist/${a.id}/top?limit=6`).catch(() => ({})),
                deezerGet(`/search/playlist?q=${encodeURIComponent(seed)}&limit=3`).catch(() => ({})),
              ]);
              return { artist: a, rel: rel.data || [], albs: albs.data || [], top: top.data || [], pls: pls.data || [] };
            } catch {
              return null;
            }
          })
        ),
        deezerGet("/chart/0?limit=12").catch(() => ({})),
      ]);

      for (const batch of seedBatches) {
        if (!batch) continue;
        const a = batch.artist;
        usedSeeds.push(a.name);
        for (const r of batch.rel) if (!dislikedArtists.has(normKey(r.name)) && !seenAr.has(r.id)) { seenAr.add(r.id); artists.push(r); }
        if (!seenAr.has(a.id)) { seenAr.add(a.id); artists.push(a); }
        for (const al of batch.albs) if (!seenAl.has(al.id)) { seenAl.add(al.id); albums.push({ ...al, artist: al.artist || { name: a.name } }); }
        for (const tr of batch.top) if (!isBadTr(tr) && !seenT.has(tr.id)) { seenT.add(tr.id); tracks.push(tr); }
        for (const pl of batch.pls) if (!seenP.has(pl.id)) { seenP.add(pl.id); playlists.push(pl); }
      }
      albums.sort((x, y) => String(y.release_date || "").localeCompare(String(x.release_date || "")));

      const d = chartRes || {};
      for (const tr of d.tracks?.data || []) if (!isBadTr(tr) && !seenT.has(tr.id)) { seenT.add(tr.id); tracks.push(tr); }
      for (const al of d.albums?.data || []) if (!seenAl.has(al.id)) { seenAl.add(al.id); albums.push(al); }
      for (const ar of d.artists?.data || []) if (!dislikedArtists.has(normKey(ar.name)) && !seenAr.has(ar.id)) { seenAr.add(ar.id); artists.push(ar); }
      for (const pl of d.playlists?.data || []) if (!seenP.has(pl.id)) { seenP.add(pl.id); playlists.push(pl); }

      state.exploreSeeds = usedSeeds;
      state.exploreData = {
        mode: usedSeeds.length ? "personalized" : "charts",
        tracks: tracks.slice(0, 18),
        albums: albums.slice(0, 12),
        artists: artists.slice(0, 12),
        playlists: playlists.slice(0, 12),
      };
    } else {
      const q = encodeURIComponent(state.exploreQuery);
      const [tr, al, ar, pl] = await Promise.all([
        deezerGet(`/search/track?q=${q}&limit=12`),
        deezerGet(`/search/album?q=${q}&limit=8`),
        deezerGet(`/search/artist?q=${q}&limit=8`),
        deezerGet(`/search/playlist?q=${q}&limit=8`),
      ]);
      state.exploreData = {
        mode: "search",
        tracks: tr.data || [],
        albums: al.data || [],
        artists: ar.data || [],
        playlists: pl.data || [],
      };
    }
    renderExplore();
  } catch (e) {
    el.innerHTML = streamHeaderHtml() + `<div class="error-txt">Error en Explorar: ${esc(e.message)}</div>`;
    bindStreamFilters();
  }
}

async function openDeezerArtist(id) {
  const el = document.getElementById("view-streaming");
  el.innerHTML = streamHeaderHtml() + `<div class="empty">Cargando artista…</div>`;
  bindStreamFilters();
  try {
    const [info, top, albums, related] = await Promise.all([
      deezerGet(`/artist/${id}`),
      deezerGet(`/artist/${id}/top?limit=15`),
      deezerGet(`/artist/${id}/albums?limit=16`),
      deezerGet(`/artist/${id}/related?limit=10`),
    ]);
    state.exploreArtist = { info, top: top.data || [], albums: albums.data || [], related: related.data || [] };
    state.exploreAlbum = null;
    state.explorePlaylist = null;
    renderExplore();
  } catch (e) {
    toast(`Error cargando artista: ${e.message}`);
    renderExplore();
  }
}

async function openDeezerAlbum(id) {
  const el = document.getElementById("view-streaming");
  el.innerHTML = streamHeaderHtml() + `<div class="empty">Cargando álbum…</div>`;
  bindStreamFilters();
  try {
    const d = await deezerGet(`/album/${id}`);
    state.exploreAlbum = d;
    state.exploreArtist = null;
    state.explorePlaylist = null;
    renderExplore();
  } catch (e) {
    toast(`Error cargando álbum: ${e.message}`);
    renderExplore();
  }
}

async function openDeezerPlaylist(id) {
  const el = document.getElementById("view-streaming");
  el.innerHTML = streamHeaderHtml() + `<div class="empty">Cargando playlist pública…</div>`;
  bindStreamFilters();
  try {
    const d = await deezerGet(`/playlist/${id}`);
    state.explorePlaylist = d;
    state.exploreArtist = null;
    state.exploreAlbum = null;
    renderExplore();
  } catch (e) {
    toast(`Error cargando playlist: ${e.message}`);
    renderExplore();
  }
}

function renderExplore() {
  const el = document.getElementById("view-streaming");
  if (state.exploreArtist) {
    const { info, top, albums, related } = state.exploreArtist;
    el.innerHTML = `
      ${streamHeaderHtml()}
      <div style="margin:8px 0"><button class="pill-btn tonal" id="btn-exp-back">← Volver a Explorar</button></div>
      <div class="album-hero">
        ${coverHtml(info.picture_medium || info.picture_big || "", info.name)}
        <div style="min-width:0;flex:1">
          <div class="badge">ARTISTA · CATÁLOGO GLOBAL</div>
          <h1 style="margin:6px 0 3px;font-size:19px">${esc(info.name || "")}</h1>
          <div class="subtitle">${info.nb_album || albums.length} álbumes · ${(info.nb_fan || 0).toLocaleString()} fans</div>
        </div>
      </div>
      <div class="explore-section-title">Canciones populares</div>
      ${top.map((t, i) => `
        <div class="list-row" data-exptr="${i}">
          <span class="idx">${i + 1}</span>
          <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.album?.title || info.name || "")}</div></div>
          <span class="dur">${t.duration ? fmtTime(t.duration) : "▶"}</span>
          <button class="rx-mini-btn" data-expdl="${i}" title="Descargar">↓</button>
        </div>`).join("")}
      ${albums.length ? `<div class="explore-section-title">Discografía</div><div class="grid">${albums.map((a) => `
        <div class="card vertical" data-dz-alb="${a.id}" style="cursor:pointer">
          ${coverHtml(a.cover_medium || a.cover_big || "", a.title)}
          <div class="card-title">${esc(a.title)}</div>
          <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-top:4px">
            <div class="card-sub" style="flex:1;min-width:0">${esc((a.release_date || "").slice(0, 4))} · ${esc(a.record_type || "álbum")}</div>
            <button class="rx-mini-btn" data-dz-albdl="${a.id}" title="Descargar álbum completo">↓</button>
          </div>
        </div>`).join("")}</div>` : ""}
      ${related.length ? `<div class="explore-section-title">Artistas relacionados</div><div class="grid">${related.map((r) => `
        <button class="card vertical" data-dz-art="${r.id}">
          ${coverHtml(r.picture_medium || "", r.name)}
          <div class="card-title">${esc(r.name)}</div>
          <span class="badge">ARTISTA</span>
        </button>`).join("")}</div>` : ""}
    `;
    bindStreamFilters();
    document.getElementById("btn-exp-back").addEventListener("click", () => { state.exploreArtist = null; renderExplore(); });
    el.querySelectorAll("[data-expdl]").forEach((b) => b.addEventListener("click", (e) => {
      e.stopPropagation();
      const t = top[Number(b.dataset.expdl)];
      resolveAndDownloadMeta({ title: t.title, artist: t.artist?.name || info.name, album: t.album?.title || "", art: t.album?.cover_big || info.picture_medium || "" });
    }));
    el.querySelectorAll("[data-dz-albdl]").forEach((b) => b.addEventListener("click", async (e) => {
      e.stopPropagation();
      try {
        const d = await deezerGet(`/album/${b.dataset.dzAlbdl}`);
        const trs = (d.tracks?.data || []).map((t) => ({ title: t.title, artist: t.artist?.name || d.artist?.name || info.name, album: d.title || "", art: d.cover_big || "" }));
        resolveAndDownloadCatalogList(d.title || "Álbum", trs);
      } catch (err) { toast(`Error: ${err.message}`); }
    }));
    el.querySelectorAll("[data-exptr]").forEach((r) => r.addEventListener("click", () => {
      const list = top.map((t) => ({ title: t.title, artist: t.artist?.name || info.name, album: t.album?.title || "", art: t.album?.cover_big || info.picture_medium || "", duration: t.duration || 0 }));
      resolveAndPlayMetaList(list, Number(r.dataset.exptr));
    }));
    el.querySelectorAll("[data-dz-alb]").forEach((b) => b.addEventListener("click", () => openDeezerAlbum(b.dataset.dzAlb)));
    el.querySelectorAll("[data-dz-art]").forEach((b) => b.addEventListener("click", () => openDeezerArtist(b.dataset.dzArt)));
    return;
  }
  if (state.exploreAlbum || state.explorePlaylist) {
    const isPl = Boolean(state.explorePlaylist);
    const obj = isPl ? state.explorePlaylist : state.exploreAlbum;
    const tracks = obj.tracks?.data || [];
    const art = isPl ? (obj.picture_big || obj.picture_medium || "") : (obj.cover_big || obj.cover_medium || "");
    const owner = isPl ? (obj.creator?.name || "Catálogo global") : (obj.artist?.name || "");
    el.innerHTML = `
      ${streamHeaderHtml()}
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;margin:8px 0;flex-wrap:wrap">
        <button class="pill-btn tonal" id="btn-exp-back">← Volver a Explorar</button>
        <button class="pill-btn primary" id="btn-exp-dl-all">↓ ${isPl ? "Descargar playlist" : "Descargar álbum"} (${tracks.length})</button>
      </div>
      <div class="album-hero">
        ${coverHtml(art, obj.title)}
        <div style="min-width:0;flex:1">
          <div class="badge">${isPl ? "PLAYLIST · CATÁLOGO GLOBAL" : "ÁLBUM · CATÁLOGO GLOBAL"}</div>
          <h1 style="margin:6px 0 3px;font-size:19px">${esc(obj.title || "")}</h1>
          <div class="subtitle">${esc(owner)} · ${tracks.length} canciones</div>
        </div>
      </div>
      ${tracks.map((t, i) => `
        <div class="list-row" data-exptr="${i}">
          <span class="idx">${i + 1}</span>
          <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist?.name || owner)}</div></div>
          <span class="dur">${t.duration ? fmtTime(t.duration) : "▶"}</span>
          <button class="rx-mini-btn" data-expdl="${i}" title="Descargar">↓</button>
        </div>`).join("")}
    `;
    bindStreamFilters();
    document.getElementById("btn-exp-back").addEventListener("click", () => { state.exploreAlbum = null; state.explorePlaylist = null; renderExplore(); });
    document.getElementById("btn-exp-dl-all")?.addEventListener("click", () => {
      const list = tracks.map((t) => ({ title: t.title, artist: t.artist?.name || owner, album: isPl ? (t.album?.title || "") : (obj.title || ""), art: t.album?.cover_big || art }));
      resolveAndDownloadCatalogList(obj.title || "Colección", list);
    });
    el.querySelectorAll("[data-expdl]").forEach((b) => b.addEventListener("click", (e) => {
      e.stopPropagation();
      const t = tracks[Number(b.dataset.expdl)];
      resolveAndDownloadMeta({ title: t.title, artist: t.artist?.name || owner, album: isPl ? (t.album?.title || "") : (obj.title || ""), art: t.album?.cover_big || art });
    }));
    el.querySelectorAll("[data-exptr]").forEach((r) => r.addEventListener("click", () => {
      const list = tracks.map((t) => ({ title: t.title, artist: t.artist?.name || owner, album: isPl ? (t.album?.title || "") : (obj.title || ""), art: t.album?.cover_big || art, duration: t.duration || 0 }));
      resolveAndPlayMetaList(list, Number(r.dataset.exptr));
    }));
    return;
  }
  const d = state.exploreData;
  if (!d) {
    el.innerHTML = streamHeaderHtml() + `<div class="empty">Pulsa Recargar o busca un artista, álbum o canción.</div>`;
    bindStreamFilters();
    return;
  }
  const recBanner = (state.exploreSeeds.length && !state.exploreQuery)
    ? `<div class="subtitle" style="margin-top:8px;padding:7px 11px;border-radius:10px;background:var(--surface-tonal);border:0.75px solid var(--hairline)">✦ Afinado según tu biblioteca y gustos: ${esc(state.exploreSeeds.join(" · "))}</div>`
    : "";
  el.innerHTML = `
    ${streamHeaderHtml()}
    <div style="display:flex;gap:8px;margin-top:6px">
      <input id="explore-q" type="search" placeholder="Buscar artista, álbum, canción o playlist…" value="${esc(state.exploreQuery)}" style="flex:1;background:var(--surface-tonal);border:0.75px solid var(--hairline);color:var(--text);padding:8px 12px;border-radius:999px;font-size:12.5px" />
      <button class="pill-btn accent" id="btn-explore-go">Buscar</button>
    </div>
    ${recBanner}
    ${d.tracks.length ? `<div class="explore-section-title">${d.mode === "personalized" ? "Recomendado para ti" : d.mode === "charts" ? "Tendencias" : "Canciones"}</div>
      ${d.tracks.map((t, i) => `
        <div class="list-row" data-exptr="${i}">
          <span class="idx">${i + 1}</span>
          <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist?.name || "")} · ${esc(t.album?.title || "")}</div></div>
          <span class="dur">${t.duration ? fmtTime(t.duration) : "▶"}</span>
          <button class="rx-mini-btn" data-expdl="${i}" title="Descargar">↓</button>
        </div>`).join("")}` : ""}
    ${d.artists.length ? `<div class="explore-section-title">Artistas</div><div class="grid">${d.artists.map((a) => `
      <button class="card vertical" data-dz-art="${a.id}">
        ${coverHtml(a.picture_medium || a.picture_big || "", a.name)}
        <div class="card-title">${esc(a.name)}</div>
        <span class="badge">ARTISTA</span>
      </button>`).join("")}</div>` : ""}
    ${d.albums.length ? `<div class="explore-section-title">Álbumes</div><div class="grid">${d.albums.map((a) => `
      <div class="card vertical" data-dz-alb="${a.id}" style="cursor:pointer">
        ${coverHtml(a.cover_medium || a.cover_big || "", a.title)}
        <div class="card-title">${esc(a.title)}</div>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-top:4px">
          <div class="card-sub" style="flex:1;min-width:0">${esc(a.artist?.name || "")}</div>
          <button class="rx-mini-btn" data-dz-albdl="${a.id}" title="Descargar álbum completo">↓</button>
        </div>
      </div>`).join("")}</div>` : ""}
    ${d.playlists.length ? `<div class="explore-section-title">Playlists</div><div class="grid">${d.playlists.map((p) => `
      <button class="card vertical" data-dz-pl="${p.id}">
        ${coverHtml(p.picture_medium || p.picture_big || "", p.title)}
        <div class="card-title">${esc(p.title)}</div>
        <div class="card-sub">${p.nb_tracks || 0} canciones</div>
      </button>`).join("")}</div>` : ""}
  `;
  bindStreamFilters();
  const qInp = document.getElementById("explore-q");
  document.getElementById("btn-explore-go").addEventListener("click", () => loadExplore(qInp.value));
  qInp.addEventListener("keydown", (e) => { if (e.key === "Enter") loadExplore(qInp.value); });
  el.querySelectorAll("[data-expdl]").forEach((b) => b.addEventListener("click", (e) => {
    e.stopPropagation();
    const t = d.tracks[Number(b.dataset.expdl)];
    resolveAndDownloadMeta({ title: t.title, artist: t.artist?.name || "", album: t.album?.title || "", art: t.album?.cover_big || t.album?.cover_medium || "" });
  }));
  el.querySelectorAll("[data-dz-albdl]").forEach((b) => b.addEventListener("click", async (e) => {
    e.stopPropagation();
    try {
      const alb = await deezerGet(`/album/${b.dataset.dzAlbdl}`);
      const trs = (alb.tracks?.data || []).map((t) => ({ title: t.title, artist: t.artist?.name || alb.artist?.name || "", album: alb.title || "", art: alb.cover_big || "" }));
      resolveAndDownloadCatalogList(alb.title || "Álbum", trs);
    } catch (err) { toast(`Error: ${err.message}`); }
  }));
  el.querySelectorAll("[data-exptr]").forEach((r) => r.addEventListener("click", () => {
    const list = d.tracks.map((t) => ({ title: t.title, artist: t.artist?.name || "", album: t.album?.title || "", art: t.album?.cover_big || t.album?.cover_medium || "", duration: t.duration || 0 }));
    resolveAndPlayMetaList(list, Number(r.dataset.exptr));
  }));
  el.querySelectorAll("[data-dz-art]").forEach((b) => b.addEventListener("click", () => openDeezerArtist(b.dataset.dzArt)));
  el.querySelectorAll("[data-dz-alb]").forEach((b) => b.addEventListener("click", () => openDeezerAlbum(b.dataset.dzAlb)));
  el.querySelectorAll("[data-dz-pl]").forEach((b) => b.addEventListener("click", () => openDeezerPlaylist(b.dataset.dzPl)));
}
function getFilteredSortedStreamItems() {
  let list = state.streamItems.slice();
  if (state.streamFilter !== "all") {
    list = list.filter((it) => {
      const c = classifyStreamItem(it);
      if (state.streamFilter === "album") return c === "album";
      if (state.streamFilter === "single") return c === "single";
      if (state.streamFilter === "compilation") return c === "compilation";
      if (state.streamFilter === "live_remix") return c === "live" || c === "remix";
      if (state.streamFilter === "track") return c === "track";
      return true;
    });
  }
  if (state.streamSort === "year_desc") list.sort((a, b) => itemYear(b) - itemYear(a));
  else if (state.streamSort === "year_asc") list.sort((a, b) => (itemYear(a) || 9999) - (itemYear(b) || 9999));
  else if (state.streamSort === "title") list.sort((a, b) => String(a.title || "").localeCompare(String(b.title || "")));
  else if (state.streamSort === "duration") list.sort((a, b) => (b.duration || 0) - (a.duration || 0));
  return list;
}

function streamCardHtml(it, idx) {
  const c = classifyStreamItem(it);
  const key = it.id || it.url || String(idx);
  const sel = state.selectedStreamIds.has(key);
  const yr = itemYear(it);
  const metaTail = yr ? `${yr}` : (it.duration > 0 ? fmtTime(it.duration) : "");
  return `
    <div class="card vertical ${state.now?.url === it.url ? "playing" : ""} ${sel ? "selected" : ""}" data-sidx="${idx}" data-skey="${esc(key)}" style="cursor:pointer">
      ${coverHtml(it.art, it.title)}
      <div style="display:flex;align-items:center;gap:6px;min-width:0">
        ${state.streamSelectMode ? `<span class="sel-check ${sel ? "on" : ""}">${sel ? "✓" : ""}</span>` : ""}
        <div class="card-title" style="flex:1;min-width:0">${esc(it.title)}</div>
      </div>
      <div class="card-sub">${esc(it.artist)}${metaTail ? " · " + esc(metaTail) : ""}</div>
      <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-top:4px">
        <span class="badge ${c === "track" ? "track" : ""}">${releaseLabel(c)}</span>
        ${(it.url || it.kind === "album") ? `<button class="rx-mini-btn" data-sdl="${idx}" title="${it.kind === "album" ? "Descargar álbum completo" : "Descargar"}">↓</button>` : ""}
      </div>
    </div>`;
}

function renderStreaming() {
  const el = document.getElementById("view-streaming");
  if (state.remoteAlbum) {
    const { album, tracks } = state.remoteAlbum;
    const selN = tracks.filter((t) => state.selectedStreamIds.has(t.id || t.url)).length;
    el.innerHTML = `
      <div class="view-header" style="flex-wrap:wrap;gap:6px">
        <button class="pill-btn tonal" id="btn-back-stream">← Volver a ${esc(album.source || "Stream")}</button>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button class="pill-btn tonal ${state.streamSelectMode ? "accent" : ""}" id="btn-alb-sel">${state.streamSelectMode ? "Salir selección" : "Seleccionar"}</button>
          <button class="pill-btn primary" id="btn-dl-album">↓ Descargar álbum (${tracks.length})</button>
        </div>
      </div>
      ${state.streamSelectMode ? `
        <div class="pills" style="margin-bottom:8px">
          <button class="pill-btn tonal" id="btn-sel-all">Seleccionar todo</button>
          <button class="pill-btn tonal" id="btn-sel-clear">Limpiar</button>
          <button class="pill-btn accent" id="btn-sel-dl">Descargar (${selN})</button>
        </div>` : ""}
      <div class="album-hero">
        ${coverHtml(album.art, album.title)}
        <div style="min-width:0;flex:1">
          <div class="badge">${esc((album.source || "STREAM").toUpperCase())} · ${esc(album.album || "ÁLBUM")}</div>
          <h1 style="margin:6px 0 3px;font-size:19px">${esc(album.title)}</h1>
          <div class="subtitle">${esc(album.artist)} · ${tracks.length} canciones</div>
        </div>
      </div>
      ${tracks.length ? tracks.map((t, i) => {
        const key = t.id || t.url;
        const sel = state.selectedStreamIds.has(key);
        return `
        <div class="list-row ${state.now?.url === t.url ? "active" : ""} ${sel ? "selected" : ""}" data-aidx="${i}">
          ${state.streamSelectMode ? `<span class="sel-check ${sel ? "on" : ""}">${sel ? "✓" : ""}</span>` : `<span class="idx">${i + 1}</span>`}
          <div class="grow"><div class="card-title">${esc(t.title)}</div><div class="card-sub">${esc(t.artist)}</div></div>
          <span class="dur">${t.duration > 0 ? fmtTime(t.duration) : "MP3"}</span>
          <button class="rx-mini-btn" data-adl="${i}" title="Descargar y organizar en Biblioteca">↓</button>
        </div>`;
      }).join("") : `<div class="empty">No se encontraron canciones en este álbum.</div>`}
    `;
    document.getElementById("btn-back-stream").addEventListener("click", () => {
      state.remoteAlbum = null;
      state.streamSelectMode = false;
      state.selectedStreamIds.clear();
      renderStreaming();
    });
    document.getElementById("btn-dl-album")?.addEventListener("click", () => enqueueBatchDownload(tracks, true));
    document.getElementById("btn-alb-sel")?.addEventListener("click", () => {
      state.streamSelectMode = !state.streamSelectMode;
      if (!state.streamSelectMode) state.selectedStreamIds.clear();
      renderStreaming();
    });
    document.getElementById("btn-sel-all")?.addEventListener("click", () => {
      tracks.forEach((t) => state.selectedStreamIds.add(t.id || t.url));
      renderStreaming();
    });
    document.getElementById("btn-sel-clear")?.addEventListener("click", () => {
      state.selectedStreamIds.clear();
      renderStreaming();
    });
    document.getElementById("btn-sel-dl")?.addEventListener("click", () => {
      const picked = tracks.filter((t) => state.selectedStreamIds.has(t.id || t.url));
      if (!picked.length) return toast("Selecciona al menos una canción.");
      enqueueBatchDownload(picked, true);
      state.streamSelectMode = false;
      state.selectedStreamIds.clear();
      renderStreaming();
    });
    el.querySelectorAll("[data-adl]").forEach((b) =>
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        enqueueDownload(tracks[Number(b.dataset.adl)], true);
      })
    );
    el.querySelectorAll("[data-aidx]").forEach((r) =>
      r.addEventListener("click", () => {
        const idx = Number(r.dataset.aidx);
        if (state.streamSelectMode) {
          const k = tracks[idx].id || tracks[idx].url;
          if (state.selectedStreamIds.has(k)) state.selectedStreamIds.delete(k);
          else state.selectedStreamIds.add(k);
          renderStreaming();
        } else {
          setQueueAndPlay(tracks, idx);
        }
      })
    );
    return;
  }

  const visible = getFilteredSortedStreamItems();
  const selCount = visible.filter((it) => state.selectedStreamIds.has(it.id || it.url)).length;
  const filterBar = `
    <div class="pills" style="margin-top:6px">
      ${[["all", "Todo"], ["album", "Álbumes"], ["single", "Sencillos / EP"], ["compilation", "Compilaciones"], ["live_remix", "Vivo / Remix"], ["track", "Canciones"]].map(([k, l]) =>
        `<button class="pill-btn ${state.streamFilter === k ? "active" : "tonal"}" data-sf="${k}">${l}</button>`
      ).join("")}
    </div>
    <div class="pills" style="margin-top:4px">
      ${[["relevance", "Relevancia"], ["year_desc", "Año ↓"], ["year_asc", "Año ↑"], ["title", "A-Z"], ["duration", "Duración"]].map(([k, l]) =>
        `<button class="pill-btn tonal ${state.streamSort === k ? "accent" : ""}" data-ssort="${k}">${l}</button>`
      ).join("")}
      <button class="pill-btn tonal ${state.streamSelectMode ? "accent" : ""}" id="btn-stream-sel">${state.streamSelectMode ? "Salir selección" : "Seleccionar"}</button>
      ${state.streamSelectMode ? `
        <button class="pill-btn tonal" id="btn-ssel-all">Todo</button>
        <button class="pill-btn tonal" id="btn-ssel-clear">Limpiar</button>
        <button class="pill-btn primary" id="btn-ssel-dl">Descargar (${selCount})</button>` : ""}
    </div>`;

  let bodyHtml = "";
  if (!visible.length) {
    bodyHtml = `<div class="empty">No se encontraron resultados. Prueba «Sin filtro» o busca otro artista/álbum.</div>`;
  } else if (state.streamFilter === "all" && state.streamSource === "musicmp3" && state.streamQuery) {
    const order = ["album", "single", "compilation", "live", "remix", "track"];
    for (const sec of order) {
      const bucket = visible.map((it, i) => ({ it, i })).filter(({ it }) => classifyStreamItem(it) === sec);
      if (!bucket.length) continue;
      bodyHtml += `
        <div class="section-head-row">
          <h2>${sectionHeading(sec)} (${bucket.length})</h2>
          <button class="rx-mini-btn" data-dlsec="${sec}">↓ Descargar sección</button>
        </div>
        <div class="grid">${bucket.map(({ it, i }) => streamCardHtml(it, i)).join("")}</div>`;
    }
  } else {
    bodyHtml = `<div class="grid">${visible.map((it, i) => streamCardHtml(it, i)).join("")}</div>`;
  }

  el.innerHTML = streamHeaderHtml() + filterBar + bodyHtml;
  bindStreamFilters();
  el.querySelectorAll("[data-sf]").forEach((b) =>
    b.addEventListener("click", () => { state.streamFilter = b.dataset.sf; renderStreaming(); })
  );
  el.querySelectorAll("[data-ssort]").forEach((b) =>
    b.addEventListener("click", () => { state.streamSort = b.dataset.ssort; renderStreaming(); })
  );
  document.getElementById("btn-stream-sel")?.addEventListener("click", () => {
    state.streamSelectMode = !state.streamSelectMode;
    if (!state.streamSelectMode) state.selectedStreamIds.clear();
    renderStreaming();
  });
  document.getElementById("btn-ssel-all")?.addEventListener("click", () => {
    visible.forEach((it) => state.selectedStreamIds.add(it.id || it.url));
    renderStreaming();
  });
  document.getElementById("btn-ssel-clear")?.addEventListener("click", () => {
    state.selectedStreamIds.clear();
    renderStreaming();
  });
  document.getElementById("btn-ssel-dl")?.addEventListener("click", () => {
    const picked = visible.filter((it) => state.selectedStreamIds.has(it.id || it.url));
    if (!picked.length) return toast("Selecciona al menos una canción o álbum.");
    enqueueBatchDownload(picked, true);
    state.streamSelectMode = false;
    state.selectedStreamIds.clear();
    renderStreaming();
  });
  el.querySelectorAll("[data-dlsec]").forEach((b) =>
    b.addEventListener("click", () => {
      const sec = b.dataset.dlsec;
      const bucket = visible.filter((it) => classifyStreamItem(it) === sec);
      enqueueBatchDownload(bucket, true);
    })
  );
  el.querySelectorAll("[data-sdl]").forEach((b) =>
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      enqueueBatchDownload([visible[Number(b.dataset.sdl)]], true);
    })
  );
  el.querySelectorAll("[data-sidx]").forEach((b) =>
    b.addEventListener("click", () => {
      const it = visible[Number(b.dataset.sidx)];
      if (state.streamSelectMode) {
        const k = it.id || it.url;
        if (state.selectedStreamIds.has(k)) state.selectedStreamIds.delete(k);
        else state.selectedStreamIds.add(k);
        renderStreaming();
        return;
      }
      if (it.kind === "album") openRemoteAlbum(it);
      else {
        const tracks = visible.filter((x) => x.kind === "track");
        setQueueAndPlay(tracks, tracks.indexOf(it));
      }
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
  if (state.page === "settings") renderSettings();
}

window.onAinsucaTracksReady = (tracks) => {
  state.localScanning = false;
  state.localTracks = Array.isArray(tracks) ? tracks : [];
  if (state.page === "local") renderLocal();
  if (state.page === "settings") renderSettings();
  if (window._ainsucaNotifyScan) {
    window._ainsucaNotifyScan = false;
    toast(t("local.tracks_count", { n: state.localTracks.length }));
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
        <div class="grow"><div class="card-title">${esc(f.name)}</div><div class="card-sub">${esc(f.source === "android" ? t("local.folder_saf") : t("local.folder_sel"))}</div></div>
        <button class="pill-btn" data-rfolder="${esc(f.id)}" title="${esc(t("tip.remove_folder"))}">${esc(t("local.remove"))}</button>
      </div>`).join("")
    : `<div class="subtitle">${esc(t("local.empty_folders"))}</div>`;

  el.innerHTML = `
    <div class="view-header">
      <div><h1>${esc(t("local.title"))}</h1><div class="subtitle">${esc(t("local.subtitle"))}</div></div>
      <div style="display:flex;gap:6px;flex-wrap:wrap">
        <button class="pill-btn primary" id="btn-add-folder" title="${esc(t("tip.add_folder"))}">${esc(t("local.add"))}</button>
        ${state.localFolders.length ? `<button class="pill-btn" id="btn-rescan-folders" title="${esc(t("tip.rescan_folders"))}">${esc(t("local.rescan"))}</button>` : ""}
      </div>
    </div>
    <div class="settings-card">${folderHtml}</div>
    ${state.localTracks.length ? state.localTracks.map((tItem, i) => `
      <div class="list-row ${state.now?.url === tItem.url ? "active" : ""}" data-lidx="${i}">
        <span class="idx">${i + 1}</span>
        <div class="grow"><div class="card-title">${esc(tItem.title)}</div><div class="card-sub">${esc(tItem.artist)} · ${esc(tItem.album || "")}</div></div>
      </div>`).join("") : `
      <div class="empty">
        ${esc(state.localScanning ? t("local.scanning") : t("local.empty_tracks"))}
        <div style="display:flex;gap:8px;justify-content:center;margin-top:14px">
          <button class="pill-btn accent" id="btn-go-stream" title="${esc(t("tip.go_stream"))}">${esc(t("local.go_stream"))}</button>
          <button class="pill-btn" id="btn-go-radio" title="${esc(t("tip.go_radio"))}">${esc(t("local.go_radio"))}</button>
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
    toast(t("local.tracks_count", { n: state.localTracks.length }));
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
      ${[["cover", t("now.cover"), t("tip.open_now")], ["visuals", t("now.visuals"), t("now.visuals")], ["lyrics", t("now.lyrics"), t("tip.lyrics")]].map(([k, l, tip]) =>
        `<button class="pill-btn ${state.stage === k ? "active" : ""}" data-stage="${k}" title="${esc(tip)}">${esc(l)}</button>`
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
  const rx = getReaction(state.tasteData, state.now);
  const favOn = Boolean(rx?.is_favorite);
  const likeOn = Boolean(rx && rx.vote > 0 && !rx.is_favorite);
  const dislikeOn = Boolean(rx && rx.vote < 0);
  const rxRow = `
    <div class="rx-row">
      <button class="rx-btn ${favOn ? "fav-on" : ""}" id="btn-rx-fav" title="Favorito">
        <svg viewBox="0 0 24 24"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z"/></svg>
        <span>${favOn ? "Favorita" : "Favorito"}</span>
      </button>
      <button class="rx-btn ${likeOn ? "like-on" : ""}" id="btn-rx-like" title="Me gusta">
        <svg viewBox="0 0 24 24"><path d="M14 9V5a3 3 0 0 0-3-3l-4 9v11h11.28a2 2 0 0 0 2-1.7l1.38-9a2 2 0 0 0-2-2.3H14z"/><path d="M7 22H4a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2h3"/></svg>
        <span>Me gusta</span>
      </button>
      <button class="rx-btn ${dislikeOn ? "dislike-on" : ""}" id="btn-rx-dislike" title="No me gusta (se omite en mezclas automáticas; sigue disponible para Modo fiesta)">
        <svg viewBox="0 0 24 24"><path d="M10 15v4a3 3 0 0 0 3 3l4-9V2H5.72a2 2 0 0 0-2 1.7l-1.38 9a2 2 0 0 0 2 2.3H10z"/><path d="M17 2h2.67A2.31 2.31 0 0 1 22 4v7a2.31 2.31 0 0 1-2.33 2H17"/></svg>
        <span>No me gusta</span>
      </button>
      ${(!state.now.isLive && !state.now.isLocal && state.now.url) ? `
      <button class="rx-btn" id="btn-now-dl" title="Descargar y organizar en Biblioteca">
        <svg viewBox="0 0 24 24"><path d="M12 3v12"/><path d="M7 10l5 5 5-5"/><path d="M5 20h14"/></svg>
        <span>Descargar</span>
      </button>` : ""}
    </div>`;
  el.innerHTML = `
    <div class="now-stage">
      ${modeBtns}
      ${body}
      <div>
        <h2 style="margin:6px 0 4px">${esc(state.now.title)}</h2>
        <div class="subtitle">${esc(state.now.artist)}${state.now.album ? " · " + esc(state.now.album) : ""}</div>
        ${rxRow}
      </div>
    </div>`;
  bindStageBtns();
  document.getElementById("btn-rx-fav")?.addEventListener("click", () => toggleNowReaction("fav"));
  document.getElementById("btn-rx-like")?.addEventListener("click", () => toggleNowReaction("like"));
  document.getElementById("btn-rx-dislike")?.addEventListener("click", () => toggleNowReaction("dislike"));
  document.getElementById("btn-now-dl")?.addEventListener("click", () => enqueueDownload(state.now, true));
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
      ctx.fillStyle = (ACCENTS[state.accentKey] || ACCENTS.amber).hex;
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
  const summary = summarizeTaste(state.tasteData);
  const canSafDelete = hasAndroidBridge() && typeof window.AinsucaAndroid.deleteDocumentUri === "function";

  const favHtml = summary.favorites.length ? summary.favorites.slice(0, 40).map((r) => `
    <div class="list-row">
      <div class="grow" data-rxplay="${esc(r.track_uid)}" style="cursor:pointer">
        <div class="card-title">${esc(r.title)}</div>
        <div class="card-sub">${esc(r.artist)}${r.source ? " · " + esc(r.source) : ""}</div>
      </div>
      <div class="rx-item-actions">
        <button class="rx-mini-btn" data-rxplay="${esc(r.track_uid)}">▶</button>
        <button class="rx-mini-btn" data-rxrm="${esc(r.track_uid)}">Quitar</button>
      </div>
    </div>`).join("") : `<div class="subtitle">Marca canciones con ♥ Favorito desde «Sonar» para reunir locales y streaming aquí.</div>`;

  const disHtml = summary.disliked.length ? summary.disliked.slice(0, 40).map((r) => {
    const localMatch = findLocalMatch(r.artist, r.title);
    const isConfirming = state.confirmDeleteDislikedUid === r.track_uid;
    const delBtn = (localMatch && canSafDelete && String(localMatch.url || "").includes("ainsuca-local.invalid"))
      ? (isConfirming
        ? `<button class="rx-mini-btn danger-confirm" data-rxdel-confirm="${esc(r.track_uid)}">¿Confirmar borrado?</button>`
        : `<button class="rx-mini-btn danger" data-rxdel="${esc(r.track_uid)}">Eliminar archivo</button>`)
      : "";
    return `
      <div class="list-row">
        <div class="grow" data-rxplay="${esc(r.track_uid)}" style="cursor:pointer">
          <div class="card-title">${esc(r.title)}</div>
          <div class="card-sub">${esc(r.artist)}${localMatch ? " · Local (disponible para fiesta)" : " · Streaming"}</div>
        </div>
        <div class="rx-item-actions">
          <button class="rx-mini-btn" data-rxplay="${esc(r.track_uid)}" title="Reproducir (ej. en fiesta)">▶</button>
          <button class="rx-mini-btn" data-rxrm="${esc(r.track_uid)}">Quitar</button>
          ${delBtn}
        </div>
      </div>`;
  }).join("") : `<div class="subtitle">No tienes canciones en «No me gusta». Se omiten en automático pero siguen disponibles para «Modo fiesta».</div>`;

  const dlActiveN = state.downloads.filter((d) => d.status === "queued" || d.status === "downloading").length;
  const dlHasFinished = state.downloads.some((d) => ["completed", "failed", "cancelled"].includes(d.status));
  const dlHtml = state.downloads.length ? state.downloads.map((d) => {
    const pct = d.status === "completed"
      ? 100
      : (d.bytesTotal > 0 ? Math.min(100, Math.max(2, (d.bytesDone / d.bytesTotal) * 100)) : (d.status === "downloading" ? Math.min(95, (d.bytesDone / (64 * 1024)) % 95) : 0));
    let stText = "En cola";
    let stCls = "";
    if (d.status === "downloading") {
      stCls = "act";
      stText = d.bytesTotal > 0
        ? `Descargando · ${fmtBytes(d.bytesDone)} / ${fmtBytes(d.bytesTotal)} (${Math.round(pct)}%)`
        : `Descargando · ${fmtBytes(d.bytesDone)}`;
    } else if (d.status === "completed") {
      if (d.importing) { stCls = "act"; stText = "Importando a Biblioteca…"; }
      else if (d.imported) { stCls = "ok"; stText = `Completada · ${fmtBytes(d.bytesDone)} · En Biblioteca (${d.folderName})`; }
      else if (d.indexError) { stCls = "err"; stText = `Descargada (${fmtBytes(d.bytesDone)}) · ${d.indexError}`; }
      else { stCls = "ok"; stText = `Completada · ${fmtBytes(d.bytesDone)} · Guardada en ${d.folderName}`; }
    } else if (d.status === "failed") {
      stCls = "err";
      stText = `Error: ${d.error || "fallo de red"}`;
    } else if (d.status === "cancelled") {
      stText = "Cancelada";
    }
    const btns = (d.status === "queued" || d.status === "downloading")
      ? `<button class="rx-mini-btn" data-dlcancel="${d.id}">Cancelar</button>`
      : d.status === "completed"
        ? `
          <button class="rx-mini-btn" data-dlplay="${d.id}">▶ Reproducir</button>
          ${(!d.imported && d.docUri && hasAndroidBridge() && typeof window.AinsucaAndroid.importDownloadToSaf === "function") ? `<button class="rx-mini-btn" data-dlimp="${d.id}">Importar a Biblioteca</button>` : ""}
          <button class="rx-mini-btn" data-dlrm="${d.id}">Quitar</button>`
        : `
          <button class="rx-mini-btn" data-dlretry="${d.id}">Reintentar</button>
          <button class="rx-mini-btn" data-dlrm="${d.id}">Quitar</button>`;
    return `
      <div class="dl-card">
        <div class="card-title">${esc(d.title)}</div>
        <div class="card-sub">${esc(d.artist)} · ${esc(d.source)} · ${esc(d.folderName)}</div>
        ${(d.status === "downloading" || d.status === "completed") ? `<div class="dl-progress"><div class="dl-bar" style="width:${pct.toFixed(1)}%"></div></div>` : ""}
        <div class="dl-status ${stCls}">${esc(stText)}</div>
        <div class="rx-item-actions">${btns}</div>
      </div>`;
  }).join("") : `<div class="subtitle">Sin descargas activas. Pulsa ↓ en cualquier canción de Streaming o «Descargar» en Sonar.</div>`;

  el.innerHTML = `
    <div class="view-header">
      <h1>Cola (${state.queue.length})</h1>
      <div style="display:flex;gap:6px;flex-wrap:wrap">
        <button class="pill-btn tonal ${state.partyMode ? "accent" : ""}" id="btn-party-mode">${state.partyMode ? "Modo fiesta: Sí" : "Modo fiesta"}</button>
        <button class="pill-btn" id="btn-clear-q">Vaciar</button>
      </div>
    </div>
    <div class="rx-section">
      <header>
        <h2>↓ Cola de descargas (${state.downloads.length}${dlActiveN ? ` · ${dlActiveN} activas` : ""})</h2>
        ${dlHasFinished ? `<button class="rx-mini-btn" id="btn-dl-clear">Limpiar finalizadas</button>` : ""}
      </header>
      ${dlHtml}
    </div>
    <div class="rx-section">
      <header>
        <h2>♥ Favoritas (${summary.favorites.length})</h2>
      </header>
      ${favHtml}
    </div>
    <div class="rx-section">
      <header>
        <h2>👎 No me gusta (${summary.disliked.length})</h2>
        <span class="subtitle" style="font-size:11px">Omitidas en automático · disponibles en Modo fiesta</span>
      </header>
      ${disHtml}
    </div>
    ${state.queue.length ? state.queue.map((t, i) => `
      <div class="list-row ${i === state.queueIdx ? "active" : ""}" data-qidx="${i}">
        <span class="idx">${i + 1}</span>
        <div class="grow">
          <div class="card-title">${esc(t.title)}</div>
          <div class="card-sub">${esc(t.artist)}${isDisliked(state.tasteData, t) ? " · No me gusta (solo fiesta)" : ""}</div>
        </div>
      </div>`).join("") : `<div class="empty">La cola está vacía.</div>`}
  `;
  document.getElementById("btn-dl-clear")?.addEventListener("click", () => {
    state.downloads = state.downloads.filter((d) => d.status === "queued" || d.status === "downloading");
    renderQueue();
  });
  el.querySelectorAll("[data-dlcancel]").forEach((b) =>
    b.addEventListener("click", () => cancelDownloadById(Number(b.dataset.dlcancel)))
  );
  el.querySelectorAll("[data-dlretry]").forEach((b) =>
    b.addEventListener("click", () => retryDownloadById(Number(b.dataset.dlretry)))
  );
  el.querySelectorAll("[data-dlrm]").forEach((b) =>
    b.addEventListener("click", () => {
      state.downloads = state.downloads.filter((d) => d.id !== Number(b.dataset.dlrm));
      renderQueue();
    })
  );
  el.querySelectorAll("[data-dlplay]").forEach((b) =>
    b.addEventListener("click", () => {
      const d = state.downloads.find((x) => x.id === Number(b.dataset.dlplay));
      if (d?.localUrl) {
        setQueueAndPlay([{ title: d.title, artist: d.artist, album: d.album, art: d.art, url: d.localUrl, isLocal: true, isLive: false }], 0);
      } else {
        toast("El archivo descargado no está disponible para reproducir.");
      }
    })
  );
  el.querySelectorAll("[data-dlimp]").forEach((b) =>
    b.addEventListener("click", () => {
      const d = state.downloads.find((x) => x.id === Number(b.dataset.dlimp));
      if (!d || !d.docUri) return;
      d.importing = true;
      d.indexError = "";
      renderQueue();
      window.AinsucaAndroid.importDownloadToSaf(d.id, d.docUri, d.title, d.artist, d.album);
    })
  );
  document.getElementById("btn-party-mode").addEventListener("click", () => {
    state.partyMode = !state.partyMode;
    localStorage.setItem("ainsuca.partyMode", state.partyMode ? "1" : "0");
    toast(state.partyMode ? "Modo fiesta activo: incluye «No me gusta»" : "Modo fiesta desactivado: omite «No me gusta»");
    renderQueue();
  });
  document.getElementById("btn-clear-q").addEventListener("click", () => {
    state.queue = [];
    state.queueIdx = -1;
    saveSession();
    renderQueue();
  });
  el.querySelectorAll("[data-rxplay]").forEach((b) =>
    b.addEventListener("click", () => {
      const r = state.tasteData.reactions.find((x) => x.track_uid === b.dataset.rxplay);
      if (r) resolveAndPlayMeta(rxToMetaItem(r));
    })
  );
  el.querySelectorAll("[data-rxrm]").forEach((b) =>
    b.addEventListener("click", () => {
      clearReactionByUid(state.tasteData, b.dataset.rxrm);
      state.confirmDeleteDislikedUid = null;
      toast("Quitada de la lista");
      renderQueue();
    })
  );
  el.querySelectorAll("[data-rxdel]").forEach((b) =>
    b.addEventListener("click", () => {
      state.confirmDeleteDislikedUid = b.dataset.rxdel;
      renderQueue();
    })
  );
  el.querySelectorAll("[data-rxdel-confirm]").forEach((b) =>
    b.addEventListener("click", () => {
      const uid = b.dataset.rxdelConfirm;
      const r = state.tasteData.reactions.find((x) => x.track_uid === uid);
      const localMatch = r ? findLocalMatch(r.artist, r.title) : null;
      let docUri = null;
      if (localMatch?.url) {
        try {
          const parsed = new URL(localMatch.url);
          docUri = parsed.searchParams.get("uri");
        } catch { /* ignore */ }
      }
      if (docUri && canSafDelete && window.AinsucaAndroid.deleteDocumentUri(docUri)) {
        state.localTracks = state.localTracks.filter((t) => t.url !== localMatch.url);
        clearReactionByUid(state.tasteData, uid);
        toast(`Archivo eliminado: ${r?.title || ""}`);
      } else {
        toast("No se pudo eliminar el archivo del dispositivo (verifica permisos de la carpeta).");
      }
      state.confirmDeleteDislikedUid = null;
      renderQueue();
    })
  );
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
    <div class="view-header"><h1>${esc(t("eq.title"))}</h1></div>
    <div class="pills">${Object.keys(EQ_PRESETS).map((name) =>
      `<button class="pill-btn" data-eqp="${name}" title="${esc(t("tip.eq_preset"))}">${name}</button>`
    ).join("")}</div>
    <div class="eq-grid">${EQ_LABELS.map((lbl, i) => `
      <div class="eq-band">
        <header><span>${lbl} Hz</span><span id="eql-${i}">${(state.eqGains[i] >= 0 ? "+" : "") + state.eqGains[i].toFixed(1)} dB</span></header>
        <input type="range" min="-12" max="12" step="0.5" value="${state.eqGains[i]}" data-eqi="${i}" title="${esc(t("tip.eq_band"))}" />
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
  const curLangPref = getLangPref();
  const s = summarizeTaste(state.tasteData);
  const folderRowsHtml = state.localFolders.length
    ? state.localFolders.map((f) => `
      <div class="list-row" style="background:rgba(255,255,255,0.03)">
        <div class="grow"><div class="card-title">${esc(f.name)}</div><div class="card-sub">${esc(f.source === "android" ? t("local.folder_saf") : t("local.folder_sel"))}</div></div>
        <button class="pill-btn" data-s-rfolder="${esc(f.id)}" title="${esc(t("tip.remove_folder"))}">${esc(t("local.remove"))}</button>
      </div>`).join("")
    : `<div class="subtitle">${esc(t("local.empty_folders"))}</div>`;

  el.innerHTML = `
    <div class="view-header"><h1>${esc(t("settings.title"))}</h1></div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.folders_title"))}</div>
      <div class="subtitle" style="margin-bottom:8px">${esc(t("settings.folders_desc"))}</div>
      <div class="pills" style="margin-bottom:8px">
        <button class="pill-btn primary" id="btn-s-add-folder" title="${esc(t("tip.add_folder"))}">${esc(t("local.add"))}</button>
        ${state.localFolders.length ? `<button class="pill-btn tonal" id="btn-s-rescan-folders" title="${esc(t("tip.rescan_folders"))}">${esc(t("local.rescan"))}</button>` : ""}
        <span class="pill-btn tonal" style="cursor:default">${esc(t("local.tracks_count", { n: state.localTracks.length }))}</span>
      </div>
      ${folderRowsHtml}
    </div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.appearance_title"))}</div>
      <div class="settings-label" style="margin-top:8px">${esc(t("settings.language"))}</div>
      <div class="pills">${LANG_PREFS.map(([code, key]) =>
        `<button class="pill-btn ${curLangPref === code ? "active" : "tonal"}" data-lang-p="${code}" title="${esc(t("tip.lang"))}">${esc(t(key))}</button>`
      ).join("")}</div>
      <div class="settings-label">${esc(t("settings.theme"))}</div>
      <div class="pills">${Object.keys(THEMES).map((k) =>
        `<button class="pill-btn ${state.themePreset === k ? "active" : "tonal"}" data-theme-p="${k}" title="${esc(t("tip.theme"))}">${esc(t("theme." + k))}</button>`
      ).join("")}</div>
      <div class="settings-label">${esc(t("settings.accent"))}</div>
      <div class="pills">${Object.keys(ACCENTS).map((k) =>
        `<button class="pill-btn tonal ${state.accentKey === k ? "accent" : ""}" data-acc-k="${k}" title="${esc(t("tip.accent"))}">${esc(t("accent." + k))}</button>`
      ).join("")}</div>
      <div class="settings-label">${esc(t("settings.card_style"))}</div>
      <div class="pills">${Object.keys(CARD_STYLES).map((k) =>
        `<button class="pill-btn tonal ${state.cardStyle === k ? "accent" : ""}" data-card-s="${k}" title="${esc(t("tip.card_style"))}">${esc(t("card." + k))}</button>`
      ).join("")}</div>
      <div class="settings-label">${esc(t("settings.radius"))}</div>
      <div class="pills">${Object.keys(RADIUS_PRESETS).map((k) =>
        `<button class="pill-btn tonal ${state.radiusPreset === k ? "accent" : ""}" data-rad-p="${k}" title="${esc(t("tip.radius"))}">${esc(t("radius." + k))}</button>`
      ).join("")}</div>
      <div class="settings-label" id="dark-label">${esc(t("settings.backdrop", { pct: Math.round(state.darkness * 100) }))}</div>
      <div style="display:flex;align-items:center;gap:10px">
        <input id="dark-slider" type="range" min="0.35" max="0.96" step="0.02" value="${state.darkness}" style="flex:1" title="${esc(t("tip.darkness"))}" />
        <button class="pill-btn tonal ${state.backdropEnabled ? "accent" : ""}" id="btn-bg-toggle" title="${esc(t("tip.bg_toggle"))}">${esc(state.backdropEnabled ? t("settings.bg_on") : t("settings.bg_off"))}</button>
      </div>
      <div class="settings-label" id="halo-label">${esc(t("settings.halo", { pct: Math.round(state.haloIntensity * 100) }))}</div>
      <input id="halo-slider" type="range" min="0" max="1" step="0.05" value="${state.haloIntensity}" title="${esc(t("tip.halo"))}" />
    </div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.taste_title"))}</div>
      <div class="subtitle" style="margin-bottom:8px">
        ${esc(t("settings.taste_summary", { fav: s.favorites.length, liked: s.liked.length, dis: s.disliked.length, ev: s.eventsCount }))}
      </div>
      ${s.topArtists.length ? `<div class="pills" style="margin-bottom:8px">${s.topArtists.map((a) => `<span class="pill-btn tonal">${esc(a)}</span>`).join("")}</div>` : ""}
      <div class="pills">
        <button class="pill-btn tonal ${state.skipOnDislike ? "accent" : ""}" id="btn-skip-dislike" title="${esc(t("tip.skip_dislike"))}">${esc(state.skipOnDislike ? t("settings.skip_dislike_on") : t("settings.skip_dislike_off"))}</button>
        <button class="pill-btn tonal ${state.partyMode ? "accent" : ""}" id="btn-settings-party" title="${esc(t("tip.party_mix"))}">${esc(state.partyMode ? t("settings.party_on") : t("settings.party_off"))}</button>
      </div>
      <div class="pills" style="margin-top:8px">
        <button class="pill-btn tonal" id="btn-export-taste" title="${esc(t("tip.export_taste"))}">${esc(t("settings.export_json"))}</button>
        <button class="pill-btn tonal" id="btn-import-taste" title="${esc(t("tip.import_taste"))}">${esc(t("settings.import_json"))}</button>
        <input id="taste-file-input" type="file" accept=".json,application/json" class="hidden" />
      </div>
    </div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.plugins_title"))}</div>
      <div class="plugin-row"><div><div class="card-title">Catálogo global</div><div class="card-sub">${esc(t("settings.plugin_deezer_sub"))}</div></div><span class="badge">${esc(hasNativeSources() ? t("settings.plugin_active") : t("settings.plugin_native_only"))}</span></div>
      <div class="plugin-row"><div><div class="card-title">Audio comunitario API</div><div class="card-sub">${esc(t("settings.plugin_sc_sub"))}</div></div><span class="badge">${esc(hasNativeSources() ? t("settings.plugin_active") : t("settings.plugin_native_only"))}</span></div>
      <div class="plugin-row"><div><div class="card-title">Metadatos y portadas HD</div><div class="card-sub">${esc(t("settings.plugin_mb_sub"))}</div></div><span class="badge">CLI / Linux</span></div>
      <div class="plugin-row"><div><div class="card-title">Extractor externo (yt-dlp)</div><div class="card-sub">${esc(t("settings.plugin_yt_sub"))}</div></div><span class="badge">${esc(t("settings.plugin_linux_only"))}</span></div>
    </div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.updater_title"))}</div>
      <div class="subtitle" style="margin-bottom:8px">
        ${esc(t("settings.current_version", { ver: (hasAndroidBridge() && typeof window.AinsucaAndroid.getAppVersion === "function") ? window.AinsucaAndroid.getAppVersion() : "0.2.0-beta.6" }))}${state.updateStatus ? " · " + esc(state.updateStatus) : ""}
      </div>
      <div class="pills">
        <button class="pill-btn tonal" id="btn-check-update" title="${esc(t("tip.check_update"))}">${esc(state.updateChecking ? t("settings.checking_update") : t("settings.check_update"))}</button>
        ${(state.updateInfo?.updateAvailable && state.updateInfo?.apkUrl && hasAndroidBridge() && typeof window.AinsucaAndroid.downloadAndInstallUpdate === "function")
          ? `<button class="pill-btn primary" id="btn-install-update" title="${esc(t("tip.install_update"))}">${esc(t("settings.install_update", { tag: state.updateInfo.tag || "" }))}</button>`
          : ""}
        ${state.swWaiting ? `<button class="pill-btn primary" id="btn-sw-reload" title="${esc(t("tip.sw_reload"))}">${esc(t("settings.sw_reload"))}</button>` : ""}
      </div>
    </div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.debug_title"))}</div>
      <div class="subtitle" style="margin-bottom:8px;white-space:pre-wrap;font-family:monospace;font-size:10.5px">${esc(state.debugEvents.slice(-8).join("\n") || "Sin errores recientes.")}</div>
      <div class="pills">
        <button class="pill-btn tonal" id="btn-copy-debug">${esc(t("settings.debug_copy"))}</button>
        <button class="pill-btn primary" id="btn-report-debug">${esc(t("settings.debug_report"))}</button>
        <button class="pill-btn tonal" id="btn-clear-debug">${esc(t("settings.debug_clear"))}</button>
      </div>
    </div>

    <div class="settings-card">
      <div class="settings-label">${esc(t("settings.about_title"))}</div>
      <strong>Ainsuca v0.2.0-beta.6</strong>
      <div class="subtitle">${esc(t("settings.about_desc"))}</div>
    </div>
  `;
  document.getElementById("btn-s-add-folder")?.addEventListener("click", addLocalFolder);
  document.getElementById("btn-s-rescan-folders")?.addEventListener("click", async () => {
    if (hasAndroidBridge() && typeof window.AinsucaAndroid.scanFoldersAsync === "function") {
      window._ainsucaNotifyScan = true;
      state.localScanning = true;
      renderSettings();
      window.AinsucaAndroid.scanFoldersAsync();
      return;
    }
    await refreshLocalFoldersAndTracks();
    toast(t("local.tracks_count", { n: state.localTracks.length }));
    renderSettings();
  });
  el.querySelectorAll("[data-s-rfolder]").forEach((b) =>
    b.addEventListener("click", async () => {
      await removeLocalFolder(b.dataset.sRfolder);
      renderSettings();
    })
  );
  el.querySelectorAll("[data-lang-p]").forEach((b) =>
    b.addEventListener("click", () => {
      setLangPref(b.dataset.langP);
      syncRepeatUi();
      renderSettings();
    })
  );
  document.getElementById("btn-sw-reload")?.addEventListener("click", () => {
    if (state.swWaiting) state.swWaiting.postMessage("SKIP_WAITING");
  });
  document.getElementById("btn-copy-debug")?.addEventListener("click", async () => {
    const body = `Ainsuca Web/APK v0.2.0-beta.6\nUA: ${navigator.userAgent}\nStream status: ${state.streamStatus}\nLast error: ${state.streamError || "ninguno"}\n\n${state.debugEvents.join("\n")}`;
    try {
      await navigator.clipboard.writeText(body);
      toast("Informe copiado");
    } catch {
      toast(body.slice(0, 120));
    }
  });
  document.getElementById("btn-report-debug")?.addEventListener("click", () => {
    const body = `Ainsuca Web/APK v0.2.0-beta.6\nLast error: ${state.streamError || "ninguno"}\n${state.debugEvents.slice(-15).join("\n")}`;
    window.open(`https://github.com/juantomoo/AinsucaMusicPlayer/issues/new?title=${encodeURIComponent("[Debug] " + (state.streamError || "Error"))}&body=${encodeURIComponent(body)}`, "_blank");
  });
  document.getElementById("btn-clear-debug")?.addEventListener("click", () => {
    state.debugEvents = [];
    state.streamError = "";
    renderSettings();
  });
  document.getElementById("btn-check-update")?.addEventListener("click", () => {
    if (hasAndroidBridge() && typeof window.AinsucaAndroid.checkForUpdates === "function") {
      state.updateChecking = true;
      state.updateStatus = t("settings.checking_github");
      renderSettings();
      window.AinsucaAndroid.checkForUpdates(Date.now() & 0x7fffffff);
    } else if ("serviceWorker" in navigator) {
      state.updateChecking = true;
      state.updateStatus = t("settings.checking_pwa");
      renderSettings();
      navigator.serviceWorker.getRegistration().then(async (reg) => {
        if (reg) await reg.update();
        state.updateChecking = false;
        state.updateStatus = state.swWaiting ? t("settings.pwa_ready") : t("settings.pwa_uptodate");
        renderSettings();
      }).catch((e) => {
        state.updateChecking = false;
        state.updateStatus = `Error: ${e.message}`;
        renderSettings();
      });
    } else {
      state.updateStatus = t("settings.update_no_checker");
      renderSettings();
    }
  });
  document.getElementById("btn-install-update")?.addEventListener("click", () => {
    if (state.updateInfo?.apkUrl && typeof window.AinsucaAndroid.downloadAndInstallUpdate === "function") {
      state.updateStatus = t("settings.update_downloading");
      renderSettings();
      window.AinsucaAndroid.downloadAndInstallUpdate(Date.now() & 0x7fffffff, state.updateInfo.apkUrl);
    }
  });
  document.getElementById("btn-skip-dislike")?.addEventListener("click", () => {
    state.skipOnDislike = !state.skipOnDislike;
    localStorage.setItem("ainsuca.skipOnDislike", state.skipOnDislike ? "1" : "0");
    renderSettings();
  });
  document.getElementById("btn-settings-party")?.addEventListener("click", () => {
    state.partyMode = !state.partyMode;
    localStorage.setItem("ainsuca.partyMode", state.partyMode ? "1" : "0");
    renderSettings();
  });
  document.getElementById("btn-export-taste")?.addEventListener("click", () => {
    exportTasteJson(state.tasteData);
    toast("Exportado ainsuca-taste.json");
  });
  const tasteInput = document.getElementById("taste-file-input");
  document.getElementById("btn-import-taste")?.addEventListener("click", () => tasteInput?.click());
  tasteInput?.addEventListener("change", async (ev) => {
    const f = ev.target.files?.[0];
    if (!f) return;
    try {
      const incoming = JSON.parse(await f.text());
      const res = mergeTasteJson(state.tasteData, incoming);
      toast(`Importadas ${res.rxCount} reacciones y ${res.evCount} eventos`);
      renderSettings();
    } catch (e) {
      toast(`JSON inválido: ${e.message}`);
    }
    ev.target.value = "";
  });
  el.querySelectorAll("[data-theme-p]").forEach((b) =>
    b.addEventListener("click", () => {
      state.themePreset = b.dataset.themeP;
      localStorage.setItem("ainsuca.theme", state.themePreset);
      applyPrefs();
      renderSettings();
    })
  );
  el.querySelectorAll("[data-acc-k]").forEach((b) =>
    b.addEventListener("click", () => {
      state.accentKey = b.dataset.accK;
      localStorage.setItem("ainsuca.accentKey", state.accentKey);
      applyPrefs();
      renderSettings();
    })
  );
  el.querySelectorAll("[data-card-s]").forEach((b) =>
    b.addEventListener("click", () => {
      state.cardStyle = b.dataset.cardS;
      localStorage.setItem("ainsuca.cardStyle", state.cardStyle);
      applyPrefs();
      renderSettings();
    })
  );
  el.querySelectorAll("[data-rad-p]").forEach((b) =>
    b.addEventListener("click", () => {
      state.radiusPreset = b.dataset.radP;
      localStorage.setItem("ainsuca.radius", state.radiusPreset);
      applyPrefs();
      renderSettings();
    })
  );
  document.getElementById("btn-bg-toggle").addEventListener("click", () => {
    state.backdropEnabled = !state.backdropEnabled;
    localStorage.setItem("ainsuca.backdropEnabled", state.backdropEnabled ? "1" : "0");
    applyPrefs();
    renderSettings();
  });
  document.getElementById("dark-slider").addEventListener("input", (e) => {
    state.darkness = Number(e.target.value);
    const lbl = document.getElementById("dark-label");
    if (lbl) lbl.textContent = t("settings.backdrop", { pct: Math.round(state.darkness * 100) });
    localStorage.setItem("ainsuca.darkness", String(state.darkness));
    applyPrefs();
  });
  document.getElementById("halo-slider").addEventListener("input", (e) => {
    state.haloIntensity = Number(e.target.value);
    const lbl = document.getElementById("halo-label");
    if (lbl) lbl.textContent = t("settings.halo", { pct: Math.round(state.haloIntensity * 100) });
    localStorage.setItem("ainsuca.halo", String(state.haloIntensity));
    applyPrefs();
  });
}

// Eventos globales
document.querySelectorAll(".nav-btn").forEach((b) =>
  b.addEventListener("click", () => navigate(b.dataset.page))
);
document.getElementById("btn-brand").addEventListener("click", () => navigate("local"));
document.getElementById("btn-open-now").addEventListener("click", () => navigate("now"));
document.getElementById("btn-lyrics-shortcut")?.addEventListener("click", () => {
  state.stage = "lyrics";
  navigate("now");
});
document.getElementById("btn-expand")?.addEventListener("click", () => navigate("now"));
document.getElementById("btn-eq-shortcut")?.addEventListener("click", () => navigate("eq"));
document.getElementById("btn-repeat")?.addEventListener("click", cycleRepeat);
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
  toast(nextMuted ? t("player.muted") : t("player.unmuted"));
});
document.getElementById("vol-slider").addEventListener("input", (e) => {
  const pct = Number(e.target.value);
  const v = pct / 100;
  const pctEl = document.getElementById("vol-pct");
  if (pctEl) pctEl.textContent = `${pct}%`;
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
  } else if (state.page === "streaming" && state.streamSource === "explore") {
    loadExplore(q);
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
  if (!state.now?.isLive) handleTrackEnded();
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

window.onAinsucaUpdateCheck = (wrap) => {
  state.updateChecking = false;
  if (wrap?.error) {
    state.updateStatus = `Error: ${wrap.error}`;
  } else if (wrap?.data) {
    state.updateInfo = wrap.data;
    state.updateStatus = wrap.data.updateAvailable
      ? `Disponible ${wrap.data.tag || wrap.data.latestVersion}`
      : `Al día (${wrap.data.notes || "última versión instalada"})`;
    if (wrap.data.updateAvailable) toast(`Actualización disponible: ${wrap.data.tag}`);
  }
  if (state.page === "settings") renderSettings();
};
window.ainsucaGetDebugState = () => ({
  page: state.page,
  streamSource: state.streamSource,
  exploreMode: state.exploreData?.mode || null,
  exploreSeeds: state.exploreSeeds || [],
  exploreCounts: state.exploreData
    ? {
        tracks: (state.exploreData.tracks || []).length,
        albums: (state.exploreData.albums || []).length,
        artists: (state.exploreData.artists || []).length,
        playlists: (state.exploreData.playlists || []).length,
      }
    : null,
  localTracks: (state.localTracks || []).length,
  folders: (state.localFolders || []).length,
  queueLen: (state.queue || []).length,
  downloadsLen: (state.downloads || []).length,
  theme: state.themePreset,
  accent: state.accentKey,
  lang: getEffectiveLang(),
  langPref: getLangPref(),
  playing: !!state.isPlaying,
  updateStatus: state.updateStatus || "",
  swWaiting: !!state.swWaiting,
});

window.onAinsucaUpdateProgress = (ev) => {
  if (ev?.status === "downloading") {
    const pct = ev.bytesTotal > 0 ? Math.round((ev.bytesDone / ev.bytesTotal) * 100) : 0;
    state.updateStatus = `Descargando actualización (${fmtBytes(ev.bytesDone)}${pct ? ` · ${pct}%` : ""})…`;
  } else if (ev?.status === "installing") {
    state.updateStatus = "Abriendo instalador de Android…";
  } else if (ev?.status === "permission_needed") {
    state.updateStatus = ev.error || "Activa 'Instalar apps desconocidas' para Ainsuca y vuelve a pulsar Instalar.";
  } else if (ev?.status === "failed") {
    state.updateStatus = `Error actualizando: ${ev.error || "fallo"}`;
  }
  if (state.page === "settings") renderSettings();
};

if ("serviceWorker" in navigator && (location.protocol === "https:" || location.hostname === "localhost")) {
  navigator.serviceWorker.register("./sw.js").then((reg) => {
    reg.addEventListener("updatefound", () => {
      const nw = reg.installing;
      if (!nw) return;
      nw.addEventListener("statechange", () => {
        if (nw.state === "installed" && navigator.serviceWorker.controller) {
          state.swWaiting = nw;
          toast("Nueva versión de Ainsuca disponible (Ajustes → Actualizar)");
          if (state.page === "settings") renderSettings();
        }
      });
    });
  }).catch(() => {});
  navigator.serviceWorker.addEventListener("controllerchange", () => {
    if (!window._ainsucaReloaded) {
      window._ainsucaReloaded = true;
      location.reload();
    }
  });
}

// Carga inicial: i18n del dispositivo → Biblioteca local → Streaming → Radio
if (!window.__AINSUCA_REGION_BLOCKED__) {
  applyStaticI18n();
  restoreSession();
  syncRepeatUi();
  renderLocal();
  refreshLocalFoldersAndTracks();
  setTimeout(() => {
    document.getElementById("splash-screen")?.classList.add("hide");
  }, 520);
}
