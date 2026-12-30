use std::collections::HashMap;
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::duplicates::normalize_key_part;
use crate::error::{LibraryError, Result};
use crate::model::{
    AlbumSummary, ArtistSummary, FormatCount, LibraryStats, PlaybackEvent, Playlist, TasteExport,
    Track, TrackInput, TrackReaction,
};

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS tracks (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    path               TEXT    NOT NULL UNIQUE,
    title              TEXT    NOT NULL,
    artist             TEXT    NOT NULL,
    album              TEXT    NOT NULL,
    album_artist       TEXT,
    genre              TEXT,
    year               INTEGER,
    track_number       INTEGER,
    disc_number        INTEGER,
    duration_ms        INTEGER NOT NULL DEFAULT 0,
    bitrate_kbps       INTEGER,
    sample_rate_hz     INTEGER,
    channels           INTEGER,
    format             TEXT    NOT NULL,
    file_size          INTEGER NOT NULL,
    mtime_secs         INTEGER NOT NULL,
    cover_path         TEXT,
    has_embedded_cover INTEGER NOT NULL DEFAULT 0,
    mood_path          TEXT,
    rg_track_gain_db   REAL,
    rg_track_peak      REAL,
    rg_album_gain_db   REAL,
    rg_album_peak      REAL,
    play_count         INTEGER NOT NULL DEFAULT 0,
    rating             INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
CREATE INDEX IF NOT EXISTS idx_tracks_album  ON tracks(album);
CREATE INDEX IF NOT EXISTS idx_tracks_format ON tracks(format);

CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
    title,
    artist,
    album,
    genre,
    path,
    content='tracks',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS tracks_ai AFTER INSERT ON tracks BEGIN
    INSERT INTO tracks_fts(rowid, title, artist, album, genre, path)
    VALUES (new.id, new.title, new.artist, new.album, COALESCE(new.genre, ''), new.path);
END;

CREATE TRIGGER IF NOT EXISTS tracks_ad AFTER DELETE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, genre, path)
    VALUES ('delete', old.id, old.title, old.artist, old.album, COALESCE(old.genre, ''), old.path);
END;

CREATE TRIGGER IF NOT EXISTS tracks_au AFTER UPDATE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, genre, path)
    VALUES ('delete', old.id, old.title, old.artist, old.album, COALESCE(old.genre, ''), old.path);
    INSERT INTO tracks_fts(rowid, title, artist, album, genre, path)
    VALUES (new.id, new.title, new.artist, new.album, COALESCE(new.genre, ''), new.path);
END;

CREATE TABLE IF NOT EXISTS playlists (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL UNIQUE,
    description TEXT,
    party_mode  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    playlist_id INTEGER NOT NULL,
    position    INTEGER NOT NULL,
    track_id    INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, position),
    FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
    FOREIGN KEY (track_id)    REFERENCES tracks(id)    ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS saved_lyrics (
    track_key  TEXT    PRIMARY KEY,
    raw_text   TEXT    NOT NULL,
    offset_ms  INTEGER NOT NULL DEFAULT 0,
    source     TEXT    NOT NULL DEFAULT 'user'
);

