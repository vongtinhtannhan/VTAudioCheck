use super::super::{theme::*, widgets};
use eframe::egui::{self, RichText, Stroke, Ui, Vec2};
use vt_audio_check::model::clock;

#[derive(Default)]
pub struct TransportState {
    pub vu_left: widgets::VuMeterState,
    pub vu_right: widgets::VuMeterState,
    /// Frame time of the last needle step.
    updated: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DeckStyle {
    /// One row under the spectrogram.
    Row,
    /// A column beside it.
    Column,
    /// Buttons and volume only.
    Bar,
}

#[allow(clippy::too_many_arguments)]
pub fn render_transport_deck(
    ui: &mut Ui,
    en: bool,
    style: DeckStyle,
    state: &mut TransportState,
    is_playing: bool,
    current_levels: (f32, f32),
    volume: &mut f32,
    start_time: f64,
    end_time: f64,
    on_play: impl FnOnce(),
    on_play_10s: impl FnOnce(),
    on_stop: impl FnOnce(),
) {
    // Measured, not `stable_dt`: that one assumes the display rate when repaints are spaced out,
    // and the repaint rate changes with the other animations.
    let now = ui.input(|i| i.time);
    let dt = (now - state.updated.replace(now).unwrap_or(now)).clamp(0.001, 0.1) as f32;

    // Convert linear peak amplitude (0.0 .. 1.0) to dB (-60.0 .. +3.0)
    let to_db = |val: f32| -> f32 {
        if val <= 1e-4 {
            -60.0
        } else {
            20.0 * val.log10()
        }
    };

    let target_db_l = if is_playing {
        to_db(current_levels.0)
    } else {
        -60.0
    };
    let target_db_r = if is_playing {
        to_db(current_levels.1)
    } else {
        -60.0
    };

    state.vu_left.update(target_db_l, dt);
    state.vu_right.update(target_db_r, dt);

    // ~30 fps is smooth for the needles (levels update every 20 ms) and, unlike an unthrottled
    // `request_repaint()`, does not redraw the whole window at the display refresh rate. Keep
    // animating after playback stops until the needles have fallen back to rest.
    let needles_moving = [&state.vu_left, &state.vu_right]
        .iter()
        .any(|vu| vu.current_angle > -0.74 || vu.velocity.abs() > 0.01);
    if is_playing || needles_moving {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }

    let play = |ui: &mut Ui| {
        let play_btn = egui::Button::new(
            RichText::new(if is_playing {
                "> PLAYING"
            } else {
                "> PLAY REGION"
            })
            .strong()
            .color(if is_playing { TEXT_DARK } else { TEXT_PRIMARY }),
        )
        .fill(if is_playing { VFD_TEAL } else { CARD_BG })
        .stroke(Stroke::new(
            1.0,
            if is_playing { VFD_TEAL } else { BEZEL_STROKE },
        ));
        if ui.add(play_btn).clicked() {
            on_play();
        }
        if ui
            .button(RichText::new("PLAY 10s").color(TEXT_PRIMARY))
            .clicked()
        {
            on_play_10s();
        }
        let stop_btn = egui::Button::new(RichText::new("STOP").strong().color(TEXT_PRIMARY))
            .fill(if is_playing { SIGNAL_RUBY } else { CARD_BG });
        if ui.add(stop_btn).clicked() {
            on_stop();
        }
    };
    let slider = |ui: &mut Ui, volume: &mut f32| {
        let mut percent = *volume * 100.0;
        if ui
            .add(egui::Slider::new(&mut percent, 0.0..=100.0).suffix("%"))
            .changed()
        {
            *volume = percent / 100.0;
        }
    };
    let volume_label = if en { "OUTPUT" } else { "ÂM LƯỢNG" };
    let timecode = format!("{} — {}", clock(start_time), clock(end_time));

    egui::Frame::new()
        .fill(FACEPLATE_BG)
        .corner_radius(6)
        .inner_margin(8.0)
        .show(ui, |ui| match style {
            DeckStyle::Row => {
                ui.horizontal_wrapped(|ui| {
                    let meter = Vec2::new(118.0, 72.0);
                    widgets::show_vu_meter(ui, &mut state.vu_left, "CH-L", target_db_l, meter);
                    widgets::show_vu_meter(ui, &mut state.vu_right, "CH-R", target_db_r, meter);
                    play(ui);
                    widgets::vfd_panel(ui, "TIME REGION", &timecode, 174.0);
                    // One block, so that it moves to the next row as a whole.
                    ui.allocate_ui_with_layout(
                        Vec2::new(176.0, 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().slider_width = 56.0;
                            ui.label(RichText::new(volume_label).size(10.0).color(GOLD_MUTED));
                            slider(ui, volume);
                        },
                    );
                });
            }
            DeckStyle::Column => {
                ui.vertical(|ui| {
                    let meter = Vec2::new(ui.available_width(), 100.0);
                    widgets::show_vu_meter(ui, &mut state.vu_left, "CH-L", target_db_l, meter);
                    widgets::show_vu_meter(ui, &mut state.vu_right, "CH-R", target_db_r, meter);
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(play);
                    ui.add_space(4.0);
                    widgets::vfd_panel(ui, "TIME REGION", &timecode, meter.x);
                    ui.add_space(4.0);
                    ui.label(RichText::new(volume_label).size(10.0).color(GOLD_MUTED));
                    slider(ui, volume);
                });
            }
            DeckStyle::Bar => {
                ui.horizontal_wrapped(|ui| {
                    play(ui);
                    ui.label(RichText::new(timecode).monospace().color(VFD_TEAL));
                    ui.label(RichText::new(volume_label).size(10.0).color(GOLD_MUTED));
                    slider(ui, volume);
                });
            }
        });
}
