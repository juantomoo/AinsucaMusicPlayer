use std::fs;
use std::path::{Path, PathBuf};

use ainsuca_library::{
    EnrichUpdate, LibraryDb, PlaybackEvent, TasteExport, TrackReaction, apply_enrichment_tags,
    build_taste_profile, current_unix_secs, event_weight, hour_bucket_from_unix,
    make_track_uid, suggest_smart_mixes,
};
use ainsuca_online::{
    PluginManifest, default_plugins_dir, download_bytes, fetch_cover_art_archive,
    fetch_deezer_album_tracks, fetch_deezer_artist_detail, fetch_deezer_charts,
    fetch_deezer_playlist, fetch_itunes_cover, fetch_ytdlp_playlist,
    install_plugin_manifest_in, is_plugin_active, list_plugins, parse_deezer_playlist_id,
    remove_plugin_manifest_in, resolve_streaming_audio, resolve_ytdlp_stream,
    search_deezer_universal, search_musicbrainz_recording, search_ytmusic, set_plugin_enabled,
};
use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::json;

use crate::agent_cli::ipc_call;

#[derive(Subcommand)]
pub enum TasteCmd {
    /// Muestra el perfil local de gustos (artistas, géneros, décadas, conteos).
    Summary,
    /// Lista las canciones marcadas como Favoritas (local + streaming).
    Favorites,
    /// Lista las canciones marcadas con Me gusta.
    Liked,
    /// Lista las canciones en No me gusta (excluidas de mixes; disponibles en modo fiesta o para borrar).
    Disliked,
    /// Borra un archivo local marcado en No me gusta (requiere --yes explícito).
    DeleteDisliked {
        track_id: i64,
        #[arg(long)]
        yes: bool,
    },
    /// Genera los mixes inteligentes del momento (excluye No me gusta salvo --party).
    Mix {
        #[arg(long)]
        party: bool,
    },
    /// Exporta reacciones y eventos a JSON para sincronizar entre dispositivos.
    Export { file: PathBuf },
    /// Importa y fusiona reacciones y eventos desde JSON.
    Import { file: PathBuf },
}

#[derive(Subcommand)]
pub enum CatalogCmd {
    /// Tendencias globales (artistas, álbumes, canciones y playlists).
    Charts {
        #[arg(long, default_value_t = 12)]
        limit: usize,
    },
    /// Búsqueda universal agrupada (artistas, álbumes, canciones, playlists).
    Search {
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Perfil completo de artista (top canciones, discografía y relacionados).
    Artist { id: u64 },
    /// Lista completa de canciones de un álbum del catálogo global.
    Album { id: u64 },
    /// Abre una playlist pública del catálogo global por ID o URL.
    Playlist { id_or_url: String },
}

#[derive(Subcommand)]
pub enum PluginsCmd {
    /// Lista plugins integrados y personalizados con estado de compatibilidad.
    List,
    /// Activa un plugin por ID (ej. `yt-dlp`).
    Enable { id: String },
    /// Desactiva un plugin por ID.
    Disable { id: String },
    /// Instala un manifiesto JSON de plugin personalizado en `~/.config/ainsuca/plugins/`.
    Install { manifest_json: PathBuf },
    /// Desinstala un manifiesto de plugin personalizado.
    Remove { id: String },
}

#[derive(Subcommand)]
pub enum YtCmd {
    /// Busca canciones mediante extractor externo opcional.
    Search {
        query: String,
        #[arg(long, default_value_t = 15)]
        limit: usize,
    },
    /// Lista canciones de una playlist pública usando el plugin `yt-dlp`.
    Playlist {
        url: String,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Resuelve URL directa de audio con el plugin `yt-dlp`.
    Resolve { video_id_or_url: String },
}

pub fn handle_react(
    db_path: &Path,
    socket: &Path,
    mode: &str,
    artist_arg: Option<String>,
    title_arg: Option<String>,
    as_json: bool,
) -> Result<()> {
    let (artist, title, album, genre, year, source, stream_url, art, dur_ms) =
        if let (Some(a), Some(t)) = (artist_arg, title_arg) {
            (a, t, String::new(), None, None, "cli".to_string(), None, None, 0u64)
        } else {
            let st = ipc_call(socket, "status", json!({}))
                .context("indica artista y título o mantén abierta ainsuca-desktop")?;
            let now = st.get("now_playing").cloned().unwrap_or(json!({}));
            let a = now.get("artist").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let t = now.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if a.is_empty() && t.is_empty() {
                anyhow::bail!("no hay ninguna canción sonando ahora");
            }
            (
                a,
                t,
                now.get("album").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                None,
                None,
                now.get("source").and_then(|v| v.as_str()).unwrap_or("desktop").to_string(),
                now.get("stream_url").and_then(|v| v.as_str()).map(ToString::to_string),
                now.get("artwork_url").and_then(|v| v.as_str()).map(ToString::to_string),
                now.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(0),
            )
        };

    let db = LibraryDb::open(db_path)?;
    let now_ts = current_unix_secs();
    let uid = make_track_uid(&artist, &title, &source, stream_url.as_deref().unwrap_or(&title));
    let (vote, is_favorite, ev_type) = match mode {
        "favorite" | "fav" => (1, true, "favorite"),
        "like" => (1, false, "like"),
        "dislike" => (-1, false, "dislike"),
        _ => (0, false, "neutral"),
    };
    let rx = TrackReaction {
        track_uid: uid.clone(),
        artist: artist.clone(),
        title: title.clone(),
        album,
        genre: genre.clone(),
        year,
        source,
        stream_url,
        artwork_url: art,
        duration_ms: dur_ms,
        vote,
        is_favorite,
        updated_at: now_ts,
    };
    if mode == "neutral" || mode == "unreact" {
        db.delete_reaction(&uid)?;
    } else {
        db.set_reaction(&rx)?;
        let ev = PlaybackEvent {
            track_uid: uid.clone(),
            artist,
            genre,
            year,
            event_type: ev_type.into(),
            hour_bucket: hour_bucket_from_unix(now_ts, -5),
            weight: event_weight(ev_type),
            ts: now_ts,
        };
        db.record_playback_event(&ev)?;
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&rx)?);
    } else {
        println!("Reacción guardada ({mode}): {} — {}", rx.artist, rx.title);
    }
    Ok(())
}

