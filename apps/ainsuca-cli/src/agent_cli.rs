use std::fs;
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ainsuca_library::{
    LibraryDb, export_playlist_m3u8, import_playlist_file, normalize_key_part, suggest_playlists,
};
use ainsuca_online::{
    ArchiveCategory, AudiusGenre, MusicMp3Category, RadioCategory, StreamingSource,
    download_file_with_headers, fetch_archive_albums, fetch_archive_tracks, fetch_audius_tracks,
    fetch_discovery_suggestions, fetch_hearthis_tracks, fetch_lrclib_candidates,
    fetch_lrclib_lyrics_with_duration, fetch_musicmp3_album_tracks, fetch_musicmp3_catalog,
    fetch_radio_browser, fetch_rich_media_info, fetch_somafm_channels,
};
use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::{Value, json};

pub fn default_socket_path() -> PathBuf {
    #[cfg(windows)]
    {
        return std::env::temp_dir().join("ainsuca.sock");
    }
    #[cfg(unix)]
    {
        if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
            && !dir.is_empty()
        {
            return PathBuf::from(dir).join("ainsuca.sock");
        }
        let uid = std::env::var("UID")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| "0".into());
        std::env::temp_dir().join(format!("ainsuca-{uid}.sock"))
    }
}

#[cfg(unix)]
pub fn ipc_call(socket: &Path, cmd: &str, args: Value) -> Result<Value> {
    let stream = UnixStream::connect(socket).with_context(|| {
        format!(
            "no se pudo conectar a ainsuca-desktop en {} (¿está abierta la app de escritorio?)",
            socket.display()
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(12)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(12)));
    let mut writer = stream.try_clone()?;
    let payload = json!({ "cmd": cmd, "args": args });
    writeln!(writer, "{payload}")?;
    writer.flush()?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        anyhow::bail!("respuesta vacía desde ainsuca-desktop");
    }
    let resp: Value = serde_json::from_str(&line).context("respuesta JSON inválida del socket IPC")?;
    if resp.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(resp.get("data").cloned().unwrap_or(Value::Null))
    } else {
        let err = resp
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("error desconocido en IPC");
        anyhow::bail!("{err}");
    }
}

#[cfg(not(unix))]
pub fn ipc_call(_socket: &Path, _cmd: &str, _args: Value) -> Result<Value> {
    anyhow::bail!("el control IPC local vía Unix socket solo está disponible en Linux/macOS por ahora")
}

