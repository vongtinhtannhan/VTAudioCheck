use super::super::{theme::*, widgets};
use eframe::egui::{self, RichText, Stroke, Ui, Vec2};
use vt_audio_check::model::clock;

#[derive(Default)]
pub struct TransportState {
    pub vu_left: widgets::VuMeterState,
    pub vu_right: widgets::VuMeterState,
}

#[allow(clippy::too_many_arguments)]
pub fn render_transport_deck(
    ui: &mut Ui,
    en: bool,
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
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1);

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

    egui::Frame::new()
        .fill(FACEPLATE_BG)
        .corner_radius(6)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // 1. Dual Analog Stereo VU Meters
                let meter_size = Vec2::new(165.0, 95.0);
                widgets::show_vu_meter(ui, &mut state.vu_left, "CH-L", target_db_l, meter_size);
                ui.add_space(4.0);
                widgets::show_vu_meter(ui, &mut state.vu_right, "CH-R", target_db_r, meter_size);

                ui.add_space(14.0);

                // 2. Transport Buttons (Reel-to-Reel style)
                ui.allocate_ui_with_layout(
                    Vec2::new(280.0, 104.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.label(
                            RichText::new("TRANSPORT // MASTER MONITOR")
                                .size(10.0)
                                .color(GOLD_MUTED),
                        );
                        ui.add_space(2.0);

                        ui.horizontal_wrapped(|ui| {
                            // Play Button
                            let play_btn = egui::Button::new(
                                RichText::new(if is_playing {
                                    "> PLAYING"
                                } else {
                                    "> PLAY REGION"
                                })
                                .strong()
                                .color(if is_playing {
                                    TEXT_DARK
                                } else {
                                    TEXT_PRIMARY
                                }),
                            )
                            .fill(if is_playing { VFD_TEAL } else { CARD_BG })
                            .stroke(Stroke::new(
                                1.0,
                                if is_playing { VFD_TEAL } else { BEZEL_STROKE },
                            ));

                            if ui.add(play_btn).clicked() {
                                on_play();
                            }

                            // 10s Preview Button
                            if ui
                                .button(RichText::new("PLAY 10s").color(TEXT_PRIMARY))
                                .clicked()
                            {
                                on_play_10s();
                            }

                            // Stop Button
                            let stop_btn = egui::Button::new(
                                RichText::new("STOP").strong().color(TEXT_PRIMARY),
                            )
                            .fill(if is_playing {
                                SIGNAL_RUBY
                            } else {
                                CARD_BG
                            });
                            if ui.add(stop_btn).clicked() {
                                on_stop();
                            }
                        });

                        ui.add_space(4.0);
                        let timecode = format!("{} — {}", clock(start_time), clock(end_time));
                        widgets::vfd_panel(ui, "TIME REGION", &timecode, 185.0);
                    },
                );

                ui.add_space(12.0);

                // 3. Knurled Output Attenuator Potentiometer
                ui.allocate_ui_with_layout(
                    Vec2::new(130.0, 120.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().slider_width = 75.0;
                        widgets::knurled_knob(
                            ui,
                            volume,
                            0.0..=1.0,
                            24.0,
                            if en { "OUTPUT" } else { "ÂM LƯỢNG" },
                            "%",
                        );
                        let mut percent = *volume * 100.0;
                        if ui
                            .add(egui::Slider::new(&mut percent, 0.0..=100.0).suffix("%"))
                            .changed()
                        {
                            *volume = percent / 100.0;
                        }
                    },
                );
            });
        });
}
