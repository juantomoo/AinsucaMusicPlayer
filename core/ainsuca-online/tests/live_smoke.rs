use ainsuca_online::{
    ArchiveCategory, AudiusGenre, MusicMp3Category, RadioCategory, fetch_archive_albums,
    fetch_audius_tracks, fetch_hearthis_tracks, fetch_lrclib_lyrics, fetch_musicmp3_album_tracks,
    fetch_musicmp3_catalog, fetch_radio_browser, fetch_somafm_channels,
};

#[test]
#[ignore]
fn live_https_endpoints_all_succeed() {
    let co = fetch_radio_browser(RadioCategory::Colombia, None, 3).expect("Radio Browser CO");
    println!("RadioBrowser CO: {} -> {:?}", co.len(), co.first().map(|s| &s.name));
    assert!(!co.is_empty());

    let world = fetch_radio_browser(RadioCategory::TopWorld, None, 3).expect("Radio Browser World");
    println!("RadioBrowser World: {} -> {:?}", world.len(), world.first().map(|s| &s.name));
    assert!(!world.is_empty());

    let soma = fetch_somafm_channels(None).expect("SomaFM");
    println!("SomaFM: {} -> {:?}", soma.len(), soma.first().map(|s| &s.name));
    assert!(!soma.is_empty());

    let audius = fetch_audius_tracks(AudiusGenre::All, None, 3).expect("Audius");
    println!("Audius: {} -> {:?}", audius.len(), audius.first().map(|s| &s.title));
    assert!(!audius.is_empty());

    let ht = fetch_hearthis_tracks(None, 3).expect("HearThis");
    println!("HearThis: {} -> {:?}", ht.len(), ht.first().map(|s| &s.title));
    assert!(!ht.is_empty());

    let arch = fetch_archive_albums(ArchiveCategory::Netlabels, None, 3).expect("Archive.org");
    println!("Archive.org: {} -> {:?}", arch.len(), arch.first().map(|s| &s.title));
    assert!(!arch.is_empty());

    let m3 = fetch_musicmp3_catalog(MusicMp3Category::Top, None, 3).expect("MusicMP3 Top");
    println!("MusicMP3 Top: {} -> {:?}", m3.len(), m3.first().map(|s| (&s.title, &s.id)));
    assert!(!m3.is_empty());
    let first_alb = &m3[0];
    let tracks = fetch_musicmp3_album_tracks(
        &first_alb.id,
        &first_alb.artist,
        &first_alb.title,
        first_alb.artwork_url.as_deref(),
    )
    .expect("MusicMP3 album tracks");
    println!("MusicMP3 Album tracks: {} -> {:?}", tracks.len(), tracks.first().map(|t| (&t.title, &t.stream_url)));
    assert!(!tracks.is_empty());

    let m3_search = fetch_musicmp3_catalog(MusicMp3Category::Top, Some("abba"), 3).expect("MusicMP3 search");
    println!("MusicMP3 Search: {} -> {:?}", m3_search.len(), m3_search.first().map(|s| (&s.title, &s.stream_url)));
    assert!(!m3_search.is_empty());

    let lrc = fetch_lrclib_lyrics("Dancing Queen", "ABBA").expect("LRCLIB");
    println!("LRCLIB: found={} synced={} cues={}", lrc.found, lrc.synced, lrc.cues.len());
    assert!(lrc.found);
}