pub fn print_val(val: &Value, as_json: bool) -> Result<()> {
    if as_json {
        println!("{}", serde_json::to_string_pretty(val)?);
    } else {
        println!("{}", serde_json::to_string_pretty(val)?);
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum FoldersCmd {
    /// Lista las carpetas explícitas de la biblioteca local.
    List,
    /// Agrega una carpeta local (sin escanear el resto del dispositivo).
    Add { dir: PathBuf },
    /// Quita una carpeta local de la biblioteca (nunca borra archivos del disco).
    Remove { dir: PathBuf },
    /// Escanea únicamente las carpetas configuradas y limpia referencias externas.
    Scan,
}

pub fn load_music_dirs(db: &LibraryDb) -> Vec<String> {
    let map = db.get_all_settings().unwrap_or_default();
    if let Some(raw) = map.get("paths.music_dirs")
        && let Ok(list) = serde_json::from_str::<Vec<String>>(raw)
    {
        return list
            .into_iter()
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .collect();
    }
    if let Some(single) = map.get("paths.music_dir").filter(|s| !s.trim().is_empty()) {
        return vec![single.clone()];
    }
    Vec::new()
}

pub fn save_music_dirs(db: &mut LibraryDb, dirs: &[String]) -> Result<()> {
    let primary = dirs.first().cloned().unwrap_or_default();
    let json_list = serde_json::to_string(dirs)?;
    db.set_settings_batch(&[
        ("paths.music_dir", primary),
        ("paths.music_dirs", json_list),
    ])?;
    Ok(())
}

pub fn handle_folders(db_path: &Path, sub: FoldersCmd, as_json: bool) -> Result<()> {
    let mut db = LibraryDb::open(db_path)?;
    match sub {
        FoldersCmd::List => {
            let dirs = load_music_dirs(&db);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "folders": dirs }))?);
            } else if dirs.is_empty() {
                println!("No hay carpetas locales configuradas.");
            } else {
                for d in dirs {
                    println!("• {d}");
                }
            }
        }
        FoldersCmd::Add { dir } => {
            if !dir.is_dir() {
                anyhow::bail!("la carpeta no existe: {}", dir.display());
            }
            let canon = dir.canonicalize().unwrap_or(dir);
            let s = canon.to_string_lossy().into_owned();
            let mut dirs = load_music_dirs(&db);
            if !dirs.iter().any(|d| Path::new(d) == canon.as_path()) {
                dirs.push(s.clone());
                save_music_dirs(&mut db, &dirs)?;
            }
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "folders": dirs }))?);
            } else {
                println!("Carpeta agregada: {s}");
            }
        }
        FoldersCmd::Remove { dir } => {
            let mut dirs = load_music_dirs(&db);
            let canon = dir.canonicalize().unwrap_or_else(|_| dir.clone());
            let before = dirs.len();
            dirs.retain(|d| {
                let p = Path::new(d);
                p != dir.as_path() && p != canon.as_path()
            });
            if dirs.len() < before {
                save_music_dirs(&mut db, &dirs)?;
                let removed_refs = db.delete_tracks_under_root(&dir)?
                    + db.delete_tracks_under_root(&canon)?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&json!({ "folders": dirs, "removed_refs": removed_refs }))?);
                } else {
                    println!("Carpeta quitada ({removed_refs} referencias eliminadas de SQLite; archivos intactos).");
                }
            } else if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "folders": dirs, "removed_refs": 0 }))?);
            } else {
                println!("Esa carpeta no estaba configurada.");
            }
        }
        FoldersCmd::Scan => {
            let dirs = load_music_dirs(&db);
            if dirs.is_empty() {
                anyhow::bail!("no hay carpetas locales configuradas (usa 'ainsuca folders add <RUTA>')");
            }
            let roots: Vec<PathBuf> = dirs.iter().map(PathBuf::from).filter(|p| p.is_dir()).collect();
            let pruned_outside = db.delete_tracks_outside_roots(&roots)?;
            let mut added = 0u64;
            let mut skipped = 0u64;
            let mut pruned = pruned_outside as u64;
            for r in &roots {
                let rep = ainsuca_library::scan_directory(&mut db, r, true)?;
                added += rep.added_or_updated;
                skipped += rep.skipped_unchanged;
                pruned += rep.pruned_missing;
            }
            let stats = db.stats()?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({
                    "folders": dirs,
                    "added_or_updated": added,
                    "skipped_unchanged": skipped,
                    "pruned": pruned,
                    "stats": stats,
                }))?);
            } else {
                println!("Escaneo de {} carpeta(s): +{added} act., {skipped} sin cambios, {pruned} limpiadas.", roots.len());
            }
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum QueueCmd {
    /// Lista las canciones en la cola del reproductor de escritorio.
    List,
    /// Añade una canción al final de la cola (por ID, ruta o búsqueda FTS5).
    Add { target: String },
    /// Inserta una canción como siguiente en sonar.
    Next { target: String },
    /// Salta a la posición `index` de la cola.
    Jump { index: usize },
    /// Elimina la posición `index` de la cola.
    Remove { index: usize },
    /// Mueve una canción de `from` a `to`.
    Move { from: usize, to: usize },
    /// Vacía la cola actual.
    Clear,
}

#[derive(Subcommand)]
pub enum PlaylistCmd {
    /// Lista todas las playlists guardadas en SQLite.
    List,
    /// Muestra las canciones de una playlist (por ID o nombre).
    Show { target: String },
    /// Crea una playlist vacía.
    Create {
        name: String,
        #[arg(long)]
        description: Option<String>,
    },
    /// Renombra una playlist.
    Rename { target: String, new_name: String },
    /// Elimina una playlist.
    Delete { target: String },
    /// Añade una pista (ID o búsqueda) a una playlist.
    Add { playlist: String, track: String },
    /// Quita la canción en la posición `index` (0-based).
    Remove { playlist: String, index: usize },
    /// Reordena una pista dentro de la playlist.
    Move {
        playlist: String,
        from: usize,
        to: usize,
    },
    /// Reproduce una playlist en `ainsuca-desktop`.
    Play { target: String },
    /// Importa un archivo `.m3u`, `.m3u8` o `.pls` a SQLite.
    Import { file: PathBuf },
    /// Exporta una playlist a `.m3u8`.
    Export { target: String, out: PathBuf },
    /// Genera sugerencias algorítmicas desde la biblioteca local.
    Suggest,
}