pub fn handle_taste(db_path: &Path, sub: TasteCmd, as_json: bool) -> Result<()> {
    let mut db = LibraryDb::open(db_path)?;
    let now_ts = current_unix_secs();
    let bucket = hour_bucket_from_unix(now_ts, -5);
    match sub {
        TasteCmd::Summary => {
            let reactions = db.list_reactions("all")?;
            let events = db.list_recent_events(5000)?;
            let profile = build_taste_profile(&reactions, &events, now_ts);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&profile)?);
            } else {
                println!(
                    "Favoritas: {} · Me gustan: {} · No me gusta: {} · Eventos: {}",
                    profile.favorite_count, profile.liked_count, profile.disliked_count, profile.total_events
                );
                if !profile.top_artists.is_empty() {
                    println!(
                        "Top artistas: {}",
                        profile.top_artists.iter().take(6).map(|a| a.label.as_str()).collect::<Vec<_>>().join(", ")
                    );
                }
                if !profile.top_genres.is_empty() {
                    println!(
                        "Top géneros: {}",
                        profile.top_genres.iter().take(6).map(|g| g.label.as_str()).collect::<Vec<_>>().join(", ")
                    );
                }
            }
        }
        TasteCmd::Favorites | TasteCmd::Liked | TasteCmd::Disliked => {
            let filter = match sub {
                TasteCmd::Favorites => "favorites",
                TasteCmd::Liked => "liked",
                _ => "disliked",
            };
            let list = db.list_reactions(filter)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else if list.is_empty() {
                println!("No hay canciones en '{filter}'.");
            } else {
                for r in list {
                    let tag = if r.is_favorite { "♥" } else if r.vote > 0 { "👍" } else { "👎" };
                    println!("{tag} {} — {} [{}]", r.artist, r.title, r.source);
                }
            }
        }
        TasteCmd::DeleteDisliked { track_id, yes } => {
            let all = db.list_tracks(None)?;
            let Some(track) = all.into_iter().find(|t| t.id == track_id) else {
                anyhow::bail!("no se encontró la canción local con id={track_id}");
            };
            let uid = make_track_uid(&track.artist, &track.title, "local", &track.path);
            let is_disliked = track.rating < 0
                || db.get_reaction(&uid)?.is_some_and(|r| r.vote < 0);
            if !is_disliked {
                anyhow::bail!("la canción no está marcada en 'No me gusta'");
            }
            if !yes {
                anyhow::bail!(
                    "confirmación requerida: añade --yes para eliminar '{}' del dispositivo y la DB",
                    track.path
                );
            }
            let p = Path::new(&track.path);
            if p.exists() {
                fs::remove_file(p).with_context(|| format!("no se pudo borrar {}", track.path))?;
            }
            db.delete_track_by_id(track.id)?;
            db.delete_reaction(&uid)?;
            if as_json {
                println!("{}", json!({ "deleted": true, "path": track.path, "id": track.id }));
            } else {
                println!("Eliminada: {}", track.path);
            }
        }
        TasteCmd::Mix { party } => {
            let tracks = db.list_tracks(None)?;
            let reactions = db.list_reactions("all")?;
            let events = db.list_recent_events(5000)?;
            let mixes = suggest_smart_mixes(&tracks, &reactions, &events, now_ts, bucket, party);
            if as_json {
                let data: Vec<_> = mixes
                    .iter()
                    .map(|m| json!({ "name": m.name, "reason": m.reason, "count": m.tracks.len() }))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&data)?);
            } else {
                for m in mixes {
                    println!("• {} ({}) — {}", m.name, m.tracks.len(), m.reason);
                }
            }
        }
        TasteCmd::Export { file } => {
            let data = db.export_taste()?;
            fs::write(&file, serde_json::to_string_pretty(&data)?)?;
            if as_json {
                println!("{}", json!({ "exported": file, "reactions": data.reactions.len(), "events": data.events.len() }));
            } else {
                println!(
                    "Perfil exportado en {}: {} reacciones, {} eventos",
                    file.display(),
                    data.reactions.len(),
                    data.events.len()
                );
            }
        }
        TasteCmd::Import { file } => {
            let raw = fs::read_to_string(&file)?;
            let exp: TasteExport = serde_json::from_str(&raw)?;
            let (rx, ev) = db.import_taste(&exp)?;
            if as_json {
                println!("{}", json!({ "imported_reactions": rx, "imported_events": ev }));
            } else {
                println!("Perfil importado: {rx} reacciones, {ev} eventos nuevos");
            }
        }
    }
    Ok(())
}

