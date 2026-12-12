//! Real-time spectrum analyser and scrolling spectrogram shown while a region is playing.
use super::super::{materials, theme::*};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use vt_audio_check::{
    config::ColorMap,
    dsp::palette_for,
    live::{BANDS, FLOOR_DB, HISTORY, LiveAnalyzer},
};

pub fn render_live_analyzer(
    ui: &mut Ui,
    en: bool,
    analyzer: &LiveAnalyzer,
    texture: &mut Option<egui::TextureHandle>,
    colormap: ColorMap,
    playing: bool,
) {
    egui::CollapsingHeader::new(
        RichText::new(if en {
            "LIVE ANALYSER // SPECTRUM & SCROLLING SPECTROGRAM"
        } else {
            "PHÂN TÍCH TRỰC TIẾP // PHỔ TỨC THỜI & PHỔ CUỘN"
        })
        .size(11.0)
        .color(GOLD_MUTED),
    )
    .id_salt("live_analyzer")
    .default_open(true)
    .show(ui, |ui| {
        let width = ui.available_width().min(900.0);
        let height = 110.0;
        ui.horizontal(|ui| {
            // Instant spectrum: log-spaced bands, level bars and peak-hold ticks.
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(width * 0.48, height), egui::Sense::hover());
            materials::paint_recessed_chamber(ui.painter(), rect, 3.0);
            let inner = rect.shrink(3.0);
            let bar = inner.width() / BANDS as f32;
            for (i, (&level, &peak)) in analyzer.bands.iter().zip(&analyzer.peaks).enumerate() {
                let fraction = ((level - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
                let x = inner.left() + i as f32 * bar;
                let color = {
                    let c = palette_for(colormap, level);
                    Color32::from_rgb(c[0].max(40), c[1].max(40), c[2].max(40))
                };
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x, inner.bottom() - fraction * inner.height()),
                        Pos2::new(x + bar.max(1.0) - 0.5, inner.bottom()),
                    ),
                    0.0,
                    color,
                );
                let hold = ((peak - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
                if hold > 0.01 {
                    let y = inner.bottom() - hold * inner.height();
                    ui.painter().line_segment(
                        [Pos2::new(x, y), Pos2::new(x + bar.max(1.0) - 0.5, y)],
                        Stroke::new(1.0, Color32::WHITE),
                    );
                }
            }
            for (hz, label) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
                let fraction = (hz / 30.0f32).ln() / (analyzer.band_edge(BANDS) / 30.0).ln();
                if (0.0..=1.0).contains(&fraction) {
                    ui.painter().text(
                        Pos2::new(
                            inner.left() + fraction * inner.width(),
                            inner.bottom() - 11.0,
                        ),
                        egui::Align2::CENTER_TOP,
                        label,
                        egui::FontId::monospace(9.0),
                        TEXT_MUTED,
                    );
                }
            }

            // Scrolling spectrogram: newest column on the right, high frequencies on top.
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(width * 0.5, height), egui::Sense::hover());
            materials::paint_recessed_chamber(ui.painter(), rect, 3.0);
            if !analyzer.history.is_empty() {
                let offset = HISTORY - analyzer.history.len();
                let mut pixels = vec![0u8; HISTORY * BANDS * 4];
                for (x, column) in analyzer.history.iter().enumerate() {
                    for (band, &level) in column.iter().enumerate() {
                        let color = palette_for(colormap, level);
                        let index = ((BANDS - 1 - band) * HISTORY + x + offset) * 4;
                        pixels[index..index + 4]
                            .copy_from_slice(&[color[0], color[1], color[2], 255]);
                    }
                }
                let image = egui::ColorImage::from_rgba_unmultiplied([HISTORY, BANDS], &pixels);
                match texture {
                    Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                    None => {
                        *texture = Some(ui.ctx().load_texture(
                            "live-spectrogram",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                if let Some(texture) = texture {
                    ui.painter().image(
                        texture.id(),
                        rect.shrink(3.0),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
        });
        if !playing {
            ui.label(
                RichText::new(if en {
                    "Starts while audio plays."
                } else {
                    "Hiển thị khi đang nghe thử."
                })
                .size(11.0)
                .color(TEXT_MUTED),
            );
        }
    });
}