#[derive(Subcommand)]
pub enum RadioCmd {
    /// Lista emisoras de Radio Browser o SomaFM.
    List {
        /// Categoría: colombia, top, somafm, rock, electronic, jazz, salsa, ambient, classical.
        #[arg(long, default_value = "colombia")]
        category: String,
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Reproduce una emisora en `ainsuca-desktop` (URL directa o búsqueda).
    Play {
        target: String,
        #[arg(long)]
        name: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum StreamCmd {
    /// Busca o lista catálogo en MusicMP3, Audius, HearThis o Archive.org.
    Search {
        query: Option<String>,
        /// Fuente: musicmp3, audius, hearthis, archive.
        #[arg(long, default_value = "musicmp3")]
        source: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Lista pistas de un álbum remoto (`musicmp3` o `archive`).
    Album {
        id: String,
        #[arg(long, default_value = "musicmp3")]
        source: String,
        #[arg(long, default_value = "")]
        artist: String,
        #[arg(long, default_value = "")]
        title: String,
    },
    /// Reproduce una URL o primera coincidencia de streaming en `ainsuca-desktop`.
    Play {
        target: String,
        #[arg(long, default_value = "musicmp3")]
        source: String,
    },
    /// Descarga un archivo de audio desde una URL HTTP(S) de streaming.
    Download {
        url: String,
        #[arg(long)]
        dest: PathBuf,
        #[arg(long, default_value = "track")]
        name: String,
        #[arg(long)]
        referer: Option<String>,
        #[arg(long)]
        user_agent: Option<String>,
        /// Escanea e importa automáticamente la carpeta destino a la biblioteca SQLite.
        #[arg(long)]
        import: bool,
    },
}

#[derive(Subcommand)]
pub enum LyricsCmd {
    /// Consulta letra en LRCLIB.
    Get {
        artist: String,
        title: String,
        #[arg(long)]
        duration_secs: Option<u64>,
    },
    /// Lista candidatos en LRCLIB para elegir manualmente.
    Search { query: String },
    /// Lee letra guardada localmente en SQLite.
    Saved { artist: String, title: String },
    /// Guarda una letra local (archivo `.lrc` o `.txt`) en SQLite.
    Set {
        artist: String,
        title: String,
        file: PathBuf,
        #[arg(long, default_value_t = 0)]
        offset_ms: i64,
    },
    /// Elimina letra guardada localmente.
    Delete { artist: String, title: String },
    /// Muestra la letra actualmente cargada en `ainsuca-desktop`.
    Live,
}

fn target_to_json(target: &str) -> Value {
    if let Ok(id) = target.parse::<i64>() {
        json!({ "track_id": id })
    } else if Path::new(target).exists() {
        json!({ "path": target })
    } else {
        json!({ "query": target })
    }
}

pub fn handle_queue(socket: &Path, sub: QueueCmd, as_json: bool) -> Result<()> {
    let data = match sub {
        QueueCmd::List => ipc_call(socket, "queue_list", json!({}))?,
        QueueCmd::Add { target } => ipc_call(socket, "queue_add", target_to_json(&target))?,
        QueueCmd::Next { target } => ipc_call(socket, "queue_play_next", target_to_json(&target))?,
        QueueCmd::Jump { index } => ipc_call(socket, "queue_jump", json!({ "index": index }))?,
        QueueCmd::Remove { index } => ipc_call(socket, "queue_remove", json!({ "index": index }))?,
        QueueCmd::Move { from, to } => ipc_call(socket, "queue_move", json!({ "from": from, "to": to }))?,
        QueueCmd::Clear => ipc_call(socket, "queue_clear", json!({}))?,
    };
    if as_json {
        print_val(&data, true)
    } else {
        print_val(&data, false)
    }
}

fn resolve_playlist(db: &LibraryDb, target: &str) -> Result<ainsuca_library::Playlist> {
    let all = db.list_playlists()?;
    if let Ok(id) = target.parse::<i64>() {
        if let Some(p) = all.iter().find(|p| p.id == id) {
            return Ok(p.clone());
        }
    }
    all.into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(target))
        .with_context(|| format!("playlist no encontrada: '{target}'"))
}

pub fn handle_playlist(db_path: &Path, socket: &Path, sub: PlaylistCmd, as_json: bool) -> Result<()> {
    match sub {
        PlaylistCmd::List => {
            let db = LibraryDb::open(db_path)?;
            let list = db.list_playlists()?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for p in list {
                    println!("{:>3} | {:>4} canciones | {}", p.id, p.track_count, p.name);
                }
            }
        }
        PlaylistCmd::Show { target } => {
            let db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &target)?;
            let tracks = db.get_playlist_tracks(pl.id)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "playlist": pl, "tracks": tracks }))?);
            } else {
                println!("Playlist #{} — {} ({} canciones)", pl.id, pl.name, tracks.len());
                for (i, t) in tracks.iter().enumerate() {
                    println!("  {:>2}. [id={}] {} — {}", i, t.id, t.artist, t.title);
                }
            }
        }
        PlaylistCmd::Create { name, description } => {
            let db = LibraryDb::open(db_path)?;
            let id = db.create_playlist(&name, description.as_deref())?;
            if as_json {
                println!("{}", json!({ "id": id, "name": name }));
            } else {
                println!("Playlist creada: #{id} {name}");
            }
        }
        PlaylistCmd::Rename { target, new_name } => {
            let db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &target)?;
            db.rename_playlist(pl.id, &new_name)?;
            if as_json {
                println!("{}", json!({ "id": pl.id, "name": new_name }));
            } else {
                println!("Renombrada #{} -> {new_name}", pl.id);
            }
        }
        PlaylistCmd::Delete { target } => {
            let db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &target)?;
            db.delete_playlist(pl.id)?;
            if as_json {
                println!("{}", json!({ "deleted": pl.id }));
            } else {
                println!("Eliminada playlist #{} ({})", pl.id, pl.name);
            }
        }
        PlaylistCmd::Add { playlist, track } => {
            let mut db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &playlist)?;
            let tid = if let Ok(id) = track.parse::<i64>() {
                id
            } else {
                db.search(&track, 1)?
                    .into_iter()
                    .next()
                    .with_context(|| format!("sin coincidencia para '{track}'"))?
                    .id
            };
            let added = db.add_track_to_playlist(pl.id, tid)?;
            if as_json {
                println!("{}", json!({ "playlist_id": pl.id, "track_id": tid, "added": added }));
            } else if added {
                println!("Pista {tid} añadida a '{}'", pl.name);
            } else {
                println!("La pista {tid} ya estaba en '{}'", pl.name);
            }
        }
        PlaylistCmd::Remove { playlist, index } => {
            let mut db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &playlist)?;
            db.remove_track_from_playlist(pl.id, index)?;
            if as_json {
                println!("{}", json!({ "playlist_id": pl.id, "removed_index": index }));
            } else {
                println!("Eliminada posición {index} de '{}'", pl.name);
            }
        }
        PlaylistCmd::Move { playlist, from, to } => {
            let mut db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &playlist)?;
            db.move_track_in_playlist(pl.id, from, to)?;
            if as_json {
                println!("{}", json!({ "playlist_id": pl.id, "from": from, "to": to }));
            } else {
                println!("Movida posición {from} -> {to} en '{}'", pl.name);
            }
        }
        PlaylistCmd::Play { target } => {
            let args = if let Ok(id) = target.parse::<i64>() {
                json!({ "id": id })
            } else {
                json!({ "name": target })
            };
            let data = ipc_call(socket, "play_playlist", args)?;
            print_val(&data, as_json)?;
        }
        PlaylistCmd::Import { file } => {
            let mut db = LibraryDb::open(db_path)?;
            let all = db.list_tracks(None)?;
            let imp = import_playlist_file(&file, &all)?;
            let pid = db.create_playlist(&imp.name, Some("Importada vía CLI"))?;
            let added = db.add_tracks_to_playlist(pid, &imp.track_ids)?;
            if as_json {
                println!("{}", json!({ "id": pid, "name": imp.name, "added": added, "skipped": imp.skipped }));
            } else {
                println!("Importada '{}' (#{pid}): {added} pistas ({} omitidas)", imp.name, imp.skipped);
            }
        }
        PlaylistCmd::Export { target, out } => {
            let db = LibraryDb::open(db_path)?;
            let pl = resolve_playlist(&db, &target)?;
            let tracks = db.get_playlist_tracks(pl.id)?;
            export_playlist_m3u8(&out, &pl.name, &tracks)?;
            if as_json {
                println!("{}", json!({ "exported": out.to_string_lossy(), "count": tracks.len() }));
            } else {
                println!("Exportadas {} canciones a {}", tracks.len(), out.display());
            }
        }
        PlaylistCmd::Suggest => {
            let db = LibraryDb::open(db_path)?;
            let all = db.list_tracks(None)?;
            let suggested = suggest_playlists(&all);
            let out: Vec<Value> = suggested
                .into_iter()
                .map(|s| {
                    json!({
                        "name": s.name,
                        "reason": s.reason,
                        "track_count": s.tracks.len(),
                        "tracks": s.tracks,
                    })
                })
                .collect();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                for s in out {
                    println!(
                        "• {} ({} canciones) — {}",
                        s["name"].as_str().unwrap_or(""),
                        s["track_count"],
                        s["reason"].as_str().unwrap_or("")
                    );
                }
            }
        }
    }
    Ok(())
}

