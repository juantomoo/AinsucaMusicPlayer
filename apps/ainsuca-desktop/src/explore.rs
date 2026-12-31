use iced::widget::{button, column, container, row, scrollable, space, text};
use iced::{Alignment, Element, Length};

use ainsuca_library::TrackReaction;

use crate::icons::{Icon, icon};
use crate::{AinsucaApp, Message, format_ms, theme, truncate};

impl AinsucaApp {
    /// Botones limpios ♥ Favorito, 👍 Me gusta y 👎 No me gusta para la pista actual o una fila.
    pub(crate) fn view_reaction_buttons(
        &self,
        uid: &str,
        compact: bool,
        on_fav: Message,
        on_like: Message,
        on_dislike: Message,
    ) -> Element<'_, Message> {
        let rx = self.reactions_map.get(uid);
        let is_fav = rx.is_some_and(|r| r.is_favorite);
        let vote = rx.map(|r| r.vote).unwrap_or(0);
        let sz = if compact { 14.0 } else { 16.0 };
        let pad = if compact { 5 } else { 7 };

        row![
            crate::widgets::tip(
                button(icon(
                    if is_fav { Icon::HeartFilled } else { Icon::Heart },
                    sz,
                    if is_fav {
                        theme::ACCENT_CORAL
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(pad)
                .style(theme::ghost_icon_button_style)
                .on_press(on_fav),
                crate::i18n::t("tip.fav"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(icon(
                    Icon::ThumbsUp,
                    sz,
                    if vote > 0 {
                        theme::ACCENT_EMERALD
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(pad)
                .style(theme::ghost_icon_button_style)
                .on_press(on_like),
                crate::i18n::t("tip.like"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(icon(
                    Icon::ThumbsDown,
                    sz,
                    if vote < 0 {
                        theme::ACCENT_CORAL
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(pad)
                .style(theme::ghost_icon_button_style)
                .on_press(on_dislike),
                crate::i18n::t("tip.dislike"),
                iced::widget::tooltip::Position::Top,
            ),
        ]
        .spacing(if compact { 2 } else { 6 })
        .align_y(Alignment::Center)
        .into()
    }

    /// Tarjeta de Ajustes con el perfil local de escucha + exportación/importación JSON.
    pub(crate) fn view_taste_settings_card(&self, is_mobile: bool) -> Element<'_, Message> {
        let p = &self.taste_profile;
        let top_art = if p.top_artists.is_empty() {
            "Aún sin suficientes señales (marca ♥, 👍 o escucha canciones)".to_string()
        } else {
            p.top_artists
                .iter()
                .take(6)
                .map(|a| a.label.as_str())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let top_gen = if p.top_genres.is_empty() {
            "—".to_string()
        } else {
            p.top_genres
                .iter()
                .take(6)
                .map(|g| g.label.as_str())
                .collect::<Vec<_>>()
                .join(" · ")
        };

        let toggles = row![
            crate::widgets::tip(
                button(
                    text(if self.ui_settings.skip_on_dislike {
                        crate::i18n::t("settings.skip_dislike_on")
                    } else {
                        crate::i18n::t("settings.skip_dislike_off")
                    })
                    .size(theme::fs(11.5))
                )
                .padding([6, 12])
                .style(theme::toggle_pill_style(self.ui_settings.skip_on_dislike))
                .on_press(Message::ToggleSkipOnDislike),
                crate::i18n::t("tip.skip_dislike"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(
                    text(if self.ui_settings.party_mode_mix {
                        crate::i18n::t("settings.party_mix_on")
                    } else {
                        crate::i18n::t("settings.party_mix_off")
                    })
                    .size(theme::fs(11.5))
                )
                .padding([6, 12])
                .style(theme::toggle_pill_style(self.ui_settings.party_mode_mix))
                .on_press(Message::TogglePartyModeMix),
                crate::i18n::t("tip.party_mix"),
                iced::widget::tooltip::Position::Top,
            ),
        ]
        .spacing(8);

        let export_row = row![
            crate::widgets::tip(
                button(
                    row![
                        icon(Icon::Export, 13.0, theme::TEXT_PRIMARY),
                        text(crate::i18n::t("settings.export_taste")).size(theme::fs(11.5)),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding([6, 12])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::ExportTasteProfile),
                crate::i18n::t("tip.export_taste"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(
                    row![
                        icon(Icon::Refresh, 13.0, theme::TEXT_PRIMARY),
                        text(crate::i18n::t("settings.recalc_taste")).size(theme::fs(11.5)),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding([6, 12])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::RefreshTaste),
                crate::i18n::t("tip.recalc_taste"),
                iced::widget::tooltip::Position::Top,
            ),
        ]
        .spacing(8);

        let actions: Element<'_, Message> = if is_mobile {
            column![
                scrollable(toggles).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden()
                )),
                export_row,
            ]
            .spacing(8)
            .into()
        } else {
            row![toggles, space::horizontal().width(Length::Fill), export_row]
                .align_y(Alignment::Center)
                .into()
        };

        container(
            column![
                text(crate::i18n::t("settings.taste_title"))
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_PRIMARY),
                text(format!(
                    "Favoritas: {} · Me gustan: {} · No me gusta: {} · Eventos: {}",
                    p.favorite_count, p.liked_count, p.disliked_count, p.total_events
                ))
                .size(theme::fs(12.0))
                .color(theme::accent_light()),
                text(format!("Artistas afines: {top_art}"))
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_SECONDARY),
                text(format!("Géneros afines: {top_gen}"))
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_SECONDARY),
                text("Las canciones en «No me gusta» se saltan en mixes automáticos, pero siguen disponibles para tus playlists en Modo fiesta o para borrarlas manualmente.")
                    .size(theme::fs(11.0))
                    .color(theme::TEXT_MUTED),
                actions,
            ]
            .spacing(8),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style)
        .into()
    }

    /// Tarjeta de gestión modular de plugins opcionales (ej. `yt-dlp`, SoundCloud, MusicBrainz).
    pub(crate) fn view_plugins_settings_card(&self) -> Element<'_, Message> {
        let mut rows = column![].spacing(8);
        for pl in &self.plugins_list {
            let status_txt = if pl.active {
                "ACTIVO"
            } else if !pl.compatible {
                "NO COMPATIBLE"
            } else if !pl.installed {
                "NO INSTALADO"
            } else {
                "DESACTIVADO"
            };
            let status_color = if pl.active {
                theme::ACCENT_EMERALD
            } else if !pl.compatible || !pl.installed {
                theme::ACCENT_CORAL
            } else {
                theme::TEXT_MUTED
            };
            let toggle_label = if pl.enabled { "Desactivar" } else { "Activar" };
            rows = rows.push(
                container(
                    row![
                        column![
                            row![
                                text(&pl.manifest.name)
                                    .size(theme::fs(13.0))
                                    .color(theme::TEXT_PRIMARY),
                                container(text(status_txt).size(9.5).color(status_color))
                                    .padding([2, 7])
                                    .style(theme::pill_container_style(status_color)),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(&pl.manifest.description)
                                .size(theme::fs(11.0))
                                .color(theme::TEXT_SECONDARY),
                            text(if pl.installed {
                                pl.binary_path
                                    .as_deref()
                                    .map(|bp| format!("Binario: {bp}"))
                                    .unwrap_or_else(|| "Integrado (cero descargas extra)".into())
                            } else {
                                format!("Instalar aparte: {}", pl.manifest.install_hint)
                            })
                            .size(theme::fs(10.5))
                            .color(theme::TEXT_MUTED),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        crate::widgets::tip(
                            button(text(toggle_label).size(theme::fs(11.5)))
                                .padding([6, 12])
                                .style(theme::toggle_pill_style(pl.enabled))
                                .on_press(Message::TogglePlugin {
                                    id: pl.manifest.id.clone(),
                                    enabled: !pl.enabled,
                                }),
                            crate::i18n::t("tip.plugin_toggle"),
                            iced::widget::tooltip::Position::Left,
                        ),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([10, 12])
                .style(theme::info_drawer_style),
            );
        }

        container(
            column![
                row![
                    icon(Icon::Plug, 16.0, theme::accent_light()),
                    text(crate::i18n::t("settings.plugins_title"))
                        .size(theme::fs(15.0))
                        .color(theme::TEXT_PRIMARY),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text("Instala o activa solo lo que necesites en este dispositivo (ej. `yt-dlp` en Linux sin inflar la app).")
                    .size(theme::fs(11.0))
                    .color(theme::TEXT_MUTED),
                rows,
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style)
        .into()
    }

    /// Sección compacta de listas dinámicas de reacciones (`Favoritas` y `No me gusta`)
    /// dentro de `Cola → Playlists`.
    pub(crate) fn view_reaction_lists_panel(&self, is_mobile: bool) -> Element<'_, Message> {
        let favs: Vec<&TrackReaction> = self
            .reactions_map
            .values()
            .filter(|r| r.is_favorite)
            .collect();
        let disliked: Vec<&TrackReaction> = self
            .reactions_map
            .values()
            .filter(|r| r.vote < 0)
            .collect();

        let mut fav_col = column![].spacing(4);
        if favs.is_empty() {
            fav_col = fav_col.push(
                text("Pulsa ♥ en cualquier canción local o de streaming para añadirla aquí.")
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_MUTED),
            );
        } else {
            for r in favs.iter().take(12) {
                fav_col = fav_col.push(
                    row![
                        button(
                            row![
                                icon(Icon::HeartFilled, 12.0, theme::ACCENT_CORAL),
                                text(truncate(&format!("{} — {}", r.artist, r.title), if is_mobile { 28 } else { 52 }))
                                    .size(theme::fs(12.0))
                                    .width(Length::Fill),
                                text(&r.source).size(10).color(theme::TEXT_MUTED),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([6, 8])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::PlayReactionTrack((*r).clone())),
                    ]
                    .align_y(Alignment::Center),
                );
            }
        }

        let mut dis_col = column![].spacing(4);
        if disliked.is_empty() {
            dis_col = dis_col.push(
                text("Sin canciones en «No me gusta». Las que marques aquí se saltan en mixes automáticos, pero siguen disponibles para playlists de Modo fiesta.")
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_MUTED),
            );
        } else {
            for r in disliked.iter().take(15) {
                let confirming = self.confirm_delete_disliked_uid.as_deref() == Some(r.track_uid.as_str());
                let action_el: Element<'_, Message> = if confirming {
                    row![
                        button(text("Cancelar").size(10.5))
                            .padding([4, 8])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::CancelDeleteDisliked),
                        button(text("Borrar archivo").size(10.5))
                            .padding([4, 8])
                            .style(theme::toggle_pill_style(true))
                            .on_press(Message::ConfirmDeleteDisliked(r.track_uid.clone())),
                    ]
                    .spacing(4)
                    .into()
                } else {
                    row![
                        button(text("Quitar").size(10.5))
                            .padding([4, 8])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::ClearReaction(r.track_uid.clone())),
                        button(icon(Icon::Trash, 13.0, theme::ACCENT_CORAL))
                            .padding(5)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::RequestDeleteDisliked(r.track_uid.clone())),
                    ]
                    .spacing(4)
                    .into()
                };
                dis_col = dis_col.push(
                    row![
                        icon(Icon::ThumbsDown, 12.0, theme::ACCENT_CORAL),
                        text(truncate(&format!("{} — {}", r.artist, r.title), if is_mobile { 20 } else { 42 }))
                            .size(theme::fs(12.0))
                            .color(theme::TEXT_SECONDARY)
                            .width(Length::Fill),
                        action_el,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
        }

        let fav_card = container(
            column![
                row![
                    icon(Icon::HeartFilled, 14.0, theme::ACCENT_CORAL),
                    text(format!("Favoritas ({})", favs.len()))
                        .size(theme::fs(13.5))
                        .color(theme::TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                fav_col,
            ]
            .spacing(6),
        )
        .padding(12)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        let dis_card = container(
            column![
                row![
                    icon(Icon::ThumbsDown, 14.0, theme::ACCENT_CORAL),
                    text(format!("No me gusta ({})", disliked.len()))
                        .size(theme::fs(13.5))
                        .color(theme::TEXT_PRIMARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                dis_col,
            ]
            .spacing(6),
        )
        .padding(12)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        if is_mobile {
            column![fav_card, dis_card].spacing(10).into()
        } else {
            row![fav_card, dis_card].spacing(12).into()
        }
    }

    /// Vista del catálogo universal Deezer (charts, búsqueda agrupada, artista, álbum y playlist)
    /// integrada dentro de `Stream → Explorar`.
    pub(crate) fn view_catalog_explore(&self, is_mobile: bool) -> Element<'_, Message> {
        let mut out = column![].spacing(12);

        if self.catalog_loading {
            return container(
                text("Cargando catálogo musical…")
                    .size(theme::fs(14.5))
                    .color(theme::accent_light()),
            )
            .padding(28)
            .into();
        }
        if let Some(ref err) = self.catalog_error {
            return container(
                text(format!("Error en catálogo: {err}"))
                    .size(theme::fs(13.0))
                    .color(theme::ACCENT_CORAL),
            )
            .padding(16)
            .style(theme::bento_card_style)
            .into();
        }

        if let Some(ref art) = self.catalog_artist_detail {
            out = out.push(
                button(
                    row![
                        icon(Icon::ArrowLeft, 14.0, theme::TEXT_PRIMARY),
                        text("Volver al catálogo").size(theme::fs(12.0)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::CloseCatalogDetail),
            );
            let art_key = format!("dzart:{}", art.artist.id);
            out = out.push(
                container(
                    row![
                        self.cover_element(
                            art.artist.image_url.as_ref().map(|_| art_key.as_str()),
                            &art.artist.name,
                            if is_mobile { 74.0 } else { 112.0 },
                            18.0,
                        ),
                        column![
                            text("ARTISTA · CATÁLOGO GLOBAL")
                                .size(10)
                                .color(theme::accent_light()),
                            text(&art.artist.name)
                                .size(theme::fs(if is_mobile { 20.0 } else { 26.0 }))
                                .color(theme::TEXT_PRIMARY),
                            text(format!(
                                "{} fans · {} álbumes",
                                art.artist.fans,
                                art.albums.len()
                            ))
                            .size(theme::fs(12.0))
                            .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(4),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::hero_card_style),
            );
            out = out.push(
                text("Canciones populares")
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_PRIMARY),
            );
            for (i, t) in art.top_tracks.iter().take(15).enumerate() {
                out = out.push(
                    row![
                        button(
                            row![
                                text(format!("{:>2}", i + 1))
                                    .size(11.5)
                                    .width(24)
                                    .color(theme::TEXT_MUTED),
                                text(truncate(&t.title, if is_mobile { 22 } else { 46 }))
                                    .size(theme::fs(13.0))
                                    .width(Length::Fill),
                                text(format_ms(t.duration_ms))
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::PlayCatalogTrackInList {
                            tracks: art.top_tracks.clone(),
                            index: i,
                        }),
                        button(icon(Icon::Download, 14.0, theme::TEXT_SECONDARY))
                            .padding(7)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenCatalogTrackDownloadModal(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
            if !art.albums.is_empty() {
                out = out.push(
                    text("Discografía")
                        .size(theme::fs(15.0))
                        .color(theme::TEXT_PRIMARY),
                );
                let mut alb_row = row![].spacing(10);
                for al in art.albums.iter().take(12) {
                    let k = format!("dzalb:{}", al.id);
                    alb_row = alb_row.push(
                        button(
                            column![
                                self.cover_element(
                                    al.cover_url.as_ref().map(|_| k.as_str()),
                                    &al.title,
                                    110.0,
                                    12.0
                                ),
                                text(truncate(&al.title, 16))
                                    .size(11.5)
                                    .color(theme::TEXT_PRIMARY),
                                row![
                                    text(al.release_date.as_deref().unwrap_or(&al.record_type))
                                        .size(10)
                                        .color(theme::TEXT_MUTED)
                                        .width(Length::Fill),
                                    button(icon(Icon::Download, 12.5, theme::TEXT_SECONDARY))
                                        .padding(3)
                                        .style(theme::ghost_icon_button_style)
                                        .on_press(Message::OpenCatalogAlbumDownloadModal(al.clone())),
                                ]
                                .align_y(Alignment::Center),
                            ]
                            .spacing(4)
                            .width(110),
                        )
                        .padding(6)
                        .style(theme::media_card_button_style)
                        .on_press(Message::OpenCatalogAlbum(al.id)),
                    );
                }
                out = out.push(scrollable(alb_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )));
            }
            if !art.related.is_empty() {
                out = out.push(
                    text("Artistas relacionados")
                        .size(theme::fs(15.0))
                        .color(theme::TEXT_PRIMARY),
                );
                let mut rel_row = row![].spacing(8);
                for r in art.related.iter().take(10) {
                    rel_row = rel_row.push(
                        button(text(&r.name).size(theme::fs(11.5)))
                            .padding([6, 12])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::OpenCatalogArtist(r.id)),
                    );
                }
                out = out.push(scrollable(rel_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )));
            }
            return out.into();
        }

        if let Some((ref alb, ref tracks)) = self.catalog_album_detail {
            out = out.push(
                row![
                    button(
                        row![
                            icon(Icon::ArrowLeft, 14.0, theme::TEXT_PRIMARY),
                            text("Volver al catálogo").size(theme::fs(12.0)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::CloseCatalogDetail),
                    space::horizontal().width(Length::Fill),
                    button(
                        row![
                            icon(Icon::Download, 13.5, theme::INK_ON_LIGHT),
                            text(format!("Descargar álbum ({})", tracks.len()))
                                .size(theme::fs(11.5))
                                .color(theme::INK_ON_LIGHT),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 12])
                    .style(theme::hero_cta_button_style)
                    .on_press(Message::OpenCatalogTracksDownloadModal {
                        label: alb.title.clone(),
                        tracks: tracks.clone(),
                    }),
                ]
                .align_y(Alignment::Center),
            );
            let k = format!("dzalb:{}", alb.id);
            out = out.push(
                container(
                    row![
                        self.cover_element(
                            alb.cover_url.as_ref().map(|_| k.as_str()),
                            &alb.title,
                            if is_mobile { 78.0 } else { 112.0 },
                            14.0
                        ),
                        column![
                            text("ÁLBUM · CATÁLOGO GLOBAL")
                                .size(10)
                                .color(theme::ACCENT_EMERALD),
                            text(&alb.title)
                                .size(theme::fs(if is_mobile { 18.0 } else { 23.0 }))
                                .color(theme::TEXT_PRIMARY),
                            text(format!("{} · {} canciones", alb.artist, tracks.len()))
                                .size(theme::fs(12.0))
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(4),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::hero_card_style),
            );
            for (i, t) in tracks.iter().enumerate() {
                out = out.push(
                    row![
                        button(
                            row![
                                text(format!("{:>2}", i + 1))
                                    .size(11.5)
                                    .width(24)
                                    .color(theme::TEXT_MUTED),
                                text(truncate(&t.title, if is_mobile { 22 } else { 48 }))
                                    .size(theme::fs(13.0))
                                    .width(Length::Fill),
                                text(format_ms(t.duration_ms))
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::PlayCatalogTrackInList {
                            tracks: tracks.clone(),
                            index: i,
                        }),
                        button(icon(Icon::Download, 14.0, theme::TEXT_SECONDARY))
                            .padding(7)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenCatalogTrackDownloadModal(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
            return out.into();
        }

        if let Some(ref pl) = self.catalog_playlist_detail {
            out = out.push(
                row![
                    button(
                        row![
                            icon(Icon::ArrowLeft, 14.0, theme::TEXT_PRIMARY),
                            text("Volver al catálogo").size(theme::fs(12.0)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::CloseCatalogDetail),
                    space::horizontal().width(Length::Fill),
                    button(
                        row![
                            icon(Icon::Download, 13.5, theme::INK_ON_LIGHT),
                            text(format!("Descargar playlist ({})", pl.tracks.len()))
                                .size(theme::fs(11.5))
                                .color(theme::INK_ON_LIGHT),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 12])
                    .style(theme::hero_cta_button_style)
                    .on_press(Message::OpenCatalogTracksDownloadModal {
                        label: pl.playlist.title.clone(),
                        tracks: pl.tracks.clone(),
                    }),
                ]
                .align_y(Alignment::Center),
            );
            out = out.push(
                container(
                    column![
                        text("PLAYLIST PÚBLICA · CATÁLOGO GLOBAL")
                            .size(10)
                            .color(theme::accent_light()),
                        text(&pl.playlist.title)
                            .size(theme::fs(20.0))
                            .color(theme::TEXT_PRIMARY),
                        text(format!("{} · {} canciones", pl.playlist.creator, pl.tracks.len()))
                            .size(theme::fs(12.0))
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(4),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::hero_card_style),
            );
            for (i, t) in pl.tracks.iter().enumerate() {
                out = out.push(
                    row![
                        button(
                            row![
                                text(format!("{:>2}", i + 1))
                                    .size(11.5)
                                    .width(24)
                                    .color(theme::TEXT_MUTED),
                                text(truncate(&format!("{} — {}", t.artist, t.title), if is_mobile { 24 } else { 52 }))
                                    .size(theme::fs(13.0))
                                    .width(Length::Fill),
                                text(format_ms(t.duration_ms))
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::PlayCatalogTrackInList {
                            tracks: pl.tracks.clone(),
                            index: i,
                        }),
                        button(icon(Icon::Download, 14.0, theme::TEXT_SECONDARY))
                            .padding(7)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenCatalogTrackDownloadModal(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
            return out.into();
        }

        let Some(ref data) = self.catalog_data else {
            return container(
                text("Explora artistas, álbumes, playlists y charts (pulsa Enter en el buscador para búsqueda universal).")
                    .size(theme::fs(13.0))
                    .color(theme::TEXT_MUTED),
            )
            .padding(20)
            .into();
        };

        if !self.catalog_rec_seeds.is_empty() && self.streaming_query.trim().is_empty() {
            out = out.push(
                container(
                    row![
                        icon(Icon::Sparkles, 14.0, theme::accent_light()),
                        text(format!(
                            "Afinado según tu biblioteca y gustos: {}",
                            self.catalog_rec_seeds.join(" · ")
                        ))
                        .size(theme::fs(11.5))
                        .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::info_drawer_style),
            );
        }

        if !data.artists.is_empty() {
            out = out.push(
                text("Artistas")
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_PRIMARY),
            );
            let mut r = row![].spacing(10);
            for a in data.artists.iter().take(12) {
                let k = format!("dzart:{}", a.id);
                r = r.push(
                    button(
                        column![
                            self.cover_element(a.image_url.as_ref().map(|_| k.as_str()), &a.name, 92.0, 46.0),
                            text(truncate(&a.name, 14)).size(11.5).color(theme::TEXT_PRIMARY),
                        ]
                        .spacing(5)
                        .align_x(Alignment::Center)
                        .width(96),
                    )
                    .padding(6)
                    .style(theme::media_card_button_style)
                    .on_press(Message::OpenCatalogArtist(a.id)),
                );
            }
            out = out.push(scrollable(r).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )));
        }

        if !data.albums.is_empty() {
            out = out.push(
                text("Álbumes")
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_PRIMARY),
            );
            let mut r = row![].spacing(10);
            for al in data.albums.iter().take(12) {
                let k = format!("dzalb:{}", al.id);
                r = r.push(
                    button(
                        column![
                            self.cover_element(al.cover_url.as_ref().map(|_| k.as_str()), &al.title, 118.0, 12.0),
                            text(truncate(&al.title, 16)).size(11.5).color(theme::TEXT_PRIMARY),
                            row![
                                text(truncate(&al.artist, 12))
                                    .size(10)
                                    .color(theme::TEXT_MUTED)
                                    .width(Length::Fill),
                                button(icon(Icon::Download, 12.5, theme::TEXT_SECONDARY))
                                    .padding(3)
                                    .style(theme::ghost_icon_button_style)
                                    .on_press(Message::OpenCatalogAlbumDownloadModal(al.clone())),
                            ]
                            .align_y(Alignment::Center),
                        ]
                        .spacing(4)
                        .width(118),
                    )
                    .padding(6)
                    .style(theme::media_card_button_style)
                    .on_press(Message::OpenCatalogAlbum(al.id)),
                );
            }
            out = out.push(scrollable(r).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )));
        }

        if !data.playlists.is_empty() {
            out = out.push(
                text("Playlists públicas")
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_PRIMARY),
            );
            let mut r = row![].spacing(10);
            for pl in data.playlists.iter().take(12) {
                let k = format!("dzpl:{}", pl.id);
                r = r.push(
                    button(
                        column![
                            self.cover_element(pl.cover_url.as_ref().map(|_| k.as_str()), &pl.title, 118.0, 12.0),
                            text(truncate(&pl.title, 16)).size(11.5).color(theme::TEXT_PRIMARY),
                            text(format!("{} canciones", pl.track_count)).size(10).color(theme::TEXT_MUTED),
                        ]
                        .spacing(4)
                        .width(118),
                    )
                    .padding(6)
                    .style(theme::media_card_button_style)
                    .on_press(Message::OpenCatalogPlaylist(pl.id)),
                );
            }
            out = out.push(scrollable(r).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )));
        }

        if !data.tracks.is_empty() {
            out = out.push(
                text("Canciones (se resuelven completas vía biblioteca local / MusicMP3 / fuentes abiertas)")
                    .size(theme::fs(13.5))
                    .color(theme::TEXT_PRIMARY),
            );
            for (i, t) in data.tracks.iter().take(16).enumerate() {
                out = out.push(
                    row![
                        button(
                            row![
                                text(format!("{:>2}", i + 1)).size(11.5).width(24).color(theme::TEXT_MUTED),
                                text(truncate(&format!("{} — {}", t.artist, t.title), if is_mobile { 24 } else { 52 }))
                                    .size(theme::fs(13.0))
                                    .width(Length::Fill),
                                text(format_ms(t.duration_ms)).size(11.5).color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::PlayCatalogTrackInList {
                            tracks: data.tracks.clone(),
                            index: i,
                        }),
                        button(icon(Icon::Download, 14.0, theme::TEXT_SECONDARY))
                            .padding(7)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenCatalogTrackDownloadModal(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
        }

        out.into()
    }

    /// Tarjeta de diagnóstico, logs persistentes y reporte de errores en PC.
    pub(crate) fn view_debug_settings_card(&self) -> Element<'_, Message> {
        let log_path = crate::logger::log_file_path();
        let recent_lines: Vec<String> = self
            .devtools
            .events
            .iter()
            .rev()
            .take(8)
            .map(|e| format!("[{}] {}", e.level, truncate(&e.message, 92)))
            .collect();
        let log_preview = if recent_lines.is_empty() {
            "Sin eventos recientes todavía.".to_string()
        } else {
            recent_lines.join("\n")
        };
        let ffmpeg_ok = ainsuca_online::find_binary("ffmpeg").is_some();
        let audio_ok = cfg!(windows) || ainsuca_online::find_binary("pw-cat").is_some();
        let audio_label = if cfg!(windows) {
            "WinMM: OK"
        } else if audio_ok {
            "pw-cat: OK"
        } else {
            "pw-cat: FALTA"
        };
        let status_summary = format!(
            "ffmpeg: {} · {} · buffer: {} ms · estado: {}{}",
            if ffmpeg_ok { "OK" } else { "FALTA" },
            audio_label,
            self.snap.buffer_ms,
            if self.snap.buffering {
                "buffering"
            } else {
                match self.snap.state {
                    ainsuca_audio::PlaybackState::Playing => "reproduciendo",
                    ainsuca_audio::PlaybackState::Paused => "pausa",
                    ainsuca_audio::PlaybackState::Stopped => "detenido",
                }
            },
            self.snap
                .last_error
                .as_deref()
                .map(|e| format!(" · ERROR: {}", truncate(e, 72)))
                .unwrap_or_default()
        );

        let actions = row![
            crate::widgets::tip(
                button(text(crate::i18n::t("settings.debug_copy")).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::CopyDebugReport),
                crate::i18n::t("tip.debug_copy"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(text(crate::i18n::t("settings.debug_open")).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::OpenLogFile),
                crate::i18n::t("tip.debug_open"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(
                    text(crate::i18n::t("settings.debug_report"))
                        .size(theme::fs(11.5))
                        .color(theme::INK_ON_LIGHT),
                )
                .padding([6, 12])
                .style(theme::hero_cta_button_style)
                .on_press(Message::ReportIssue),
                crate::i18n::t("tip.debug_report"),
                iced::widget::tooltip::Position::Top,
            ),
            crate::widgets::tip(
                button(text(crate::i18n::t("settings.debug_clear")).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::ClearDebugLogs),
                crate::i18n::t("tip.debug_clear"),
                iced::widget::tooltip::Position::Top,
            ),
        ]
        .spacing(8);

        container(
            column![
                text(crate::i18n::t("settings.debug_title"))
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_PRIMARY),
                text(status_summary)
                    .size(theme::fs(11.5))
                    .color(if self.snap.last_error.is_some() || !ffmpeg_ok || !audio_ok {
                        theme::ACCENT_CORAL
                    } else {
                        theme::ACCENT_EMERALD
                    }),
                text(format!("Log: {}", log_path.display()))
                    .size(theme::fs(10.5))
                    .color(theme::TEXT_MUTED),
                container(
                    text(log_preview)
                        .size(theme::fs(10.5))
                        .color(theme::TEXT_SECONDARY),
                )
                .padding(10)
                .width(Length::Fill)
                .style(theme::info_drawer_style),
                actions,
            ]
            .spacing(8),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style)
        .into()
    }

    /// Tarjeta de actualización remota (GitHub Releases con verificación SHA-256).
    pub(crate) fn view_updater_settings_card(&self) -> Element<'_, Message> {
        let mut actions = row![].spacing(8).align_y(Alignment::Center);
        actions = actions.push(crate::widgets::tip(
            button(
                text(if self.update_checking {
                    crate::i18n::t("settings.checking_update")
                } else {
                    crate::i18n::t("settings.check_update")
                })
                .size(theme::fs(11.5)),
            )
            .padding([6, 12])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::CheckForUpdates),
            crate::i18n::t("tip.check_update"),
            iced::widget::tooltip::Position::Top,
        ));
        if let Some(ref info) = self.update_info
            && info.update_available
            && info.linux_asset_url.is_some()
        {
            actions = actions.push(crate::widgets::tip(
                button(
                    text(if self.update_installing {
                        crate::i18n::t("settings.installing_update")
                    } else {
                        crate::i18n::t("settings.install_update")
                    })
                    .size(theme::fs(11.5))
                    .color(theme::INK_ON_LIGHT),
                )
                .padding([6, 12])
                .style(theme::hero_cta_button_style)
                .on_press(Message::InstallUpdate),
                crate::i18n::t("tip.install_update"),
                iced::widget::tooltip::Position::Top,
            ));
        }

        container(
            column![
                row![
                    icon(Icon::Refresh, 15.0, theme::accent_light()),
                    text(crate::i18n::t("settings.updater_title"))
                        .size(theme::fs(15.0))
                        .color(theme::TEXT_PRIMARY),
                    space::horizontal().width(Length::Fill),
                    text(format!("v{}", ainsuca_online::CURRENT_VERSION))
                        .size(theme::fs(11.5))
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(if self.update_status_msg.is_empty() {
                    "Consulta GitHub Releases e instala nuevas versiones con verificación SHA-256 sin salir de la app."
                } else {
                    &self.update_status_msg
                })
                .size(theme::fs(11.5))
                .color(theme::TEXT_SECONDARY),
                actions,
            ]
            .spacing(8),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style)
        .into()
    }
}
