use iced::widget::{button, column, container, row, scrollable, slider, space, text, text_input};
use iced::{Alignment, Element, Length};

use crate::icons::{Icon, icon};
use crate::settings::{AccentPreset, CardStyle, CornerRadius, ThemePreset};
use crate::ui_types::QueueTab;
use crate::{AinsucaApp, Message, format_ms, theme, truncate};

impl AinsucaApp {
    /// Vista unificada de Cola, Playlists (CRUD + reorden + importar/exportar M3U8) y Sugeridas algorítmicas.
    pub(crate) fn view_queue_and_playlists(&self, is_mobile: bool) -> Element<'_, Message> {
        let tabs = row![
            button(text(format!("Cola ({})", self.queue.len())).size(theme::fs(12.0)))
                .padding([7, 14])
                .style(theme::filter_pill_style(self.queue_tab == QueueTab::Queue))
                .on_press(Message::SetQueueTab(QueueTab::Queue)),
            button(text(format!("Playlists ({})", self.playlists.len())).size(theme::fs(12.0)))
                .padding([7, 14])
                .style(theme::filter_pill_style(self.queue_tab == QueueTab::Playlists))
                .on_press(Message::SetQueueTab(QueueTab::Playlists)),
            button(
                row![
                    icon(
                        Icon::Sparkles,
                        13.0,
                        if self.queue_tab == QueueTab::Suggested {
                            theme::INK_ON_LIGHT
                        } else {
                            theme::TEXT_SECONDARY
                        }
                    ),
                    text(format!("Sugeridas ({})", self.suggested_playlists.len()))
                        .size(theme::fs(12.0)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(theme::filter_pill_style(self.queue_tab == QueueTab::Suggested))
            .on_press(Message::SetQueueTab(QueueTab::Suggested)),
        ]
        .spacing(6);

        let tab_bar = scrollable(tabs).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let body = match self.queue_tab {
            QueueTab::Queue => self.view_queue_tab(is_mobile),
            QueueTab::Playlists => self.view_playlists_tab(is_mobile),
            QueueTab::Suggested => self.view_suggested_playlists_tab(is_mobile),
        };

        column![tab_bar, body]
            .spacing(12)
            .height(Length::Fill)
            .into()
    }

    fn view_queue_tab(&self, is_mobile: bool) -> Element<'_, Message> {
        let save_row = row![
            text_input("Nombre para guardar esta cola como playlist…", &self.new_playlist_name)
                .on_input(Message::NewPlaylistNameChanged)
                .on_submit(Message::SaveQueueAsPlaylist)
                .padding([8, 12])
                .size(theme::fs(12.5))
                .width(Length::Fill)
                .style(theme::search_input_style),
            button(
                row![
                    icon(Icon::ListPlus, 14.0, theme::INK_ON_LIGHT),
                    text("Guardar cola").size(theme::fs(12.0)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::hero_cta_button_style)
            .on_press(Message::SaveQueueAsPlaylist),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let actions = row![
            button(
                row![
                    icon(Icon::Undo, 14.0, theme::TEXT_SECONDARY),
                    text(if is_mobile { "" } else { "Deshacer" }).size(theme::fs(12.0)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 11])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::UndoQueue),
            button(
                row![
                    icon(Icon::Redo, 14.0, theme::TEXT_SECONDARY),
                    text(if is_mobile { "" } else { "Rehacer" }).size(theme::fs(12.0)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 11])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::RedoQueue),
            space::horizontal().width(Length::Fill),
            button(
                row![
                    icon(Icon::Trash, 14.0, theme::ACCENT_CORAL),
                    text("Vaciar").size(theme::fs(12.0)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 11])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::ClearQueue),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let ordered = self.queue.ordered_items();
        if ordered.is_empty() {
            return column![
                actions,
                container(
                    text("La cola está vacía. Elige un álbum, canción o playlist para empezar.")
                        .size(theme::fs(14.0))
                        .color(theme::TEXT_MUTED),
                )
                .padding(32),
            ]
            .spacing(12)
            .into();
        }

        let current_path = self.queue.current().map(|t| t.path.as_str());
        let mut list = column![].spacing(4);
        for (i, t) in ordered.iter().enumerate() {
            let playing = current_path == Some(t.path.as_str());
            list = list.push(
                row![
                    button(
                        row![
                            text(format!("{:>2}", i + 1))
                                .size(theme::fs(11.5))
                                .width(26)
                                .color(if playing {
                                    theme::accent_light()
                                } else {
                                    theme::TEXT_MUTED
                                }),
                            text(truncate(
                                &format!("{} — {}", t.artist, t.title),
                                if is_mobile { 26 } else { 62 }
                            ))
                            .size(theme::fs(13.0))
                            .width(Length::Fill),
                            text(format_ms(t.duration_ms))
                                .size(theme::fs(11.5))
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(theme::row_button_style(playing))
                    .on_press(Message::JumpQueue(i)),
                    button(icon(Icon::ArrowUp, 13.0, theme::TEXT_SECONDARY))
                        .padding(6)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::MoveQueueUp(i)),
                    button(icon(Icon::ArrowDown, 13.0, theme::TEXT_SECONDARY))
                        .padding(6)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::MoveQueueDown(i)),
                    button(icon(Icon::Close, 13.0, theme::TEXT_MUTED))
                        .padding(6)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::RemoveQueue(i)),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
        }

        column![
            actions,
            save_row,
            scrollable(list)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn view_playlists_tab(&self, is_mobile: bool) -> Element<'_, Message> {
        let create_row = row![
            text_input("Nueva playlist…", &self.new_playlist_name)
                .on_input(Message::NewPlaylistNameChanged)
                .on_submit(Message::CreatePlaylist)
                .padding([8, 12])
                .size(theme::fs(12.5))
                .width(Length::Fill)
                .style(theme::search_input_style),
            button(
                row![
                    icon(Icon::Plus, 14.0, theme::INK_ON_LIGHT),
                    text("Crear").size(theme::fs(12.0)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::hero_cta_button_style)
            .on_press(Message::CreatePlaylist),
        ]
        .spacing(8);

        let import_row = row![
            text_input("Ruta de .m3u / .m3u8 / .pls a importar…", &self.playlist_import_path)
                .on_input(Message::PlaylistImportPathChanged)
                .on_submit(Message::ImportPlaylistFile)
                .padding([7, 11])
                .size(theme::fs(11.5))
                .width(Length::Fill)
                .style(theme::search_input_style),
            button(
                row![
                    icon(Icon::Import, 13.0, theme::TEXT_PRIMARY),
                    text("Importar").size(theme::fs(11.5)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::ImportPlaylistFile),
        ]
        .spacing(6);

        let mut left_list = column![].spacing(4);
        if self.playlists.is_empty() {
            left_list = left_list.push(
                text("Aún no tienes playlists.")
                    .size(theme::fs(12.5))
                    .color(theme::TEXT_MUTED),
            );
        } else {
            for pl in &self.playlists {
                let active = self.selected_playlist_id == Some(pl.id);
                left_list = left_list.push(
                    button(
                        row![
                            column![
                                text(truncate(&pl.name, 22)).size(theme::fs(13.0)),
                                text(format!("{} canciones", pl.track_count))
                                    .size(theme::fs(10.5))
                                    .color(theme::TEXT_MUTED),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(theme::row_button_style(active))
                    .on_press(Message::SelectPlaylist(pl.id)),
                );
            }
        }

        let left_panel = container(
            column![
                create_row,
                import_row,
                scrollable(left_list)
                    .style(theme::clean_scrollable_style)
                    .height(if is_mobile {
                        Length::Fixed(140.0)
                    } else {
                        Length::Fill
                    }),
            ]
            .spacing(10),
        )
        .padding(12)
        .width(if is_mobile {
            Length::Fill
        } else {
            Length::Fixed(290.0)
        })
        .height(if is_mobile {
            Length::Shrink
        } else {
            Length::Fill
        })
        .style(theme::bento_card_style);

        let right_panel: Element<'_, Message> = if let Some(pid) = self.selected_playlist_id
            && let Some(pl) = self.playlists.iter().find(|p| p.id == pid)
        {
            let header = row![
                text_input("Nombre de playlist…", &self.rename_playlist_input)
                    .on_input(Message::RenamePlaylistInputChanged)
                    .on_submit(Message::RenameSelectedPlaylist)
                    .padding([7, 10])
                    .size(theme::fs(14.0))
                    .width(Length::Fill)
                    .style(theme::search_input_style),
                button(text("Renombrar").size(theme::fs(11.5)))
                    .padding([7, 11])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::RenameSelectedPlaylist),
                button(icon(Icon::Trash, 14.0, theme::ACCENT_CORAL))
                    .padding(7)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::DeleteSelectedPlaylist),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let action_bar = row![
                button(
                    row![
                        icon(Icon::Play, 13.0, theme::INK_ON_LIGHT),
                        text("Reproducir").size(theme::fs(12.0)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([7, 14])
                .style(theme::hero_cta_button_style)
                .on_press(Message::PlaySelectedPlaylist),
                button(
                    row![
                        icon(Icon::Plus, 13.0, theme::TEXT_PRIMARY),
                        text("A cola").size(theme::fs(12.0)),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::EnqueueSelectedPlaylist),
                text(format!("{} canciones", pl.track_count))
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let export_row = row![
                text_input("Ruta de salida .m3u8…", &self.playlist_export_path)
                    .on_input(Message::PlaylistExportPathChanged)
                    .on_submit(Message::ExportSelectedPlaylist)
                    .padding([6, 10])
                    .size(theme::fs(11.5))
                    .width(Length::Fill)
                    .style(theme::search_input_style),
                button(
                    row![
                        icon(Icon::Export, 13.0, theme::TEXT_PRIMARY),
                        text("Exportar").size(theme::fs(11.5)),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::ExportSelectedPlaylist),
            ]
            .spacing(6);

            let add_search_row = row![
                text_input("Buscar canción en biblioteca para añadir…", &self.playlist_add_query)
                    .on_input(Message::PlaylistAddQueryChanged)
                    .padding([6, 10])
                    .size(theme::fs(11.5))
                    .width(Length::Fill)
                    .style(theme::search_input_style),
            ];

            let mut tracks_col = column![].spacing(4);
            if !self.playlist_add_results.is_empty() {
                tracks_col = tracks_col.push(
                    text("Resultados para añadir:")
                        .size(theme::fs(11.0))
                        .color(theme::accent_light()),
                );
                for cand in &self.playlist_add_results {
                    tracks_col = tracks_col.push(
                        row![
                            text(truncate(&format!("{} — {}", cand.artist, cand.title), 46))
                                .size(theme::fs(12.0))
                                .color(theme::TEXT_SECONDARY)
                                .width(Length::Fill),
                            button(
                                row![
                                    icon(Icon::Plus, 12.0, theme::accent_light()),
                                    text("Añadir").size(theme::fs(11.0)),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([4, 9])
                            .style(theme::toggle_pill_style(true))
                            .on_press(Message::AddTrackToSelectedPlaylist(cand.id)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    );
                }
                tracks_col = tracks_col.push(space::vertical().height(6));
            }

            if self.selected_playlist_tracks.is_empty() {
                tracks_col = tracks_col.push(
                    text("Esta playlist está vacía. Usa el buscador de arriba o el botón «+P» en Canciones.")
                        .size(theme::fs(12.5))
                        .color(theme::TEXT_MUTED),
                );
            } else {
                for (i, t) in self.selected_playlist_tracks.iter().enumerate() {
                    tracks_col = tracks_col.push(
                        row![
                            button(
                                row![
                                    text(format!("{:>2}", i + 1))
                                        .size(theme::fs(11.0))
                                        .width(24)
                                        .color(theme::TEXT_MUTED),
                                    text(truncate(
                                        &format!("{} — {}", t.artist, t.title),
                                        if is_mobile { 22 } else { 52 }
                                    ))
                                    .size(theme::fs(13.0))
                                    .width(Length::Fill),
                                    text(format_ms(t.duration_ms))
                                        .size(theme::fs(11.0))
                                        .color(theme::TEXT_SECONDARY),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .padding([7, 10])
                            .width(Length::Fill)
                            .style(theme::row_button_style(false))
                            .on_press(Message::PlayPlaylistFrom(i)),
                            button(icon(Icon::ArrowUp, 13.0, theme::TEXT_SECONDARY))
                                .padding(5)
                                .style(theme::ghost_icon_button_style)
                                .on_press(Message::MovePlaylistTrackUp(i)),
                            button(icon(Icon::ArrowDown, 13.0, theme::TEXT_SECONDARY))
                                .padding(5)
                                .style(theme::ghost_icon_button_style)
                                .on_press(Message::MovePlaylistTrackDown(i)),
                            button(icon(Icon::Close, 13.0, theme::TEXT_MUTED))
                                .padding(5)
                                .style(theme::ghost_icon_button_style)
                                .on_press(Message::RemovePlaylistTrack(i)),
                        ]
                        .spacing(2)
                        .align_y(Alignment::Center),
                    );
                }
            }

            column![
                header,
                action_bar,
                export_row,
                add_search_row,
                scrollable(tracks_col)
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fill),
            ]
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            container(
                text("Crea una playlist, importa un archivo .m3u/.m3u8/.pls o guarda tu cola actual.")
                    .size(theme::fs(13.5))
                    .color(theme::TEXT_MUTED),
            )
            .padding(24)
            .width(Length::Fill)
            .into()
        };

        if is_mobile {
            column![left_panel, right_panel]
                .spacing(10)
                .height(Length::Fill)
                .into()
        } else {
            row![left_panel, right_panel]
                .spacing(14)
                .height(Length::Fill)
                .into()
        }
    }

    fn view_suggested_playlists_tab(&self, _is_mobile: bool) -> Element<'_, Message> {
        let mut list = column![].spacing(10);
        if self.suggested_playlists.is_empty() {
            list = list.push(
                text("Escanea tu biblioteca para generar playlists sugeridas automáticamente.")
                    .size(theme::fs(13.5))
                    .color(theme::TEXT_MUTED),
            );
        } else {
            for (idx, sp) in self.suggested_playlists.iter().enumerate() {
                let dur_ms: u64 = sp.tracks.iter().map(|t| t.duration_ms).sum();
                let preview: String = sp
                    .tracks
                    .iter()
                    .take(3)
                    .map(|t| t.artist.as_str())
                    .collect::<Vec<_>>()
                    .join(" · ");
                list = list.push(
                    container(
                        row![
                            column![
                                text(&sp.name)
                                    .size(theme::fs(15.0))
                                    .color(theme::TEXT_PRIMARY),
                                text(format!(
                                    "{} · {} canciones · {}",
                                    sp.reason,
                                    sp.tracks.len(),
                                    format_ms(dur_ms)
                                ))
                                .size(theme::fs(11.5))
                                .color(theme::TEXT_SECONDARY),
                                text(truncate(&preview, 68))
                                    .size(theme::fs(11.0))
                                    .color(theme::TEXT_MUTED),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            button(
                                row![
                                    icon(Icon::Play, 13.0, theme::INK_ON_LIGHT),
                                    text("Sonar").size(theme::fs(11.5)),
                                ]
                                .spacing(5)
                                .align_y(Alignment::Center),
                            )
                            .padding([7, 13])
                            .style(theme::hero_cta_button_style)
                            .on_press(Message::PlaySuggestedPlaylist(idx)),
                            button(icon(Icon::Plus, 14.0, theme::TEXT_PRIMARY))
                                .padding(7)
                                .style(theme::toggle_pill_style(false))
                                .on_press(Message::EnqueueSuggestedPlaylist(idx)),
                            button(
                                row![
                                    icon(Icon::ListPlus, 13.0, theme::accent_light()),
                                    text("Guardar").size(theme::fs(11.5)),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([7, 11])
                            .style(theme::toggle_pill_style(true))
                            .on_press(Message::SaveSuggestedPlaylist(idx)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding(14)
                    .width(Length::Fill)
                    .style(theme::bento_card_style),
                );
            }
        }

        column![
            row![
                text("Mezclas generadas desde tu archivo local")
                    .size(theme::fs(13.0))
                    .color(theme::TEXT_SECONDARY)
                    .width(Length::Fill),
                button(
                    row![
                        icon(Icon::Refresh, 13.0, theme::TEXT_PRIMARY),
                        text("Regenerar").size(theme::fs(11.5)),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::RefreshSuggestedPlaylists),
            ]
            .align_y(Alignment::Center),
            scrollable(list)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    /// Sección completa de personalización de la interfaz dentro de Ajustes.
    pub(crate) fn view_appearance_settings(&self, _is_mobile: bool) -> Element<'_, Message> {
        let mut theme_row = row![].spacing(6);
        for p in ThemePreset::ALL {
            theme_row = theme_row.push(
                button(text(p.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(self.ui_settings.theme_preset == p))
                    .on_press(Message::SetThemePreset(p)),
            );
        }

        let mut accent_row = row![].spacing(6);
        for a in AccentPreset::ALL {
            accent_row = accent_row.push(
                button(text(a.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.accent_preset == a))
                    .on_press(Message::SetAccentPreset(a)),
            );
        }

        let mut card_row = row![].spacing(6);
        for c in CardStyle::ALL {
            card_row = card_row.push(
                button(text(c.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.card_style == c))
                    .on_press(Message::SetCardStyle(c)),
            );
        }

        let mut radius_row = row![].spacing(6);
        for r in CornerRadius::ALL {
            radius_row = radius_row.push(
                button(text(r.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.corner_radius == r))
                    .on_press(Message::SetCornerRadius(r)),
            );
        }

        container(
            column![
                row![
                    text("Apariencia y personalización")
                        .size(theme::fs(15.0))
                        .color(theme::TEXT_PRIMARY)
                        .width(Length::Fill),
                    button(text("Restablecer").size(theme::fs(11.5)))
                        .padding([6, 12])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::ResetAppearance),
                ]
                .align_y(Alignment::Center),
                text("Tema base").size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                scrollable(theme_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )),
                text("Color de acento").size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                scrollable(accent_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )),
                row![
                    column![
                        text("Estilo de superficies").size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                        card_row,
                    ]
                    .spacing(6),
                    space::horizontal().width(16),
                    column![
                        text("Esquinas").size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                        radius_row,
                    ]
                    .spacing(6),
                ]
                .align_y(Alignment::Start),
                row![
                    text(format!(
                        "Oscuridad del fondo ambiental: {}%",
                        (self.ui_settings.backdrop_darkness * 100.0).round() as i32
                    ))
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY)
                    .width(Length::Fixed(240.0)),
                    slider(
                        0.35_f32..=0.96_f32,
                        self.ui_settings.backdrop_darkness,
                        Message::SetBackdropDarkness,
                    )
                    .step(0.02_f32)
                    .style(theme::amber_slider_style),
                    button(text(if self.ui_settings.backdrop_enabled {
                        "Fondo: Sí"
                    } else {
                        "Fondo: No"
                    })
                    .size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.backdrop_enabled))
                    .on_press(Message::ToggleBackdropEnabled),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text(format!(
                        "Intensidad de halos Obsidian: {}%",
                        (self.ui_settings.halo_intensity * 100.0).round() as i32
                    ))
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY)
                    .width(Length::Fixed(240.0)),
                    slider(
                        0.0_f32..=1.0_f32,
                        self.ui_settings.halo_intensity,
                        Message::SetHaloIntensity,
                    )
                    .step(0.05_f32)
                    .style(theme::amber_slider_style),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    text(format!(
                        "Escala de texto: {}%",
                        (self.ui_settings.font_scale * 100.0).round() as i32
                    ))
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY)
                    .width(Length::Fixed(240.0)),
                    slider(
                        0.88_f32..=1.25_f32,
                        self.ui_settings.font_scale,
                        Message::SetFontScale,
                    )
                    .step(0.02_f32)
                    .style(theme::amber_slider_style),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text("Carpeta predeterminada para descargas de Streaming")
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY),
                text_input("/ruta/descargas", &self.ui_settings.downloads_dir)
                    .on_input(Message::DownloadsPathChanged)
                    .padding([8, 12])
                    .size(theme::fs(12.5))
                    .width(Length::Fill)
                    .style(theme::search_input_style),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style)
        .into()
    }

    /// Panel modesto y ocultable de descubrimiento desde Streaming (Deezer → MusicMP3).
    pub(crate) fn view_discovery_panel(&self) -> Element<'_, Message> {
        let header = row![
            icon(Icon::Sparkles, 15.0, theme::accent_light()),
            text("Descubrir en streaming")
                .size(theme::fs(13.5))
                .color(theme::TEXT_PRIMARY)
                .width(Length::Fill),
            button(icon(Icon::Refresh, 13.0, theme::TEXT_SECONDARY))
                .padding(5)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::RefreshDiscovery),
            button(icon(Icon::Close, 13.0, theme::TEXT_SECONDARY))
                .padding(5)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::ToggleDiscovery),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if self.discovery_loading {
            text("Buscando artistas, álbumes y canciones similares…")
                .size(theme::fs(12.0))
                .color(theme::accent_light())
                .into()
        } else if let Some(ref disc) = self.discovery {
            if disc.artists.is_empty() && disc.albums.is_empty() && disc.tracks.is_empty() {
                text("No hay sugerencias disponibles por ahora.")
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_MUTED)
                    .into()
            } else {
                let mut col = column![
                    text(format!("Basado en {} (clic para abrir en Streaming)", disc.seed_label))
                        .size(theme::fs(11.0))
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(10);

                if !disc.artists.is_empty() {
                    let mut r = row![].spacing(6);
                    for a in &disc.artists {
                        let query = a.name.clone();
                        r = r.push(
                            button(text(truncate(&a.name, 20)).size(theme::fs(11.5)))
                                .padding([6, 11])
                                .style(theme::toggle_pill_style(false))
                                .on_press(Message::SearchInStreaming(query)),
                        );
                    }
                    col = col.push(text("Artistas").size(theme::fs(11.0)).color(theme::TEXT_SECONDARY));
                    col = col.push(
                        scrollable(r).direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::hidden(),
                        )),
                    );
                }

                if !disc.albums.is_empty() {
                    let mut r = row![].spacing(8);
                    for al in &disc.albums {
                        let query = format!("{} {}", al.artist, al.title);
                        r = r.push(
                            button(
                                column![
                                    text(truncate(&al.title, 20))
                                        .size(theme::fs(12.0))
                                        .color(theme::TEXT_PRIMARY),
                                    text(truncate(&al.artist, 20))
                                        .size(theme::fs(10.5))
                                        .color(theme::TEXT_MUTED),
                                ]
                                .spacing(2),
                            )
                            .padding([7, 11])
                            .style(theme::media_card_button_style)
                            .on_press(Message::SearchInStreaming(query)),
                        );
                    }
                    col = col.push(text("Álbumes").size(theme::fs(11.0)).color(theme::TEXT_SECONDARY));
                    col = col.push(
                        scrollable(r).direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::hidden(),
                        )),
                    );
                }

                if !disc.tracks.is_empty() {
                    let mut r = row![].spacing(8);
                    for tr in &disc.tracks {
                        let query = format!("{} {}", tr.artist, tr.title);
                        r = r.push(
                            button(
                                column![
                                    text(truncate(&tr.title, 20))
                                        .size(theme::fs(12.0))
                                        .color(theme::TEXT_PRIMARY),
                                    text(truncate(&tr.artist, 20))
                                        .size(theme::fs(10.5))
                                        .color(theme::TEXT_MUTED),
                                ]
                                .spacing(2),
                            )
                            .padding([7, 11])
                            .style(theme::media_card_button_style)
                            .on_press(Message::SearchInStreaming(query)),
                        );
                    }
                    col = col.push(text("Canciones").size(theme::fs(11.0)).color(theme::TEXT_SECONDARY));
                    col = col.push(
                        scrollable(r).direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::hidden(),
                        )),
                    );
                }

                col.into()
            }
        } else {
            text("Pulsa actualizar para descubrir música similar a tu biblioteca.")
                .size(theme::fs(12.0))
                .color(theme::TEXT_MUTED)
                .into()
        };

        container(column![header, body].spacing(10))
            .padding(14)
            .width(Length::Fill)
            .style(theme::info_drawer_style)
            .into()
    }

    /// Overlay limpio para elegir destino al descargar una canción desde Streaming.
    pub(crate) fn view_download_modal(&self) -> Option<Element<'_, Message>> {
        let item = self.download_modal_item.as_ref()?;
        let album_label = if item.meta.trim().is_empty() || item.meta.eq_ignore_ascii_case("MP3") {
            "Singles".to_string()
        } else {
            item.meta.clone()
        };
        let card = container(
            column![
                row![
                    icon(Icon::Download, 18.0, theme::accent_light()),
                    text("Descargar canción")
                        .size(theme::fs(16.0))
                        .color(theme::TEXT_PRIMARY)
                        .width(Length::Fill),
                    button(icon(Icon::Close, 15.0, theme::TEXT_SECONDARY))
                        .padding(4)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::CloseDownloadModal),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("{} — {}", item.artist, item.title))
                    .size(theme::fs(13.5))
                    .color(theme::TEXT_PRIMARY),
                text(format!("¿Dónde deseas guardar este archivo {}?", item.source))
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY),
                button(
                    column![
                        text("Guardar en Descargas").size(theme::fs(13.0)),
                        text(truncate(&self.ui_settings.downloads_dir, 46))
                            .size(theme::fs(10.5))
                            .color(theme::TEXT_MUTED),
                    ]
                    .spacing(2),
                )
                .padding([11, 14])
                .width(Length::Fill)
                .style(theme::toggle_pill_style(false))
                .on_press(Message::ConfirmDownload {
                    organize_in_library: false,
                }),
                button(
                    column![
                        text("Organizar en Biblioteca (Artista / Álbum)")
                            .size(theme::fs(13.0))
                            .color(theme::INK_ON_LIGHT),
                        text(format!(
                            "{} / {}",
                            truncate(&item.artist, 22),
                            truncate(&album_label, 22)
                        ))
                        .size(theme::fs(10.5))
                        .color(theme::INK_ON_LIGHT),
                    ]
                    .spacing(2),
                )
                .padding([11, 14])
                .width(Length::Fill)
                .style(theme::hero_cta_button_style)
                .on_press(Message::ConfirmDownload {
                    organize_in_library: true,
                }),
            ]
            .spacing(10),
        )
        .padding(20)
        .width(Length::Fill)
        .max_width(430.0)
        .style(theme::modal_card_style);

        Some(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(18)
                .style(theme::scrim_overlay_style(0.62))
                .into(),
        )
    }

    /// Overlay limpio para añadir una canción local a cualquier playlist o crear una nueva.
    pub(crate) fn view_playlist_picker_modal(&self) -> Option<Element<'_, Message>> {
        let track = self.playlist_picker_track.as_ref()?;
        let mut list = column![].spacing(4);
        for pl in &self.playlists {
            let pid = pl.id;
            list = list.push(
                button(
                    row![
                        text(truncate(&pl.name, 30))
                            .size(theme::fs(13.0))
                            .width(Length::Fill),
                        text(format!("{}", pl.track_count))
                            .size(theme::fs(11.0))
                            .color(theme::TEXT_MUTED),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([9, 12])
                .width(Length::Fill)
                .style(theme::row_button_style(false))
                .on_press(Message::PickPlaylistForTrack(pid)),
            );
        }

        let card = container(
            column![
                row![
                    icon(Icon::ListPlus, 18.0, theme::accent_light()),
                    text("Añadir a playlist")
                        .size(theme::fs(16.0))
                        .color(theme::TEXT_PRIMARY)
                        .width(Length::Fill),
                    button(icon(Icon::Close, 15.0, theme::TEXT_SECONDARY))
                        .padding(4)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::ClosePlaylistPicker),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(truncate(&format!("{} — {}", track.artist, track.title), 46))
                    .size(theme::fs(12.5))
                    .color(theme::TEXT_SECONDARY),
                row![
                    text_input("O crear nueva playlist…", &self.new_playlist_name)
                        .on_input(Message::NewPlaylistNameChanged)
                        .on_submit(Message::CreatePlaylistWithPickedTrack)
                        .padding([8, 11])
                        .size(theme::fs(12.5))
                        .width(Length::Fill)
                        .style(theme::search_input_style),
                    button(text("Crear").size(theme::fs(12.0)))
                        .padding([8, 13])
                        .style(theme::hero_cta_button_style)
                        .on_press(Message::CreatePlaylistWithPickedTrack),
                ]
                .spacing(6),
                scrollable(list)
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fixed(190.0)),
            ]
            .spacing(10),
        )
        .padding(20)
        .width(Length::Fill)
        .max_width(420.0)
        .style(theme::modal_card_style);

        Some(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding(18)
                .style(theme::scrim_overlay_style(0.62))
                .into(),
        )
    }
}