fn parse_radio_category(s: &str) -> RadioCategory {
    match s.to_ascii_lowercase().as_str() {
        "top" | "world" | "mundial" => RadioCategory::TopWorld,
        "somafm" => RadioCategory::SomaFm,
        "rock" => RadioCategory::Rock,
        "electronic" | "electronica" => RadioCategory::Electronic,
        "jazz" => RadioCategory::Jazz,
        "salsa" => RadioCategory::Salsa,
        "ambient" => RadioCategory::Ambient,
        "classical" | "clasica" => RadioCategory::Classical,
        _ => RadioCategory::Colombia,
    }
}

pub fn handle_radio(socket: &Path, sub: RadioCmd, as_json: bool) -> Result<()> {
    match sub {
        RadioCmd::List {
            category,
            query,
            limit,
        } => {
            let stations = if category.eq_ignore_ascii_case("somafm") {
                fetch_somafm_channels(query.as_deref())?
            } else {
                fetch_radio_browser(parse_radio_category(&category), query.as_deref(), limit)?
            };
            let slice: Vec<_> = stations.into_iter().take(limit).collect();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&slice)?);
            } else {
                for st in slice {
                    println!("• {} [{} {}k] — {}", st.name, st.codec, st.bitrate_kbps, st.stream_url);
                }
            }
        }
        RadioCmd::Play { target, name } => {
            let data = if target.starts_with("http://") || target.starts_with("https://") {
                ipc_call(
                    socket,
                    "radio_play",
                    json!({ "url": target, "name": name.unwrap_or_else(|| target.clone()) }),
                )?
            } else {
                let st = fetch_radio_browser(RadioCategory::TopWorld, Some(&target), 5)?
                    .into_iter()
                    .next()
                    .with_context(|| format!("sin emisoras para '{target}'"))?;
                ipc_call(
                    socket,
                    "radio_play",
                    json!({ "url": st.stream_url, "name": st.name, "artwork_url": st.artwork_url }),
                )?
            };
            print_val(&data, as_json)?;
        }
    }
    Ok(())
}