CREATE TABLE IF NOT EXISTS track_reactions (
    track_uid   TEXT    PRIMARY KEY,
    artist      TEXT    NOT NULL,
    title       TEXT    NOT NULL,
    album       TEXT    NOT NULL DEFAULT '',
    genre       TEXT,
    year        INTEGER,
    source      TEXT    NOT NULL DEFAULT 'local',
    stream_url  TEXT,
    artwork_url TEXT,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    vote        INTEGER NOT NULL DEFAULT 0,
    is_favorite INTEGER NOT NULL DEFAULT 0,
    updated_at  INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_reactions_vote ON track_reactions(vote);
CREATE INDEX IF NOT EXISTS idx_reactions_fav  ON track_reactions(is_favorite);

CREATE TABLE IF NOT EXISTS playback_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    track_uid   TEXT    NOT NULL,
    artist      TEXT    NOT NULL DEFAULT '',
    genre       TEXT,
    year        INTEGER,
    event_type  TEXT    NOT NULL,
    hour_bucket INTEGER NOT NULL DEFAULT 0,
    weight      REAL    NOT NULL DEFAULT 0.0,
    ts          INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_events_ts   ON playback_events(ts);
CREATE INDEX IF NOT EXISTS idx_events_uid  ON playback_events(track_uid);

CREATE TABLE IF NOT EXISTS app_settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

const TRACK_COLUMNS: &str = "id, path, title, artist, album, album_artist, genre, year, \
    track_number, disc_number, duration_ms, bitrate_kbps, sample_rate_hz, channels, format, \
    file_size, mtime_secs, cover_path, has_embedded_cover, mood_path, rg_track_gain_db, \
    rg_track_peak, rg_album_gain_db, rg_album_peak, play_count, rating";

pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| LibraryError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(SCHEMA_SQL)?;
        // Deduplica entradas heredadas antes de asegurar unicidad `(playlist_id, track_id)`.
        let _ = conn.execute(
            "DELETE FROM playlist_tracks WHERE rowid NOT IN (\
                SELECT MIN(rowid) FROM playlist_tracks GROUP BY playlist_id, track_id\
             )",
            [],
        );
        let _ = conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_playlist_tracks_unique \
             ON playlist_tracks(playlist_id, track_id)",
            [],
        );
        // Migración segura para bases previas sin columna `party_mode`.
        let _ = conn.execute(
            "ALTER TABLE playlists ADD COLUMN party_mode INTEGER NOT NULL DEFAULT 0",
            [],
        );
        Ok(Self { conn })
    }

    pub fn existing_fingerprints(&self) -> Result<HashMap<String, (u64, i64)>> {
        let mut stmt = self.conn.prepare("SELECT path, file_size, mtime_secs FROM tracks")?;
        let rows = stmt.query_map([], |row| {
            let path: String = row.get(0)?;
            let size: i64 = row.get(1)?;
            let mtime: i64 = row.get(2)?;
            Ok((path, (size.max(0) as u64, mtime)))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (p, fp) = row?;
            map.insert(p, fp);
        }
        Ok(map)
    }

    pub fn upsert_tracks(&mut self, tracks: &[TrackInput]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO tracks (
                    path, title, artist, album, album_artist, genre, year,
                    track_number, disc_number, duration_ms, bitrate_kbps,
                    sample_rate_hz, channels, format, file_size, mtime_secs,
                    cover_path, has_embedded_cover, mood_path, rg_track_gain_db,
                    rg_track_peak, rg_album_gain_db, rg_album_peak
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11,
                    ?12, ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20,
                    ?21, ?22, ?23
                )
                ON CONFLICT(path) DO UPDATE SET
                    title = excluded.title,
                    artist = excluded.artist,
                    album = excluded.album,
                    album_artist = excluded.album_artist,
                    genre = excluded.genre,
                    year = excluded.year,
                    track_number = excluded.track_number,
                    disc_number = excluded.disc_number,
                    duration_ms = excluded.duration_ms,
                    bitrate_kbps = excluded.bitrate_kbps,
                    sample_rate_hz = excluded.sample_rate_hz,
                    channels = excluded.channels,
                    format = excluded.format,
                    file_size = excluded.file_size,
                    mtime_secs = excluded.mtime_secs,
                    cover_path = excluded.cover_path,
                    has_embedded_cover = excluded.has_embedded_cover,
                    mood_path = excluded.mood_path,
                    rg_track_gain_db = COALESCE(excluded.rg_track_gain_db, tracks.rg_track_gain_db),
                    rg_track_peak = COALESCE(excluded.rg_track_peak, tracks.rg_track_peak),
                    rg_album_gain_db = COALESCE(excluded.rg_album_gain_db, tracks.rg_album_gain_db),
                    rg_album_peak = COALESCE(excluded.rg_album_peak, tracks.rg_album_peak)",
            )?;
            for t in tracks {
                stmt.execute(params![
                    t.path,
                    t.title,
                    t.artist,
                    t.album,
                    t.album_artist,
                    t.genre,
                    t.year,
                    t.track_number,
                    t.disc_number,
                    t.duration_ms as i64,
                    t.bitrate_kbps,
                    t.sample_rate_hz,
                    t.channels,
                    t.format,
                    t.file_size as i64,
                    t.mtime_secs,
                    t.cover_path,
                    if t.has_embedded_cover { 1i64 } else { 0i64 },
                    t.mood_path,
                    t.rg_track_gain_db,
                    t.rg_track_peak,
                    t.rg_album_gain_db,
                    t.rg_album_peak,
                ])?;
            }
        }
        tx.commit()?;
        Ok(tracks.len())
    }

    pub fn delete_paths(&mut self, paths: &[String]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut deleted = 0usize;
        {
            let mut stmt = tx.prepare_cached("DELETE FROM tracks WHERE path = ?1")?;
            for p in paths {
                deleted += stmt.execute(params![p])?;
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn list_all_paths(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT path FROM tracks")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Elimina de SQLite únicamente las referencias de pistas dentro de `root` (nunca borra archivos).
    pub fn delete_tracks_under_root(&mut self, root: &Path) -> Result<usize> {
        let all = self.list_all_paths()?;
        let victims: Vec<String> = all
            .into_iter()
            .filter(|p| Path::new(p).starts_with(root))
            .collect();
        if victims.is_empty() {
            return Ok(0);
        }
        self.delete_paths(&victims)
    }

    /// Elimina de SQLite referencias de pistas que no pertenezcan a ninguna carpeta en `roots`.
    pub fn delete_tracks_outside_roots(&mut self, roots: &[std::path::PathBuf]) -> Result<usize> {
        let all = self.list_all_paths()?;
        let victims: Vec<String> = all
            .into_iter()
            .filter(|p| {
                let path = Path::new(p);
                !roots.iter().any(|r| path.starts_with(r))
            })
            .collect();
        if victims.is_empty() {
            return Ok(0);
        }
        self.delete_paths(&victims)
    }

    pub fn get_track_by_path(&self, path: &str) -> Result<Option<Track>> {
        let sql = format!("SELECT {TRACK_COLUMNS} FROM tracks WHERE path = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        stmt.query_row(params![path], row_to_track)
            .optional()
            .map_err(Into::into)
    }

    /// Búsqueda FTS5 segura con prefijo e insensibilidad a tildes (`unicode61 remove_diacritics 2`).
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Track>> {
        let Some(fts_query) = sanitize_fts_query(query) else {
            return Ok(Vec::new());
        };
        let sql = format!(
            "SELECT {} FROM tracks t \
             JOIN tracks_fts f ON f.rowid = t.id \
             WHERE tracks_fts MATCH ?1 \
             ORDER BY bm25(tracks_fts, 4.0, 3.0, 2.0, 1.0, 0.5) \
             LIMIT ?2",
            TRACK_COLUMNS
                .split(", ")
                .map(|c| format!("t.{c}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![fts_query, limit as i64], row_to_track)?;
        let mut tracks = Vec::new();
        for row in rows {
            tracks.push(row?);
        }
        Ok(tracks)
    }

    pub fn list_top_tracks(&self, limit: usize) -> Result<Vec<Track>> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks \
             ORDER BY play_count DESC, (mood_path IS NOT NULL) DESC, \
             (format = 'flac') DESC, title COLLATE NOCASE ASC LIMIT ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![limit as i64], row_to_track)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn list_tracks(&self, limit: Option<usize>) -> Result<Vec<Track>> {
        let sql = match limit {
            Some(lim) => format!(
                "SELECT {TRACK_COLUMNS} FROM tracks \
                 ORDER BY artist COLLATE NOCASE ASC, album COLLATE NOCASE ASC, \
                 COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC, \
                 title COLLATE NOCASE ASC LIMIT {lim}"
            ),
            None => format!(
                "SELECT {TRACK_COLUMNS} FROM tracks \
                 ORDER BY artist COLLATE NOCASE ASC, album COLLATE NOCASE ASC, \
                 COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC, \
                 title COLLATE NOCASE ASC"
            ),
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_track)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn tracks_for_replaygain(
        &self,
        only_missing: bool,
        limit: Option<usize>,
    ) -> Result<Vec<(i64, String)>> {
        let where_clause = if only_missing {
            "WHERE rg_track_gain_db IS NULL OR rg_track_peak IS NULL"
        } else {
            ""
        };
        let limit_clause = match limit {
            Some(lim) => format!("LIMIT {lim}"),
            None => String::new(),
        };
        let sql = format!("SELECT id, path FROM tracks {where_clause} ORDER BY id ASC {limit_clause}");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn update_replaygain_batch(&mut self, entries: &[(i64, f64, f64)]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut updated = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE tracks SET rg_track_gain_db = ?1, rg_track_peak = ?2 WHERE id = ?3",
            )?;
            for &(id, gain_db, peak) in entries {
                updated += stmt.execute(params![gain_db, peak, id])?;
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    pub fn save_lyrics(
        &self,
        track_key: &str,
        raw_text: &str,
        offset_ms: i64,
        source: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO saved_lyrics (track_key, raw_text, offset_ms, source) \
             VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(track_key) DO UPDATE SET \
               raw_text = excluded.raw_text, \
               offset_ms = excluded.offset_ms, \
               source = excluded.source",
            params![track_key, raw_text, offset_ms, source],
        )?;
        Ok(())
    }

    pub fn load_lyrics(&self, track_key: &str) -> Result<Option<(String, i64, String)>> {
        self.conn
            .query_row(
                "SELECT raw_text, offset_ms, source FROM saved_lyrics WHERE track_key = ?1",
                params![track_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn delete_lyrics(&self, track_key: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM saved_lyrics WHERE track_key = ?1",
            params![track_key],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn set_settings_batch(&mut self, pairs: &[(&str, String)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            for (k, v) in pairs {
                stmt.execute(params![k, v])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_all_settings(&self) -> Result<HashMap<String, String>> {
        let mut stmt = self.conn.prepare("SELECT key, value FROM app_settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut map = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    pub fn increment_play_count(&self, track_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE tracks SET play_count = play_count + 1 WHERE id = ?1",
            params![track_id],
        )?;
        Ok(())
    }

    pub fn list_albums(&self, query: Option<&str>) -> Result<Vec<AlbumSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT
                album,
                COALESCE(album_artist, MIN(artist)) AS display_artist,
                MAX(year) AS yr,
                COUNT(*) AS cnt,
                COALESCE(SUM(duration_ms), 0) AS dur,
                MIN(path) AS rep_path,
                MAX(cover_path) AS ext_cover,
                MAX(has_embedded_cover) AS emb,
                MIN(format) AS fmt
             FROM tracks
             GROUP BY album, COALESCE(album_artist, artist)
             ORDER BY album COLLATE NOCASE ASC, display_artist COLLATE NOCASE ASC",
        )?;
        let filter = query
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty());
        let rows = stmt.query_map([], |r| {
            Ok(AlbumSummary {
                album: r.get(0)?,
                artist: r.get(1)?,
                year: r.get(2)?,
                track_count: r.get::<_, i64>(3)? as u64,
                duration_ms: r.get::<_, i64>(4)? as u64,
                representative_path: r.get(5)?,
                cover_path: r.get(6)?,
                has_embedded_cover: r.get::<_, i64>(7)? != 0,
                format: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            let a = row?;
            if let Some(ref f) = filter
                && !a.album.to_lowercase().contains(f)
                && !a.artist.to_lowercase().contains(f)
            {
                continue;
            }
            out.push(a);
        }
        Ok(out)
    }

    pub fn list_tracks_by_album(&self, album: &str, artist: &str) -> Result<Vec<Track>> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks \
             WHERE album = ?1 AND COALESCE(album_artist, artist) = ?2 \
             ORDER BY COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC, title COLLATE NOCASE ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![album, artist], row_to_track)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn list_artist_summaries(&self, query: Option<&str>) -> Result<Vec<ArtistSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT artist, COUNT(*) AS cnt, COUNT(DISTINCT album) AS alb, COALESCE(SUM(duration_ms), 0) AS dur \
             FROM tracks GROUP BY artist ORDER BY artist COLLATE NOCASE ASC",
        )?;
        let filter = query
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty());
        let rows = stmt.query_map([], |r| {
            Ok(ArtistSummary {
                artist: r.get(0)?,
                track_count: r.get::<_, i64>(1)? as u64,
                album_count: r.get::<_, i64>(2)? as u64,
                duration_ms: r.get::<_, i64>(3)? as u64,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            let a = row?;
            if let Some(ref f) = filter
                && !a.artist.to_lowercase().contains(f)
            {
                continue;
            }
            out.push(a);
        }
        Ok(out)
    }

    pub fn list_tracks_by_artist(&self, artist: &str) -> Result<Vec<Track>> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks \
             WHERE artist = ?1 \
             ORDER BY album COLLATE NOCASE ASC, COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC, title COLLATE NOCASE ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![artist], row_to_track)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn list_artists(&self, limit: usize) -> Result<Vec<(String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT artist, COUNT(*) as cnt FROM tracks \
             GROUP BY artist ORDER BY cnt DESC, artist COLLATE NOCASE ASC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn stats(&self) -> Result<LibraryStats> {
        let (
            total_tracks,
            total_artists,
            total_albums,
            total_duration_ms,
            total_size_bytes,
            with_embedded_cover,
            with_external_cover,
            with_moodbar,
            with_replaygain,
        ) = self.conn.query_row(
            "SELECT
                COUNT(*),
                COUNT(DISTINCT artist),
                COUNT(DISTINCT album),
                COALESCE(SUM(duration_ms), 0),
                COALESCE(SUM(file_size), 0),
                COALESCE(SUM(CASE WHEN has_embedded_cover = 1 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN cover_path IS NOT NULL THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN mood_path IS NOT NULL THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN rg_track_gain_db IS NOT NULL THEN 1 ELSE 0 END), 0)
             FROM tracks",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)? as u64,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, i64>(2)? as u64,
                    r.get::<_, i64>(3)? as u64,
                    r.get::<_, i64>(4)? as u64,
                    r.get::<_, i64>(5)? as u64,
                    r.get::<_, i64>(6)? as u64,
                    r.get::<_, i64>(7)? as u64,
                    r.get::<_, i64>(8)? as u64,
                ))
            },
        )?;

        let mut stmt = self.conn.prepare(
            "SELECT format, COUNT(*) as cnt FROM tracks GROUP BY format ORDER BY cnt DESC",
        )?;
        let formats = stmt
            .query_map([], |r| {
                Ok(FormatCount {
                    format: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(LibraryStats {
            total_tracks,
            total_artists,
            total_albums,
            total_duration_ms,
            total_size_bytes,
            with_embedded_cover,
            with_external_cover,
            with_moodbar,
            with_replaygain,
            formats,
        })
    }

    pub fn create_playlist(&self, name: &str, description: Option<&str>) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO playlists (name, description) VALUES (?1, ?2)",
            params![name, description],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_playlist(&self, playlist_id: i64, new_name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE playlists SET name = ?1 WHERE id = ?2",
            params![new_name, playlist_id],
        )?;
        Ok(())
    }

    pub fn delete_playlist(&self, playlist_id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])?;
        Ok(())
    }

    pub fn add_track_to_playlist(&mut self, playlist_id: i64, track_id: i64) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let next_pos: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )?;
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO playlist_tracks (playlist_id, position, track_id) VALUES (?1, ?2, ?3)",
            params![playlist_id, next_pos, track_id],
        )?;
        tx.commit()?;
        Ok(inserted > 0)
    }

    pub fn add_tracks_to_playlist(&mut self, playlist_id: i64, track_ids: &[i64]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut next_pos: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )?;
        let mut added = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, position, track_id) VALUES (?1, ?2, ?3)",
            )?;
            for &tid in track_ids {
                if stmt.execute(params![playlist_id, next_pos, tid])? > 0 {
                    next_pos += 1;
                    added += 1;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn replace_playlist_tracks(&mut self, playlist_id: i64, track_ids: &[i64]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, position, track_id) VALUES (?1, ?2, ?3)",
            )?;
            let mut pos = 0i64;
            for &tid in track_ids {
                if stmt.execute(params![playlist_id, pos, tid])? > 0 {
                    pos += 1;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_playlist_tracks(&self, playlist_id: i64) -> Result<Vec<Track>> {
        let cols = TRACK_COLUMNS
            .split(", ")
            .map(|c| format!("t.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {cols} FROM playlist_tracks pt \
             JOIN tracks t ON t.id = pt.track_id \
             WHERE pt.playlist_id = ?1 \
             ORDER BY pt.position ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![playlist_id], row_to_track)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn remove_track_from_playlist(&mut self, playlist_id: i64, position: usize) -> Result<()> {
        let ids: Vec<i64> = self
            .get_playlist_tracks(playlist_id)?
            .into_iter()
            .enumerate()
            .filter(|(i, _)| *i != position)
            .map(|(_, t)| t.id)
            .collect();
        self.replace_playlist_tracks(playlist_id, &ids)
    }

    pub fn move_track_in_playlist(
        &mut self,
        playlist_id: i64,
        from_pos: usize,
        to_pos: usize,
    ) -> Result<()> {
        let mut ids: Vec<i64> = self
            .get_playlist_tracks(playlist_id)?
            .into_iter()
            .map(|t| t.id)
            .collect();
        if from_pos >= ids.len() || to_pos >= ids.len() || from_pos == to_pos {
            return Ok(());
        }
        let item = ids.remove(from_pos);
        ids.insert(to_pos, item);
        self.replace_playlist_tracks(playlist_id, &ids)
    }

    pub fn list_playlists(&self) -> Result<Vec<Playlist>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.description, COUNT(pt.track_id), COALESCE(p.party_mode, 0) \
             FROM playlists p LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id \
             GROUP BY p.id ORDER BY p.name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                track_count: r.get::<_, i64>(3)? as u64,
                party_mode: r.get::<_, i64>(4)? != 0,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn set_playlist_party_mode(&self, playlist_id: i64, enabled: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE playlists SET party_mode = ?1 WHERE id = ?2",
            params![if enabled { 1i64 } else { 0i64 }, playlist_id],
        )?;
        Ok(())
    }

    pub fn delete_track_by_id(&self, track_id: i64) -> Result<usize> {
        let n = self
            .conn
            .execute("DELETE FROM tracks WHERE id = ?1", params![track_id])?;
        Ok(n)
    }

    pub fn set_reaction(&self, reaction: &TrackReaction) -> Result<()> {
        let mut vote = reaction.vote.clamp(-1, 1);
        let is_fav = if reaction.is_favorite {
            vote = 1;
            true
        } else {
            false
        };
        self.conn.execute(
            "INSERT INTO track_reactions \
                (track_uid, artist, title, album, genre, year, source, stream_url, artwork_url, duration_ms, vote, is_favorite, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) \
             ON CONFLICT(track_uid) DO UPDATE SET \
                artist = excluded.artist, \
                title = excluded.title, \
                album = CASE WHEN excluded.album != '' THEN excluded.album ELSE track_reactions.album END, \
                genre = COALESCE(excluded.genre, track_reactions.genre), \
                year = COALESCE(excluded.year, track_reactions.year), \
                source = excluded.source, \
                stream_url = COALESCE(excluded.stream_url, track_reactions.stream_url), \
                artwork_url = COALESCE(excluded.artwork_url, track_reactions.artwork_url), \
                duration_ms = CASE WHEN excluded.duration_ms > 0 THEN excluded.duration_ms ELSE track_reactions.duration_ms END, \
                vote = excluded.vote, \
                is_favorite = excluded.is_favorite, \
                updated_at = excluded.updated_at",
            params![
                reaction.track_uid,
                reaction.artist,
                reaction.title,
                reaction.album,
                reaction.genre,
                reaction.year,
                reaction.source,
                reaction.stream_url,
                reaction.artwork_url,
                reaction.duration_ms as i64,
                vote,
                if is_fav { 1i64 } else { 0i64 },
                reaction.updated_at,
            ],
        )?;
        // Sincroniza `tracks.rating` (-1, 0, 1, 2) en pistas locales que coincidan por artista + título.
        let rating = if is_fav { 2 } else { vote };
        let norm_a = normalize_key_part(&reaction.artist);
        let norm_t = normalize_key_part(&reaction.title);
        if !norm_a.is_empty() && !norm_t.is_empty() {
            let mut stmt = self
                .conn
                .prepare("SELECT id, artist, title FROM tracks WHERE lower(title) = lower(?1) OR lower(artist) = lower(?2)")?;
            let matching_ids: Vec<i64> = stmt
                .query_map(params![reaction.title, reaction.artist], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .filter_map(|res| res.ok())
                .filter(|(_, a, t)| {
                    normalize_key_part(a) == norm_a && normalize_key_part(t) == norm_t
                })
                .map(|(id, _, _)| id)
                .collect();
            drop(stmt);
            for tid in matching_ids {
                let _ = self.conn.execute(
                    "UPDATE tracks SET rating = ?1 WHERE id = ?2",
                    params![rating, tid],
                );
            }
        }
        Ok(())
    }

    pub fn get_reaction(&self, track_uid: &str) -> Result<Option<TrackReaction>> {
        self.conn
            .query_row(
                "SELECT track_uid, artist, title, album, genre, year, source, stream_url, \
                        artwork_url, duration_ms, vote, is_favorite, updated_at \
                 FROM track_reactions WHERE track_uid = ?1",
                params![track_uid],
                row_to_reaction,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn delete_reaction(&self, track_uid: &str) -> Result<()> {
        if let Some(prev) = self.get_reaction(track_uid)? {
            let mut neutral = prev;
            neutral.vote = 0;
            neutral.is_favorite = false;
            self.set_reaction(&neutral)?;
        }
        self.conn.execute(
            "DELETE FROM track_reactions WHERE track_uid = ?1",
            params![track_uid],
        )?;
        Ok(())
    }

    /// Lista reacciones según filtro: `"favorites"`, `"liked"`, `"disliked"` o `"all"`.
    pub fn list_reactions(&self, filter: &str) -> Result<Vec<TrackReaction>> {
        let where_clause = match filter {
            "favorites" | "fav" => "WHERE is_favorite = 1",
            "liked" | "like" => "WHERE vote = 1",
            "disliked" | "dislike" => "WHERE vote = -1",
            _ => "",
        };
        let sql = format!(
            "SELECT track_uid, artist, title, album, genre, year, source, stream_url, \
                    artwork_url, duration_ms, vote, is_favorite, updated_at \
             FROM track_reactions {where_clause} \
             ORDER BY updated_at DESC, artist COLLATE NOCASE ASC, title COLLATE NOCASE ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_reaction)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn record_playback_event(&self, ev: &PlaybackEvent) -> Result<()> {
        self.conn.execute(
            "INSERT INTO playback_events \
                (track_uid, artist, genre, year, event_type, hour_bucket, weight, ts) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                ev.track_uid,
                ev.artist,
                ev.genre,
                ev.year,
                ev.event_type,
                ev.hour_bucket.clamp(0, 3),
                ev.weight,
                ev.ts,
            ],
        )?;
        // Mantiene acotado el histórico a los últimos 20.000 eventos.
        let _ = self.conn.execute(
            "DELETE FROM playback_events WHERE id NOT IN \
             (SELECT id FROM playback_events ORDER BY id DESC LIMIT 20000)",
            [],
        );
        Ok(())
    }

    pub fn list_recent_events(&self, limit: usize) -> Result<Vec<PlaybackEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT track_uid, artist, genre, year, event_type, hour_bucket, weight, ts \
             FROM playback_events ORDER BY ts DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.max(1) as i64], |r| {
            Ok(PlaybackEvent {
                track_uid: r.get(0)?,
                artist: r.get(1)?,
                genre: r.get(2)?,
                year: r.get(3)?,
                event_type: r.get(4)?,
                hour_bucket: r.get(5)?,
                weight: r.get(6)?,
                ts: r.get(7)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn export_taste(&self) -> Result<TasteExport> {
        Ok(TasteExport {
            version: 1,
            reactions: self.list_reactions("all")?,
            events: self.list_recent_events(5000)?,
        })
    }

    pub fn import_taste(&mut self, export: &TasteExport) -> Result<(usize, usize)> {
        let mut imported_reactions = 0usize;
        for r in &export.reactions {
            let should_apply = match self.get_reaction(&r.track_uid)? {
                Some(existing) => r.updated_at >= existing.updated_at,
                None => true,
            };
            if should_apply {
                self.set_reaction(r)?;
                imported_reactions += 1;
            }
        }
        let mut existing_keys = std::collections::HashSet::new();
        for ev in self.list_recent_events(5000)? {
            existing_keys.insert((ev.track_uid, ev.event_type, ev.ts));
        }
        let mut imported_events = 0usize;
        for ev in &export.events {
            let k = (ev.track_uid.clone(), ev.event_type.clone(), ev.ts);
            if existing_keys.insert(k) {
                self.record_playback_event(ev)?;
                imported_events += 1;
            }
        }
        Ok((imported_reactions, imported_events))
    }
}

/// Construye un identificador universal normalizado compartido entre biblioteca local,
/// descargas y streaming para que los votos/favoritos viajen con la canción.
pub fn make_track_uid(artist: &str, title: &str, fallback_source: &str, fallback_id: &str) -> String {
    let a = normalize_key_part(artist);
    let t = normalize_key_part(title);
    if !a.is_empty() && !t.is_empty() {
        format!("meta:{a}::{t}")
    } else {
        format!(
            "src:{}:{}",
            normalize_key_part(fallback_source),
            fallback_id.trim().to_lowercase()
        )
    }
}

fn row_to_reaction(r: &Row<'_>) -> rusqlite::Result<TrackReaction> {
    Ok(TrackReaction {
        track_uid: r.get(0)?,
        artist: r.get(1)?,
        title: r.get(2)?,
        album: r.get(3)?,
        genre: r.get(4)?,
        year: r.get(5)?,
        source: r.get(6)?,
        stream_url: r.get(7)?,
        artwork_url: r.get(8)?,
        duration_ms: r.get::<_, i64>(9)?.max(0) as u64,
        vote: r.get(10)?,
        is_favorite: r.get::<_, i64>(11)? != 0,
        updated_at: r.get(12)?,
    })
}

fn row_to_track(row: &Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        genre: row.get(6)?,
        year: row.get(7)?,
        track_number: row.get(8)?,
        disc_number: row.get(9)?,
        duration_ms: row.get::<_, i64>(10)? as u64,
        bitrate_kbps: row.get(11)?,
        sample_rate_hz: row.get(12)?,
        channels: row.get(13)?,
        format: row.get(14)?,
        file_size: row.get::<_, i64>(15)? as u64,
        mtime_secs: row.get(16)?,
        cover_path: row.get(17)?,
        has_embedded_cover: row.get::<_, i64>(18)? != 0,
        mood_path: row.get(19)?,
        rg_track_gain_db: row.get(20)?,
        rg_track_peak: row.get(21)?,
        rg_album_gain_db: row.get(22)?,
        rg_album_peak: row.get(23)?,
        play_count: row.get::<_, i64>(24)? as u64,
        rating: row.get(25)?,
    })
}

fn sanitize_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(path: &str, title: &str, artist: &str, album: &str) -> TrackInput {
        TrackInput {
            path: path.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            album_artist: None,
            genre: Some("Rock".to_string()),
            year: Some(1992),
            track_number: Some(1),
            disc_number: Some(1),
            duration_ms: 215_000,
            bitrate_kbps: Some(900),
            sample_rate_hz: Some(44_100),
            channels: Some(2),
            format: "flac".to_string(),
            file_size: 25_000_000,
            mtime_secs: 1_700_000_000,
            cover_path: None,
            has_embedded_cover: true,
            mood_path: Some("/Music/.test.mood".to_string()),
            rg_track_gain_db: Some(-4.5),
            rg_track_peak: Some(0.95),
            rg_album_gain_db: None,
            rg_album_peak: None,
        }
    }

    #[test]
    fn fts5_search_handles_diacritics_and_punctuation() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let tracks = vec![
            sample_track("/a.flac", "Canción de Amor", "Charly García", "Yendo de la cama"),
            sample_track("/b.mp3", "Voices Carry", "'Til Tuesday", "Voices Carry"),
        ];
        db.upsert_tracks(&tracks).unwrap();

        let r1 = db.search("garcia cancion", 10).unwrap();
        assert_eq!(r1.len(), 1);
        assert_eq!(r1[0].artist, "Charly García");

        let r2 = db.search("'til (voices) - carry", 10).unwrap();
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].title, "Voices Carry");

        let stats = db.stats().unwrap();
        assert_eq!(stats.total_tracks, 2);
        assert_eq!(stats.with_moodbar, 2);
        assert_eq!(stats.with_replaygain, 2);
    }

    #[test]
    fn playlist_and_upsert_update_cleanly() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let mut t = sample_track("/c.flac", "Original", "Artista", "Álbum");
        db.upsert_tracks(&[t.clone()]).unwrap();
        t.title = "Actualizado".to_string();
        db.upsert_tracks(&[t]).unwrap();

        let found = db.search("Actualizado", 5).unwrap();
        assert_eq!(found.len(), 1);
        assert!(db.search("Original", 5).unwrap().is_empty());

        let pid = db.create_playlist("Favoritas", Some("Prueba")).unwrap();
        db.add_track_to_playlist(pid, found[0].id).unwrap();
        let pls = db.list_playlists().unwrap();
        assert_eq!(pls[0].track_count, 1);

        db.rename_playlist(pid, "Joyas").unwrap();
        assert_eq!(db.list_playlists().unwrap()[0].name, "Joyas");

        let t2 = sample_track("/d.flac", "Segunda", "Artista", "Álbum");
        db.upsert_tracks(&[t2]).unwrap();
        let s2 = db.get_track_by_path("/d.flac").unwrap().unwrap();
        db.add_track_to_playlist(pid, s2.id).unwrap();
        assert_eq!(db.get_playlist_tracks(pid).unwrap().len(), 2);

        db.move_track_in_playlist(pid, 1, 0).unwrap();
        assert_eq!(db.get_playlist_tracks(pid).unwrap()[0].title, "Segunda");

        db.remove_track_from_playlist(pid, 0).unwrap();
        assert_eq!(db.get_playlist_tracks(pid).unwrap().len(), 1);

        db.set_setting("theme", "oled").unwrap();
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some("oled"));

        db.delete_playlist(pid).unwrap();
        assert!(db.list_playlists().unwrap().is_empty());
    }

    #[test]
    fn reactions_events_party_mode_and_taste_roundtrip() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let t = sample_track("/party.flac", "Fiesta", "Invitado", "Hits");
        db.upsert_tracks(&[t]).unwrap();
        let uid = make_track_uid("Invitado", "Fiesta", "local", "/party.flac");
        let r = TrackReaction {
            track_uid: uid.clone(),
            artist: "Invitado".into(),
            title: "Fiesta".into(),
            album: "Hits".into(),
            genre: Some("Pop".into()),
            year: Some(2020),
            source: "streaming".into(),
            stream_url: Some("https://example.com/a.mp3".into()),
            artwork_url: None,
            duration_ms: 215_000,
            vote: -1,
            is_favorite: false,
            updated_at: 100,
        };
        db.set_reaction(&r).unwrap();
        assert_eq!(db.get_track_by_path("/party.flac").unwrap().unwrap().rating, -1);
        assert_eq!(db.list_reactions("disliked").unwrap().len(), 1);

        let pid = db.create_playlist("Fiesta de amigos", None).unwrap();
        db.set_playlist_party_mode(pid, true).unwrap();
        assert!(db.list_playlists().unwrap().iter().any(|p| p.id == pid && p.party_mode));

        let exported = db.export_taste().unwrap();
        let mut db2 = LibraryDb::open_in_memory().unwrap();
        let (rx, _ev) = db2.import_taste(&exported).unwrap();
        assert_eq!(rx, 1);
        assert_eq!(db2.list_reactions("disliked").unwrap()[0].track_uid, uid);
    }
}
