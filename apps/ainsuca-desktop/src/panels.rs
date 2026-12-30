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
            button(
                row![
                    icon(
                        Icon::Download,
                        13.0,
                        if self.queue_tab == QueueTab::Downloads {
                            theme::INK_ON_LIGHT
                        } else {
                            theme::TEXT_SECONDARY
                        }
                    ),
                    text(format!("Descargas ({})", self.downloads.len()))
                        .size(theme::fs(12.0)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(theme::filter_pill_style(self.queue_tab == QueueTab::Downloads))
            .on_press(Message::SetQueueTab(QueueTab::Downloads)),
        ]
        .spacing(6);

        let tab_bar = scrollable(tabs).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let body = match self.queue_tab {
            QueueTab::Queue => self.view_queue_tab(is_mobile),
            QueueTab::Playlists => self.view_playlists_tab(is_mobile),
            QueueTab::Suggested => self.view_suggested_playlists_tab(is_mobile),
            QueueTab::Downloads => self.view_downloads_tab(is_mobile),
        };

        column![tab_bar, body]
            .spacing(12)
            .height(Length::Fill)
            .into()
    }

    fn view_queue_tab(&self, is_mobile: bool) -> Element<'_, Message> {
        let save_input = text_input(
            if is_mobile {
                "Guardar cola como playlist…"
            } else {
                "Nombre para guardar esta cola como playlist…"
            },
            &self.queue_save_name,
        )
        .on_input(Message::QueueSaveNameChanged)
        .on_submit(Message::SaveQueueAsPlaylist)
        .padding([8, 12])
        .size(theme::fs(12.5))
        .width(Length::Fill)
        .style(theme::search_input_style);

        let save_btn = button(
            row![
                icon(Icon::ListPlus, 14.0, theme::INK_ON_LIGHT),
                text("Guardar cola").size(theme::fs(12.0)),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::hero_cta_button_style)
        .on_press(Message::SaveQueueAsPlaylist);

        let save_row: Element<'_, Message> = if is_mobile {
            column![save_input, save_btn].spacing(6).into()
        } else {
            row![save_input, save_btn]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
        };

        let undo_content: Element<'_, Message> = if is_mobile {
            icon(Icon::Undo, 14.0, theme::TEXT_SECONDARY).into()
        } else {
            row![
                icon(Icon::Undo, 14.0, theme::TEXT_SECONDARY),
                text("Deshacer").size(theme::fs(12.0)),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into()
        };
        let redo_content: Element<'_, Message> = if is_mobile {
            icon(Icon::Redo, 14.0, theme::TEXT_SECONDARY).into()
        } else {
            row![
                icon(Icon::Redo, 14.0, theme::TEXT_SECONDARY),
                text("Rehacer").size(theme::fs(12.0)),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into()
        };

        let actions = row![
            button(undo_content)
                .padding([7, 11])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::UndoQueue),
            button(redo_content)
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

        let current_path = if self.playing_remote {
            None
        } else {
            self.queue.current().map(|t| t.path.as_str())
        };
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
                                text(if pl.party_mode {
                                    format!("{} canciones · Fiesta", pl.track_count)
                                } else {
                                    format!("{} canciones", pl.track_count)
                                })
                                    .size(theme::fs(10.5))
                                    .color(if pl.party_mode {
                                        theme::accent_light()
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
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
            let confirming_delete = self.confirm_delete_playlist == Some(pid);
            let header = row![
                text_input("Nombre de playlist…", &self.rename_playlist_input)
                    .on_input(Message::RenamePlaylistInputChanged)
                    .on_submit(Message::RenameSelectedPlaylist)
                    .padding([7, 10])
                    .size(theme::fs(14.0))
                    .width(Length::Fill)
                    .style(theme::search_input_style),
                button(text(if is_mobile { "OK" } else { "Renombrar" }).size(theme::fs(11.5)))
                    .padding([7, 11])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::RenameSelectedPlaylist),
                button(icon(Icon::Trash, 14.0, theme::ACCENT_CORAL))
                    .padding(7)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::RequestDeletePlaylist(pid)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let action_bar = scrollable(
                row![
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
                    button(
                        row![
                            icon(Icon::Sparkles, 13.0, if pl.party_mode { theme::INK_ON_LIGHT } else { theme::TEXT_SECONDARY }),
                            text(if pl.party_mode { "Fiesta: Sí" } else { "Modo fiesta" }).size(theme::fs(11.5)),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 12])
                    .style(theme::toggle_pill_style(pl.party_mode))
                    .on_press(Message::ToggleSelectedPlaylistPartyMode),
                    text(format!("{} canciones", pl.track_count))
                        .size(theme::fs(11.5))
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            ));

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

            let current_path = if self.playing_remote {
                None
            } else {
                self.queue.current().map(|t| t.path.as_str())
            };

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
                            text(truncate(
                                &format!("{} — {}", cand.artist, cand.title),
                                if is_mobile { 24 } else { 46 }
                            ))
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
                    text("Esta playlist está vacía. Usa el buscador de arriba o el botón de añadir a lista (+) en Canciones.")
                        .size(theme::fs(12.5))
                        .color(theme::TEXT_MUTED),
                );
            } else {
                for (i, t) in self.selected_playlist_tracks.iter().enumerate() {
                    let is_playing_row = current_path == Some(t.path.as_str());
                    tracks_col = tracks_col.push(
                        row![
                            button(
                                row![
                                    text(format!("{:>2}", i + 1))
                                        .size(theme::fs(11.0))
                                        .width(24)
                                        .color(if is_playing_row {
                                            theme::accent_light()
                                        } else {
                                            theme::TEXT_MUTED
                                        }),
                                    text(truncate(
                                        &format!("{} — {}", t.artist, t.title),
                                        if is_mobile { 20 } else { 52 }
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
                            .style(theme::row_button_style(is_playing_row))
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

            let mut detail = column![header].spacing(10);
            if confirming_delete {
                detail = detail.push(
                    container(
                        row![
                            text(format!("¿Eliminar «{}»?", truncate(&pl.name, 22)))
                                .size(theme::fs(12.0))
                                .color(theme::ACCENT_CORAL)
                                .width(Length::Fill),
                            button(text("Cancelar").size(theme::fs(11.5)))
                                .padding([5, 10])
                                .style(theme::toggle_pill_style(false))
                                .on_press(Message::CancelDeletePlaylist),
                            button(text("Eliminar").size(theme::fs(11.5)))
                                .padding([5, 10])
                                .style(theme::toggle_pill_style(true))
                                .on_press(Message::DeleteSelectedPlaylist),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(theme::info_drawer_style),
                );
            }
            detail = detail
                .push(action_bar)
                .push(export_row)
                .push(add_search_row);

            if is_mobile {
                detail.push(tracks_col).width(Length::Fill).into()
            } else {
                detail
                    .push(
                        scrollable(tracks_col)
                            .style(theme::clean_scrollable_style)
                            .height(Length::Fill),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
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

        let body_split: Element<'_, Message> = if is_mobile {
            column![left_panel, right_panel].spacing(12).into()
        } else {
            row![left_panel, right_panel]
                .spacing(14)
                .height(Length::Fill)
                .into()
        };

        if is_mobile {
            scrollable(column![self.view_reaction_lists_panel(true), body_split].spacing(12))
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into()
        } else {
            column![self.view_reaction_lists_panel(false), body_split]
                .spacing(12)
                .height(Length::Fill)
                .into()
        }
    }

    fn view_suggested_playlists_tab(&self, is_mobile: bool) -> Element<'_, Message> {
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
                let info = column![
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
                    text(truncate(&preview, if is_mobile { 40 } else { 68 }))
                        .size(theme::fs(11.0))
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(3)
                .width(Length::Fill);

                let btns = row![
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
                .align_y(Alignment::Center);

                let inner: Element<'_, Message> = if is_mobile {
                    column![info, btns].spacing(10).into()
                } else {
                    row![info, btns]
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .into()
                };

                list = list.push(
                    container(inner)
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

    /// Sección completa de idioma y personalización visual dentro de Ajustes.
    pub(crate) fn view_appearance_settings(&self, is_mobile: bool) -> Element<'_, Message> {
        use crate::i18n::{LangPref, t};
        use crate::widgets::tip;
        use iced::widget::tooltip::Position as TipPos;

        let mut lang_row = row![].spacing(6);
        for lp in LangPref::ALL {
            lang_row = lang_row.push(tip(
                button(text(lp.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(self.ui_settings.language == lp))
                    .on_press(Message::SetLanguage(lp)),
                t("tip.lang"),
                TipPos::Top,
            ));
        }

        let mut theme_row = row![].spacing(6);
        for p in ThemePreset::ALL {
            theme_row = theme_row.push(tip(
                button(text(p.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(self.ui_settings.theme_preset == p))
                    .on_press(Message::SetThemePreset(p)),
                t("tip.theme"),
                TipPos::Top,
            ));
        }

        let mut accent_row = row![].spacing(6);
        for a in AccentPreset::ALL {
            accent_row = accent_row.push(tip(
                button(text(a.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.accent_preset == a))
                    .on_press(Message::SetAccentPreset(a)),
                t("tip.accent"),
                TipPos::Top,
            ));
        }

        let mut card_row = row![].spacing(6);
        for c in CardStyle::ALL {
            card_row = card_row.push(tip(
                button(text(c.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.card_style == c))
                    .on_press(Message::SetCardStyle(c)),
                t("tip.card_style"),
                TipPos::Top,
            ));
        }

        let mut radius_row = row![].spacing(6);
        for r in CornerRadius::ALL {
            radius_row = radius_row.push(tip(
                button(text(r.label()).size(theme::fs(11.5)))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.ui_settings.corner_radius == r))
                    .on_press(Message::SetCornerRadius(r)),
                t("tip.corner_radius"),
                TipPos::Top,
            ));
        }

        let surface_col = column![
            text(t("settings.card_style"))
                .size(theme::fs(11.5))
                .color(theme::TEXT_SECONDARY),
            scrollable(card_row).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )),
        ]
        .spacing(6);

        let radius_col = column![
            text(t("settings.corner_radius"))
                .size(theme::fs(11.5))
                .color(theme::TEXT_SECONDARY),
            scrollable(radius_row).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )),
        ]
        .spacing(6);

        let surface_and_radius: Element<'_, Message> = if is_mobile {
            column![surface_col, radius_col].spacing(10).into()
        } else {
            row![surface_col, space::horizontal().width(16), radius_col]
                .align_y(Alignment::Start)
                .into()
        };

        let bg_toggle = tip(
            button(text(if self.ui_settings.backdrop_enabled {
                t("settings.bg_on")
            } else {
                t("settings.bg_off")
            })
            .size(theme::fs(11.5)))
            .padding([6, 12])
            .style(theme::toggle_pill_style(self.ui_settings.backdrop_enabled))
            .on_press(Message::ToggleBackdropEnabled),
            t("tip.bg_toggle"),
            TipPos::Top,
        );

        let darkness_lbl = text(format!(
            "{}: {}%",
            t("settings.backdrop_darkness"),
            (self.ui_settings.backdrop_darkness * 100.0).round() as i32
        ))
        .size(theme::fs(12.0))
        .color(theme::TEXT_SECONDARY);
        let darkness_slider = tip(
            slider(
                0.35_f32..=0.96_f32,
                self.ui_settings.backdrop_darkness,
                Message::SetBackdropDarkness,
            )
            .step(0.02_f32)
            .style(theme::amber_slider_style),
            t("tip.backdrop_darkness"),
            TipPos::Top,
        );
        let darkness_ctrl: Element<'_, Message> = if is_mobile {
            column![
                row![darkness_lbl.width(Length::Fill), bg_toggle]
                    .spacing(8)
                    .align_y(Alignment::Center),
                darkness_slider,
            ]
            .spacing(6)
            .into()
        } else {
            row![darkness_lbl.width(Length::Fixed(230.0)), darkness_slider, bg_toggle]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        };

        let halo_lbl = text(format!(
            "{}: {}%",
            t("settings.halo_intensity"),
            (self.ui_settings.halo_intensity * 100.0).round() as i32
        ))
        .size(theme::fs(12.0))
        .color(theme::TEXT_SECONDARY);
        let halo_slider = tip(
            slider(
                0.0_f32..=1.0_f32,
                self.ui_settings.halo_intensity,
                Message::SetHaloIntensity,
            )
            .step(0.05_f32)
            .style(theme::amber_slider_style),
            t("tip.halo_intensity"),
            TipPos::Top,
        );
        let halo_ctrl: Element<'_, Message> = if is_mobile {
            column![halo_lbl, halo_slider].spacing(6).into()
        } else {
            row![halo_lbl.width(Length::Fixed(230.0)), halo_slider]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        };

        let font_lbl = text(format!(
            "{}: {}%",
            t("settings.font_scale"),
            (self.ui_settings.font_scale * 100.0).round() as i32
        ))
        .size(theme::fs(12.0))
        .color(theme::TEXT_SECONDARY);
        let font_slider = tip(
            slider(
                0.88_f32..=1.25_f32,
                self.ui_settings.font_scale,
                Message::SetFontScale,
            )
            .step(0.02_f32)
            .style(theme::amber_slider_style),
            t("tip.font_scale"),
            TipPos::Top,
        );
        let font_ctrl: Element<'_, Message> = if is_mobile {
            column![font_lbl, font_slider].spacing(6).into()
        } else {
            row![font_lbl.width(Length::Fixed(230.0)), font_slider]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        };

        container(
            column![
                row![
                    text(t("settings.appearance_title"))
                        .size(theme::fs(15.0))
                        .color(theme::TEXT_PRIMARY)
                        .width(Length::Fill),
                    tip(
                        button(text(t("settings.reset")).size(theme::fs(11.5)))
                            .padding([6, 12])
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::ResetAppearance),
                        t("tip.reset_appearance"),
                        TipPos::Left,
                    ),
                ]
                .align_y(Alignment::Center),
                text(t("settings.language")).size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                scrollable(lang_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )),
                text(t("settings.theme_base")).size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                scrollable(theme_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )),
                text(t("settings.accent_color")).size(theme::fs(11.5)).color(theme::TEXT_SECONDARY),
                scrollable(accent_row).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )),
                surface_and_radius,
                darkness_ctrl,
                halo_ctrl,
                font_ctrl,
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

    /// Overlay limpio para elegir destino al descargar una canción, un álbum, un lote o contenido de Explorar.
    pub(crate) fn view_download_modal(&self) -> Option<Element<'_, Message>> {
        if self.download_modal_items.is_empty() && self.pending_catalog_download.is_none() {
            return None;
        }
        let (modal_title, modal_sub, modal_prompt, album_label, artist_label) =
            if let Some(ref cat_dl) = self.pending_catalog_download {
                match cat_dl {
                    crate::PendingCatalogDownload::Track(t) => (
                        "Descargar canción (Explorar)".to_string(),
                        format!("{} — {}", t.artist, t.title),
                        "Se resolverá automáticamente vía MusicMP3 / SoundCloud / Audius / yt-dlp.".to_string(),
                        if t.album.trim().is_empty() {
                            "Singles".to_string()
                        } else {
                            t.album.clone()
                        },
                        t.artist.clone(),
                    ),
                    crate::PendingCatalogDownload::Album(al) => (
                        "Descargar álbum completo (Explorar)".to_string(),
                        format!("{} — {}", al.artist, al.title),
                        "Se buscarán y encolarán todas las pistas automáticamente.".to_string(),
                        al.title.clone(),
                        al.artist.clone(),
                    ),
                    crate::PendingCatalogDownload::Tracks { label, tracks } => (
                        format!("Descargar selección ({})", tracks.len()),
                        label.clone(),
                        "Cada canción se resolverá y añadirá a la cola de descargas.".to_string(),
                        "Artista / Álbum".to_string(),
                        label.clone(),
                    ),
                }
            } else {
                let first = &self.download_modal_items[0];
                let count = self.download_modal_items.len();
                let albums_n = self
                    .download_modal_items
                    .iter()
                    .filter(|i| i.kind == ainsuca_online::StreamingKind::Album)
                    .count();
                let tracks_n = count - albums_n;
                let alb_lbl = if count == 1 {
                    crate::downloads::album_folder_for_item(first)
                } else {
                    "Artista / Álbum".to_string()
                };
                if count == 1 {
                    let t = if albums_n == 1 {
                        "Descargar álbum completo"
                    } else {
                        "Descargar canción"
                    };
                    (
                        t.to_string(),
                        format!("{} — {}", first.artist, first.title),
                        format!("¿Dónde deseas guardar este contenido de {}?", first.source),
                        alb_lbl,
                        first.artist.clone(),
                    )
                } else {
                    (
                        format!("Descargar lote ({count})"),
                        format!("{albums_n} álbumes · {tracks_n} canciones seleccionados"),
                        "Las pistas se añadirán a la cola de descargas.".to_string(),
                        alb_lbl,
                        String::new(),
                    )
                }
            };
        let has_downloads_dir = !self.ui_settings.downloads_dir.trim().is_empty();
        let has_music_dir = self.primary_music_dir().is_some();

        let dl_btn: Element<'_, Message> = if has_downloads_dir {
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
            })
            .into()
        } else {
            container(
                text("Configura una carpeta de descargas en Ajustes.")
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_MUTED),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(theme::bento_card_style)
            .into()
        };

        let org_btn: Element<'_, Message> = if has_music_dir {
            button(
                column![
                    text("Organizar en Biblioteca (Artista / Álbum)")
                        .size(theme::fs(13.0))
                        .color(theme::INK_ON_LIGHT),
                    text(if !artist_label.is_empty() {
                        format!(
                            "{} / {}",
                            truncate(&artist_label, 22),
                            truncate(&album_label, 22)
                        )
                    } else {
                        "Cada canción organizada por su Artista / Álbum".to_string()
                    })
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
            })
            .into()
        } else {
            container(
                text("Configura una carpeta de música en Ajustes para organizar automáticamente.")
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_MUTED),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(theme::bento_card_style)
            .into()
        };

        let card = container(
            column![
                row![
                    icon(Icon::Download, 18.0, theme::accent_light()),
                    text(modal_title)
                        .size(theme::fs(16.0))
                        .color(theme::TEXT_PRIMARY)
                        .width(Length::Fill),
                    text("Esc")
                        .size(theme::fs(10.5))
                        .color(theme::TEXT_MUTED),
                    button(icon(Icon::Close, 15.0, theme::TEXT_SECONDARY))
                        .padding(4)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::CloseDownloadModal),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(modal_sub)
                    .size(theme::fs(13.5))
                    .color(theme::TEXT_PRIMARY),
                text(modal_prompt)
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY),
                dl_btn,
                org_btn,
                if !self.downloads.is_empty() {
                    Element::from(
                        button(
                            row![
                                icon(Icon::Download, 13.0, theme::TEXT_SECONDARY),
                                text(format!("Ver cola de descargas ({})", self.downloads.len()))
                                    .size(theme::fs(12.0)),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 12])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::OpenDownloadsQueue),
                    )
                } else {
                    space::vertical().height(0).into()
                },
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
                    text_input("O crear nueva playlist…", &self.picker_playlist_name)
                        .on_input(Message::PickerPlaylistNameChanged)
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