fn parse_stream_source(s: &str) -> StreamingSource {
    match s.to_ascii_lowercase().as_str() {
        "audius" => StreamingSource::Audius,
        "hearthis" => StreamingSource::HearThis,
        "archive" | "archive.org" => StreamingSource::Archive,
        _ => StreamingSource::MusicMp3,
    }
}

pub fn handle_stream(db_path: &Path, socket: &Path, sub: StreamCmd, as_json: bool) -> Result<()> {
    match sub {
        StreamCmd::Search {
            query,
            source,
            limit,
        } => {
            let src = parse_stream_source(&source);
            let items = match src {
                StreamingSource::MusicMp3 => {
                    fetch_musicmp3_catalog(MusicMp3Category::Top, query.as_deref(), limit)?
                }
                StreamingSource::Audius => {
                    fetch_audius_tracks(AudiusGenre::All, query.as_deref(), limit)?
                }
                StreamingSource::HearThis => fetch_hearthis_tracks(query.as_deref(), limit)?,
                StreamingSource::Archive => {
                    fetch_archive_albums(ArchiveCategory::Netlabels, query.as_deref(), limit)?
                }
            };
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                for it in items {
                    let url_hint = it.stream_url.as_deref().unwrap_or(it.id.as_str());
                    println!("• [{}] {} — {} | {}", it.source, it.artist, it.title, url_hint);
                }
            }
        }
        StreamCmd::Album {
            id,
            source,
            artist,
            title,
        } => {
            let tracks = if source.eq_ignore_ascii_case("archive") {
                fetch_archive_tracks(&id)?
            } else {
                fetch_musicmp3_album_tracks(&id, &artist, &title, None)?
            };
            if as_json {
                println!("{}", serde_json::to_string_pretty(&tracks)?);
            } else {
                for (i, t) in tracks.iter().enumerate() {
                    println!(
                        "{:>2}. {} — {} | {}",
                        i + 1,
                        t.artist,
                        t.title,
                        t.stream_url.as_deref().unwrap_or("")
                    );
                }
            }
        }
        StreamCmd::Play { target, source } => {
            let data = if target.starts_with("http://") || target.starts_with("https://") {
                ipc_call(socket, "stream_play", json!({ "url": target }))?
            } else {
                let src = parse_stream_source(&source);
                let items = match src {
                    StreamingSource::MusicMp3 => {
                        fetch_musicmp3_catalog(MusicMp3Category::Top, Some(&target), 10)?
                    }
                    StreamingSource::Audius => {
                        fetch_audius_tracks(AudiusGenre::All, Some(&target), 10)?
                    }
                    StreamingSource::HearThis => fetch_hearthis_tracks(Some(&target), 10)?,
                    StreamingSource::Archive => {
                        fetch_archive_albums(ArchiveCategory::Netlabels, Some(&target), 10)?
                    }
                };
                let first = items
                    .into_iter()
                    .find(|i| i.stream_url.is_some())
                    .with_context(|| format!("sin pistas reproducibles para '{target}'"))?;
                ipc_call(
                    socket,
                    "stream_play",
                    json!({
                        "url": first.stream_url,
                        "title": first.title,
                        "artist": first.artist,
                        "album": first.meta,
                        "source": first.source,
                        "artwork_url": first.artwork_url,
                        "duration_ms": first.duration_ms,
                        "referer": first.referer,
                        "user_agent": first.user_agent,
                    }),
                )?
            };
            print_val(&data, as_json)?;
        }
        StreamCmd::Download {
            url,
            dest,
            name,
            referer,
            user_agent,
            import,
        } => {
            let (path, bytes) = download_file_with_headers(
                &url,
                &dest,
                &name,
                referer.as_deref(),
                user_agent.as_deref(),
                180 * 1024 * 1024,
            )?;
            let mut imported = false;
            if import {
                let mut db = LibraryDb::open(db_path)?;
                if let Some(parent) = path.parent() {
                    ainsuca_library::scan_directory(&mut db, parent, false)?;
                    imported = true;
                }
            }
            if as_json {
                println!(
                    "{}",
                    json!({ "path": path.to_string_lossy(), "bytes": bytes, "imported": imported })
                );
            } else if imported {
                println!("Descargado e importado a biblioteca ({bytes} bytes): {}", path.display());
            } else {
                println!("Descargado ({bytes} bytes): {}", path.display());
            }
        }
    }
    Ok(())
}