pub fn handle_catalog(sub: CatalogCmd, as_json: bool) -> Result<()> {
    match sub {
        CatalogCmd::Charts { limit } => {
            let data = fetch_deezer_charts(limit)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&data)?);
            } else {
                println!("Artistas: {}", data.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "));
                for t in data.tracks.iter().take(10) {
                    println!("  ♪ {} — {}", t.artist, t.title);
                }
                for p in data.playlists.iter().take(6) {
                    println!("  ▤ Playlist [{}] {} ({})", p.id, p.title, p.track_count);
                }
            }
        }
        CatalogCmd::Search { query, limit } => {
            let data = search_deezer_universal(&query, limit)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&data)?);
            } else {
                println!("=== Artistas ({}) ===", data.artists.len());
                for a in &data.artists {
                    println!("  [{}] {}", a.id, a.name);
                }
                println!("=== Álbumes ({}) ===", data.albums.len());
                for a in &data.albums {
                    println!("  [{}] {} — {}", a.id, a.artist, a.title);
                }
                println!("=== Canciones ({}) ===", data.tracks.len());
                for t in &data.tracks {
                    println!("  ♪ {} — {} ({})", t.artist, t.title, t.album);
                }
                println!("=== Playlists ({}) ===", data.playlists.len());
                for p in &data.playlists {
                    println!("  ▤ [{}] {} ({})", p.id, p.title, p.track_count);
                }
            }
        }
        CatalogCmd::Artist { id } => {
            let d = fetch_deezer_artist_detail(id)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&d)?);
            } else {
                println!("{} ({} fans)", d.artist.name, d.artist.fans);
                println!("Top: {}", d.top_tracks.iter().take(8).map(|t| t.title.as_str()).collect::<Vec<_>>().join(", "));
                println!("Álbumes: {}", d.albums.len());
                println!("Relacionados: {}", d.related.iter().take(6).map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "));
            }
        }
        CatalogCmd::Album { id } => {
            let (alb, tracks) = fetch_deezer_album_tracks(id)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "album": alb, "tracks": tracks }))?);
            } else {
                println!("{} — {} ({} canciones)", alb.artist, alb.title, tracks.len());
                for (i, t) in tracks.iter().enumerate() {
                    println!("  {:>2}. {}", i + 1, t.title);
                }
            }
        }
        CatalogCmd::Playlist { id_or_url } => {
            let id = parse_deezer_playlist_id(&id_or_url)
                .context("ID o URL de playlist de catálogo inválido")?;
            let detail = fetch_deezer_playlist(id)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&detail)?);
            } else {
                println!("{} ({} canciones) — {}", detail.playlist.title, detail.tracks.len(), detail.playlist.creator);
                for (i, t) in detail.tracks.iter().enumerate() {
                    println!("  {:>2}. {} — {}", i + 1, t.artist, t.title);
                }
            }
        }
    }
    Ok(())
}

