// Motor local de reacciones (Favorito, Me gusta, No me gusta), perfil de gustos y sincronización JSON
// Compatible con `ainsuca-taste.json` de Ainsuca Linux/CLI.

const KEY = "ainsuca.taste";

export function normKey(s) {
  return String(s || "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

export function makeTrackUid(item) {
  const a = normKey(item?.artist);
  const t = normKey(item?.title);
  if (a && t) return `meta:${a}::${t}`;
  const src = normKey(item?.source || (item?.isLive ? "radio" : item?.isLocal ? "local" : "stream"));
  const fallback = normKey(item?.url || item?.title || "track");
  return `src:${src}:${fallback}`;
}

export function loadTaste() {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return { version: 1, reactions: [], events: [] };
    const parsed = JSON.parse(raw);
    return {
      version: 1,
      reactions: Array.isArray(parsed.reactions) ? parsed.reactions : [],
      events: Array.isArray(parsed.events) ? parsed.events : [],
    };
  } catch {
    return { version: 1, reactions: [], events: [] };
  }
}

export function saveTaste(data) {
  try {
    localStorage.setItem(KEY, JSON.stringify({
      version: 1,
      reactions: data.reactions.slice(0, 2000),
      events: data.events.slice(-2000),
    }));
  } catch { /* quota */ }
}

export function getReaction(data, item) {
  if (!item) return null;
  const uid = makeTrackUid(item);
  return data.reactions.find((r) => r.track_uid === uid) || null;
}

export function toggleReaction(data, item, mode) {
  const uid = makeTrackUid(item);
  const prev = data.reactions.find((r) => r.track_uid === uid);
  const now = Math.floor(Date.now() / 1000);
  let vote = 0;
  let isFav = false;
  let evType = "neutral";

  if (mode === "fav") {
    isFav = !(prev && prev.is_favorite);
    vote = isFav ? 1 : 0;
    evType = isFav ? "favorite" : "neutral";
  } else if (mode === "like") {
    const next = !(prev && prev.vote === 1 && !prev.is_favorite);
    vote = next ? 1 : 0;
    isFav = false;
    evType = next ? "like" : "neutral";
  } else if (mode === "dislike") {
    const next = !(prev && prev.vote === -1);
    vote = next ? -1 : 0;
    isFav = false;
    evType = next ? "dislike" : "neutral";
  }

  data.reactions = data.reactions.filter((r) => r.track_uid !== uid);
  let entry = null;
  if (vote !== 0 || isFav) {
    entry = {
      track_uid: uid,
      artist: item.artist || "",
      title: item.title || "",
      album: item.album || "",
      genre: item.genre || null,
      year: item.year || null,
      source: item.isLive ? "radio" : item.isLocal ? "local" : (item.source || "stream"),
      stream_url: item.isLocal ? null : (item.url || null),
      artwork_url: item.art || null,
      duration_ms: Math.round((item.duration || 0) * 1000),
      vote,
      is_favorite: isFav,
      updated_at: now,
    };
    data.reactions.unshift(entry);
    const weight = evType === "favorite" ? 4 : evType === "like" ? 2 : -6;
    const h = new Date().getHours();
    const bucket = h < 6 ? 0 : h < 12 ? 1 : h < 18 ? 2 : 3;
    data.events.push({
      track_uid: uid,
      artist: item.artist || "",
      genre: item.genre || null,
      year: item.year || null,
      event_type: evType,
      hour_bucket: bucket,
      weight,
      ts: now,
    });
  }
  saveTaste(data);
  return entry;
}

export function clearReactionByUid(data, uid) {
  data.reactions = data.reactions.filter((r) => r.track_uid !== uid);
  saveTaste(data);
}

export function isDisliked(data, item) {
  const rx = getReaction(data, item);
  return Boolean(rx && rx.vote < 0);
}

export function summarizeTaste(data) {
  const artistScores = new Map();
  for (const r of data.reactions) {
    const w = r.is_favorite ? 4 : r.vote > 0 ? 2 : -4;
    if (r.artist) artistScores.set(r.artist, (artistScores.get(r.artist) || 0) + w);
  }
  const topArtists = Array.from(artistScores.entries())
    .filter(([, s]) => s > 0)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 6)
    .map(([a]) => a);
  return {
    favorites: data.reactions.filter((r) => r.is_favorite),
    liked: data.reactions.filter((r) => r.vote > 0),
    disliked: data.reactions.filter((r) => r.vote < 0),
    topArtists,
    eventsCount: data.events.length,
  };
}

export function exportTasteJson(data) {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = "ainsuca-taste.json";
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function mergeTasteJson(current, incoming) {
  const byUid = new Map(current.reactions.map((r) => [r.track_uid, r]));
  let rxCount = 0;
  for (const r of Array.isArray(incoming.reactions) ? incoming.reactions : []) {
    if (!r || !r.track_uid) continue;
    const prev = byUid.get(r.track_uid);
    if (!prev || (r.updated_at || 0) >= (prev.updated_at || 0)) {
      byUid.set(r.track_uid, r);
      rxCount++;
    }
  }
  current.reactions = Array.from(byUid.values());
  const seenEv = new Set(current.events.map((e) => `${e.track_uid}|${e.event_type}|${e.ts}`));
  let evCount = 0;
  for (const e of Array.isArray(incoming.events) ? incoming.events : []) {
    const k = `${e.track_uid}|${e.event_type}|${e.ts}`;
    if (!seenEv.has(k)) {
      seenEv.add(k);
      current.events.push(e);
      evCount++;
    }
  }
  saveTaste(current);
  return { rxCount, evCount };
}