pub fn handle_lyrics(db_path: &Path, socket: &Path, sub: LyricsCmd, as_json: bool) -> Result<()> {
    match sub {
        LyricsCmd::Get {
            artist,
            title,
            duration_secs,
        } => {
            let res = fetch_lrclib_lyrics_with_duration(&title, &artist, duration_secs)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else if !res.found {
                println!("Sin letra para {artist} — {title}");
            } else if !res.raw_lrc.is_empty() {
                println!("{}", res.raw_lrc);
            } else {
                println!("{}", res.plain_lines.join("\n"));
            }
        }
        LyricsCmd::Search { query } => {
            let cands = fetch_lrclib_candidates(&query)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&cands)?);
            } else {
                for c in cands {
                    println!(
                        "• {} — {} [{}] ({:?}s)",
                        c.matched_artist,
                        c.matched_title,
                        if c.synced { "SYNC" } else { "PLANA" },
                        c.duration_secs
                    );
                }
            }
        }
        LyricsCmd::Saved { artist, title } => {
            let db = LibraryDb::open(db_path)?;
            let key = format!("{}::{}", normalize_key_part(&artist), normalize_key_part(&title));
            let saved = db.load_lyrics(&key)?;
            if as_json {
                println!("{}", json!({ "key": key, "saved": saved.map(|(raw, off, src)| json!({"raw": raw, "offset_ms": off, "source": src})) }));
            } else if let Some((raw, off, src)) = saved {
                println!("# source={src} offset_ms={off}\n{raw}");
            } else {
                println!("No hay letra guardada para {artist} — {title}");
            }
        }
        LyricsCmd::Set {
            artist,
            title,
            file,
            offset_ms,
        } => {
            let raw = fs::read_to_string(&file)?;
            let db = LibraryDb::open(db_path)?;
            let key = format!("{}::{}", normalize_key_part(&artist), normalize_key_part(&title));
            db.save_lyrics(&key, &raw, offset_ms, "cli")?;
            if as_json {
                println!("{}", json!({ "saved": true, "key": key, "offset_ms": offset_ms }));
            } else {
                println!("Letra guardada para '{key}' (offset={offset_ms}ms)");
            }
        }
        LyricsCmd::Delete { artist, title } => {
            let db = LibraryDb::open(db_path)?;
            let key = format!("{}::{}", normalize_key_part(&artist), normalize_key_part(&title));
            db.delete_lyrics(&key)?;
            if as_json {
                println!("{}", json!({ "deleted": key }));
            } else {
                println!("Letra eliminada para '{key}'");
            }
        }
        LyricsCmd::Live => {
            let data = ipc_call(socket, "lyrics_get", json!({}))?;
            print_val(&data, as_json)?;
        }
    }
    Ok(())
}