pub fn handle_plugins(sub: PluginsCmd, as_json: bool) -> Result<()> {
    match sub {
        PluginsCmd::List => {
            let list = list_plugins();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for p in list {
                    let st = if p.active {
                        "ACTIVO"
                    } else if !p.compatible {
                        "NO COMPATIBLE"
                    } else if !p.installed {
                        "NO INSTALADO"
                    } else {
                        "DESACTIVADO"
                    };
                    println!("• [{}] {} ({}) — {}", st, p.manifest.name, p.manifest.id, p.manifest.description);
                    if !p.installed {
                        println!("    Instalar: {}", p.manifest.install_hint);
                    }
                }
            }
        }
        PluginsCmd::Enable { id } => {
            set_plugin_enabled(&id, true)?;
            if as_json {
                println!("{}", json!({ "id": id, "enabled": true, "active": is_plugin_active(&id) }));
            } else {
                println!("Plugin '{id}' habilitado (activo={})", is_plugin_active(&id));
            }
        }
        PluginsCmd::Disable { id } => {
            set_plugin_enabled(&id, false)?;
            if as_json {
                println!("{}", json!({ "id": id, "enabled": false, "active": false }));
            } else {
                println!("Plugin '{id}' deshabilitado");
            }
        }
        PluginsCmd::Install { manifest_json } => {
            let raw = fs::read_to_string(&manifest_json)?;
            let manifest: PluginManifest = serde_json::from_str(&raw)?;
            let dest = install_plugin_manifest_in(&default_plugins_dir(), &manifest)?;
            if as_json {
                println!("{}", json!({ "installed": dest, "id": manifest.id }));
            } else {
                println!("Plugin '{}' instalado en {}", manifest.id, dest.display());
            }
        }
        PluginsCmd::Remove { id } => {
            let removed = remove_plugin_manifest_in(&default_plugins_dir(), &id)?;
            if as_json {
                println!("{}", json!({ "id": id, "removed": removed }));
            } else {
                println!("Plugin '{id}': eliminado={removed}");
            }
        }
    }
    Ok(())
}

pub fn handle_yt(sub: YtCmd, as_json: bool) -> Result<()> {
    if !is_plugin_active("yt-dlp") {
        anyhow::bail!("el plugin 'yt-dlp' no está activo o instalado (ejecuta `ainsuca plugins list` y `ainsuca plugins enable yt-dlp`)");
    }
    match sub {
        YtCmd::Search { query, limit } => {
            let items = search_ytmusic(&query, limit)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                for it in items {
                    println!("• {} — {} [{}]", it.artist, it.title, it.id);
                }
            }
        }
        YtCmd::Playlist { url, limit } => {
            let items = fetch_ytdlp_playlist(&url, limit)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                for it in items {
                    println!("• {} — {} [{}]", it.artist, it.title, it.id);
                }
            }
        }
        YtCmd::Resolve { video_id_or_url } => {
            let url = resolve_ytdlp_stream(&video_id_or_url)?;
            if as_json {
                println!("{}", json!({ "stream_url": url }));
            } else {
                println!("{url}");
            }
        }
    }
    Ok(())
}

