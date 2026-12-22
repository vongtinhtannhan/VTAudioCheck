//! Which part of the spectrogram is on screen ("inspect the highs") and the line that marks
//! where the sound stops.
use vt_audio_check::{
    assessment::{SourceVerdict, VerdictLevel, khz_label},
    config::{Display, FreqWarp},
};

/// The evidence drawn across the spectrogram.
#[derive(Debug, PartialEq)]
pub struct CutMark {
    pub hz: f32,
    pub label: String,
    /// The verdict is "fake lossless" and this is why.
    pub alarm: bool,
}

pub fn cut_mark(verdict: &SourceVerdict, en: bool) -> Option<CutMark> {
    let hz = verdict.audio_up_to_hz?;
    let khz = khz_label(hz, en);
    let alarm = verdict.level == VerdictLevel::LikelyFake;
    let label = match (alarm, en) {
        (true, false) => format!("Cắt ở {khz} · giống MP3/AAC"),
        (true, true) => format!("Cut at {khz} · like MP3/AAC"),
        (false, false) => format!("Âm thanh tới {khz}"),
        (false, true) => format!("Sound up to {khz}"),
    };
    Some(CutMark {
        hz: hz as f32,
        label,
        alarm,
    })
}

/// The user's display on a linear axis up to Nyquist: what "inspect the highs" is drawn from.
pub fn linear(mut display: Display) -> Display {
    display.warp = FreqWarp::None;
    display.logarithmic = false;
    display.max_hz = None;
    display
}

pub fn is_linear(display: &Display) -> bool {
    display.warp == FreqWarp::None && !display.logarithmic && display.max_hz.is_none()
}

/// The frequency range on screen, on the axis of the image it is cut from.
pub struct View<'a> {
    display: &'a Display,
    rate: u32,
    /// Lowest frequency shown while inspecting the highs.
    floor: Option<f32>,
}

impl<'a> View<'a> {
    /// `focus` only takes effect once the image itself is linear.
    pub fn new(display: &'a Display, rate: u32, focus: bool, cut: Option<f32>) -> Self {
        let top = display.hz_at(1.0, rate);
        let floor = (focus && is_linear(display)).then(|| {
            if top <= 12_000. {
                return top / 2.;
            }
            // Keep at least 2 kHz of sound under the cut in view.
            cut.map_or(10_000., |hz| (hz - 2_000.).clamp(0., 10_000.))
        });
        Self {
            display,
            rate,
            floor,
        }
    }
    pub fn focused(&self) -> bool {
        self.floor.is_some()
    }
    /// Frequency at `fraction` of the height, counted from the bottom.
    pub fn hz_at(&self, fraction: f32) -> f32 {
        match self.floor {
            Some(low) => low + fraction * (self.display.hz_at(1.0, self.rate) - low),
            None => self.display.hz_at(fraction, self.rate),
        }
    }
    /// Height (0 bottom, 1 top) of `hz`, or `None` when it is off screen.
    pub fn fraction_of(&self, hz: f32) -> Option<f32> {
        let fraction = match self.floor {
            Some(low) => (hz - low) / (self.display.hz_at(1.0, self.rate) - low),
            None => self.display.fraction_at(hz, self.rate),
        };
        (0.0..=1.0).contains(&fraction).then_some(fraction)
    }
    /// Share of each channel's image, from its top, that is on screen.
    pub fn visible(&self) -> f32 {
        self.floor
            .map_or(1.0, |low| 1.0 - low / self.display.hz_at(1.0, self.rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(level: VerdictLevel, hz: Option<f64>) -> SourceVerdict {
        SourceVerdict {
            level,
            title: String::new(),
            summary: String::new(),
            advice: String::new(),
            estimated_source: None,
            audio_up_to_hz: hz,
            format_limit_hz: 22050.,
            checks: Vec::new(),
            clean_checks: 0,
            applicable_checks: 0,
        }
    }

    #[test]
    fn mark_names_the_cut_only_for_fake_lossless() {
        let fake = cut_mark(&verdict(VerdictLevel::LikelyFake, Some(16000.)), false).unwrap();
        assert_eq!(fake.label, "Cắt ở 16,0 kHz · giống MP3/AAC");
        assert!(fake.alarm && fake.hz == 16000.);
        let real = cut_mark(&verdict(VerdictLevel::LikelyGenuine, Some(21900.)), false).unwrap();
        assert_eq!(real.label, "Âm thanh tới 21,9 kHz");
        assert!(!real.alarm);
        assert_eq!(cut_mark(&verdict(VerdictLevel::Unknown, None), false), None);
    }

    #[test]
    fn inspecting_the_highs_spreads_the_top_of_a_linear_image() {
        let display = linear(Display {
            logarithmic: true,
            max_hz: Some(18000.),
            ..Display::default()
        });
        assert!(is_linear(&display));
        let view = View::new(&display, 44100, true, Some(16000.));
        assert!(view.focused());
        assert_eq!(view.hz_at(0.0), 10000.);
        assert_eq!(view.hz_at(1.0), 22050.);
        assert_eq!(view.fraction_of(22050.), Some(1.0));
        assert_eq!(view.fraction_of(9000.), None);
        assert!((view.visible() - 12050. / 22050.).abs() < 1e-6);
    }

    #[test]
    fn the_floor_stays_below_a_low_cut() {
        let display = Display::default();
        let view = View::new(&display, 44100, true, Some(8000.));
        assert!(view.hz_at(0.0) <= 6000.);
        // A low sample rate has nothing above 10 kHz: show the upper half.
        assert_eq!(View::new(&display, 16000, true, None).hz_at(0.0), 4000.);
    }

    #[test]
    fn a_log_image_is_never_cropped() {
        let display = Display {
            logarithmic: true,
            ..Display::default()
        };
        let view = View::new(&display, 44100, true, None);
        assert!(!view.focused());
        assert_eq!(view.visible(), 1.0);
        assert_eq!(
            view.fraction_of(16000.),
            Some(display.fraction_at(16000., 44100))
        );
    }
}