pub fn handle_info(artist: &str, album: &str, as_json: bool) -> Result<()> {
    let info = fetch_rich_media_info(artist, album);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&info)?);
    } else {
        println!("Artista: {}", info.artist_name);
        if let Some(ref u) = info.artist_image_url {
            println!("Foto artista: {u}");
        }
        if let Some(ref bio) = info.artist_bio {
            println!("\n{bio}");
        }
        if !info.album_title.is_empty() {
            println!("\nÁlbum: {}", info.album_title);
        }
        if let Some(ref s) = info.album_summary {
            println!("{s}");
        }
    }
    Ok(())
}

pub fn handle_discover(seeds: &[String], as_json: bool) -> Result<()> {
    let data = fetch_discovery_suggestions(seeds);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&data)?);
    } else {
        println!("Basado en: {}", data.seed_label);
        println!("Artistas: {}", data.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "));
        for al in &data.albums {
            println!("  Álbum: {} — {}", al.artist, al.title);
        }
        for tr in &data.tracks {
            println!("  Canción: {} — {}", tr.artist, tr.title);
        }
    }
    Ok(())
}

pub fn parse_toggle_arg(raw: Option<&str>) -> Option<bool> {
    match raw.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("on") | Some("true") | Some("1") | Some("yes") => Some(true),
        Some("off") | Some("false") | Some("0") | Some("no") => Some(false),
        _ => None,
    }
}

pub fn parse_seek_arg(raw: &str) -> Result<Value> {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('+') {
        let secs: i64 = rest.parse().context("segundos de salto inválidos")?;
        Ok(json!({ "delta_ms": secs * 1000 }))
    } else if let Some(rest) = s.strip_prefix('-') {
        let secs: i64 = rest.parse().context("segundos de salto inválidos")?;
        Ok(json!({ "delta_ms": -secs * 1000 }))
    } else {
        let secs: u64 = s.parse().context("posición en segundos inválida")?;
        Ok(json!({ "pos_ms": secs * 1000 }))
    }
}