pub fn handle_resolve(artist: &str, title: &str, duration_ms: Option<u64>, as_json: bool) -> Result<()> {
    let item = resolve_streaming_audio(artist, title, duration_ms)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&item)?);
    } else {
        println!(
            "[{}] {} — {} → {}",
            item.source,
            item.artist,
            item.title,
            item.stream_url.as_deref().unwrap_or("(sin stream)")
        );
    }
    Ok(())
}

pub fn handle_enrich(db_path: &Path, target: &str, overwrite: bool, as_json: bool) -> Result<()> {
    let db = LibraryDb::open(db_path)?;
    let track = if let Ok(id) = target.parse::<i64>() {
        db.list_tracks(None)?.into_iter().find(|t| t.id == id)
    } else {
        db.get_track_by_path(target)?
    };
    let Some(t) = track else {
        anyhow::bail!("canción no encontrada en la biblioteca: {target}");
    };
    let rec = search_musicbrainz_recording(&t.artist, &t.title)?;
    let cover_url = rec
        .release_id
        .as_deref()
        .and_then(fetch_cover_art_archive)
        .or_else(|| fetch_itunes_cover(&rec.artist, rec.album.as_deref().unwrap_or(&rec.title)));
    let cover_bytes = cover_url.as_deref().and_then(|u| download_bytes(u, 4 * 1024 * 1024).ok());
    let res = apply_enrichment_tags(
        Path::new(&t.path),
        &EnrichUpdate {
            title: Some(rec.title.clone()),
            artist: Some(rec.artist.clone()),
            album: rec.album.clone(),
            genre: rec.genre.clone(),
            year: rec.year,
            cover_bytes,
            overwrite,
        },
    )?;
    if as_json {
        println!("{}", json!({
            "path": t.path,
            "mbid": rec.mbid,
            "changed_fields": res.changed_fields,
            "cover_embedded": res.cover_embedded,
            "cover_source": cover_url,
        }));
    } else {
        println!(
            "Enriquecida: {} — campos: {:?}, portada embebida: {}",
            t.path, res.changed_fields, res.cover_embedded
        );
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum UpdateCmd {
    /// Consulta GitHub Releases para comprobar si hay una nueva versión.
    Check {
        #[arg(long, default_value = ainsuca_online::DEFAULT_GITHUB_REPO)]
        repo: String,
    },
    /// Descarga, verifica SHA-256 e instala la última versión en ~/.local/bin.
    Apply {
        #[arg(long, default_value = ainsuca_online::DEFAULT_GITHUB_REPO)]
        repo: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

pub fn handle_update(sub: UpdateCmd, as_json: bool) -> Result<()> {
    match sub {
        UpdateCmd::Check { repo } => {
            let info = ainsuca_online::check_latest_release(&repo, ainsuca_online::CURRENT_VERSION)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else if info.update_available {
                println!(
                    "Actualización disponible: v{} → {} ({})",
                    info.current_version, info.tag, info.release_url
                );
            } else {
                println!(
                    "Ainsuca está al día (v{}). {}",
                    info.current_version, info.notes
                );
            }
        }
        UpdateCmd::Apply { repo, dir } => {
            let info = ainsuca_online::check_latest_release(&repo, ainsuca_online::CURRENT_VERSION)?;
            if !info.update_available {
                if as_json {
                    println!("{}", json!({ "updated": false, "current_version": info.current_version }));
                } else {
                    println!("Ya tienes la última versión (v{}).", info.current_version);
                }
                return Ok(());
            }
            #[cfg(windows)]
            {
                let _ = dir;
                anyhow::bail!(
                    "En Windows descarga el paquete más reciente desde: {}",
                    info.windows_asset_url
                        .as_deref()
                        .or(info.windows_win7_asset_url.as_deref())
                        .unwrap_or(&info.release_url)
                );
            }
            #[cfg(not(windows))]
            {
                let install_dir = dir.unwrap_or_else(|| {
                    std::env::var("HOME")
                        .map(|h| PathBuf::from(h).join(".local/bin"))
                        .unwrap_or_else(|_| PathBuf::from("."))
                });
                let out = ainsuca_online::apply_linux_update(&info, &install_dir)?;
                if as_json {
                    println!("{}", json!({ "updated": true, "version": info.latest_version, "dir": out }));
                } else {
                    println!("Actualizado a {} en {}", info.tag, out.display());
                }
            }
        }
    }
    Ok(())
}
