pub mod format_badge;
pub mod knurled_knob;
pub mod toggle_switch;
pub mod vfd_display;
pub mod vu_meter;

pub use format_badge::*;
pub use knurled_knob::*;
pub use toggle_switch::*;
pub use vfd_display::*;
pub use vu_meter::*;

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Pos2, Rect, Vec2};

    #[test]
    fn custom_controls_reserve_their_visible_labels_including_rtl_layout() {
        for rtl in [false, true] {
            let ctx = egui::Context::default();
            crate::ui::apply_audiophile_style(&ctx);
            let mut toggle_rect = Rect::NOTHING;
            let mut knob_rect = Rect::NOTHING;
            let mut value = false;
            let mut volume = 0.5;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600., 300.))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let layout = if rtl {
                            egui::Layout::right_to_left(egui::Align::Center)
                        } else {
                            egui::Layout::left_to_right(egui::Align::Center)
                        };
                        ui.with_layout(layout, |ui| {
                            toggle_rect =
                                toggle_switch(ui, &mut value, "Automatic inspection").rect;
                            ui.button("Adjacent button")
                                .on_hover_text("Must not cover toggle text");
                        });
                        knob_rect =
                            knurled_knob(ui, &mut volume, 0.0..=1.0, 24., "OUTPUT VOLUME", "%")
                                .rect;
                    });
                },
            );
            output.textures_delta.clear();
            let mut checked = 0;
            for clipped in output.shapes {
                if let egui::Shape::Text(text) = clipped.shape {
                    let content = text.galley.text();
                    let expected = if content == "Automatic inspection" {
                        Some(toggle_rect)
                    } else if content.starts_with("OUTPUT VOLUME:") {
                        Some(knob_rect)
                    } else {
                        None
                    };
                    if let Some(rect) = expected {
                        let text_rect = Rect::from_min_size(text.pos, text.galley.size());
                        assert!(
                            rect.expand(1.).contains_rect(text_rect),
                            "{content}: {text_rect:?} outside {rect:?}"
                        );
                        checked += 1;
                    }
                }
            }
            assert_eq!(checked, 2);
        }
    }

    #[test]
    fn transport_wraps_inside_narrow_panels() {
        for width in [360., 600., 1000.] {
            let ctx = egui::Context::default();
            crate::ui::apply_audiophile_style(&ctx);
            let mut state = crate::ui::views::TransportState::default();
            let mut volume = 0.5;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 700.))),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let right = ui.max_rect().right();
                        crate::ui::views::render_transport_deck(
                            ui,
                            false,
                            crate::ui::views::DeckStyle::Row,
                            &mut state,
                            false,
                            (0., 0.),
                            &mut volume,
                            0.,
                            12.,
                            || {},
                            || {},
                            || {},
                        );
                        assert!(
                            ui.min_rect().right() <= right + 1.,
                            "transport exceeds panel width {width}: {:?}",
                            ui.min_rect()
                        );
                    });
                },
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn toolbar_keeps_auto_inspection_control_inside_window() {
        for width in [900., 1100., 1280.] {
            let ctx = egui::Context::default();
            crate::ui::apply_audiophile_style(&ctx);
            let mut auto = true;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 700.))),
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::top("toolbar").show(ui, |ui| {
                        let right = ui.max_rect().right();
                        crate::ui::views::render_faceplate(
                            ui,
                            egui::TextureId::Managed(0),
                            false,
                            &mut auto,
                            || {},
                            || {},
                            || {},
                            || {},
                            || {},
                            || {},
                            || {},
                            |_| {},
                            |_| {},
                        );
                        assert!(
                            ui.min_rect().right() <= right + 1.,
                            "toolbar exceeds width {width}"
                        );
                    });
                },
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn thousand_file_library_only_paints_visible_file_cards() {
        let ctx = egui::Context::default();
        crate::ui::apply_audiophile_style(&ctx);
        let names: Vec<_> = (0..1000)
            .map(|i| format!("perf-file-{i:04}.flac"))
            .collect();
        let items: Vec<_> = names
            .iter()
            .map(|name| crate::ui::EntryViewItem {
                name,
                path: std::path::Path::new(name),
                status: "Ready",
                done: true,
                error: false,
                warnings: false,
                selected: false,
                meta: None,
                report: None,
            })
            .collect();
        let mut search = String::new();
        let mut filter = vt_audio_check::library::ListFilter::All;
        let mut paused = false;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300., 700.))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    crate::ui::render_tape_vault(
                        ui,
                        false,
                        1000,
                        1000,
                        &mut search,
                        &mut filter,
                        &mut paused,
                        &items,
                        false,
                    );
                });
            },
        );
        output.textures_delta.clear();
        let painted = output
            .shapes
            .iter()
            .filter(|s| {
                matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text().starts_with("perf-file-"))
            })
            .count();
        assert!(
            (1..=15).contains(&painted),
            "painted {painted} cards instead of the visible rows"
        );
    }
}
