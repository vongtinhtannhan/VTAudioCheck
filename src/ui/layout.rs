//! Which of the three spectrum layouts is on screen, and how tall the spectrogram gets.
use vt_audio_check::config::Layout;

/// Spectrogram height: everything left over once `below` is set aside, with a floor below which
/// the page scrolls instead.
pub fn spectrum_height(available: f32, below: f32, channels: usize) -> f32 {
    let floor = (channels as f32 * 120.0).clamp(200.0, 420.0);
    (available - below).max(floor)
}

/// Tracks the full-spectrum view, which F11 opens and closes on top of the chosen layout.
#[derive(Default)]
pub struct LayoutState {
    applied: Option<Layout>,
    full: bool,
}

impl LayoutState {
    /// `toggle` is F11 (or the button); `has_files` is false on the start screen, which always
    /// keeps the toolbar and the file list.
    pub fn update(&mut self, chosen: Layout, toggle: bool, has_files: bool) -> Layout {
        if self.applied != Some(chosen) {
            self.applied = Some(chosen);
            self.full = chosen == Layout::FullSpectrum;
        }
        if toggle && has_files {
            self.full = !self.full;
        }
        match chosen {
            _ if self.full && has_files => Layout::FullSpectrum,
            Layout::SideMeters => Layout::SideMeters,
            _ => Layout::Flexible,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrogram_takes_the_free_height_down_to_a_floor() {
        assert_eq!(spectrum_height(900.0, 200.0, 2), 700.0);
        assert_eq!(spectrum_height(300.0, 200.0, 2), 240.0);
        assert_eq!(spectrum_height(100.0, 200.0, 1), 200.0);
        assert_eq!(spectrum_height(100.0, 0.0, 6), 420.0);
    }

    #[test]
    fn f11_opens_and_closes_the_full_view() {
        let mut state = LayoutState::default();
        assert_eq!(
            state.update(Layout::SideMeters, false, true),
            Layout::SideMeters
        );
        assert_eq!(
            state.update(Layout::SideMeters, true, true),
            Layout::FullSpectrum
        );
        assert_eq!(
            state.update(Layout::SideMeters, false, true),
            Layout::FullSpectrum
        );
        assert_eq!(
            state.update(Layout::SideMeters, true, true),
            Layout::SideMeters
        );
    }

    #[test]
    fn choosing_full_spectrum_can_still_be_left() {
        let mut state = LayoutState::default();
        assert_eq!(
            state.update(Layout::FullSpectrum, false, true),
            Layout::FullSpectrum
        );
        assert_eq!(
            state.update(Layout::FullSpectrum, true, true),
            Layout::Flexible
        );
        // Choosing another layout and then this one again opens it again.
        state.update(Layout::Flexible, false, true);
        assert_eq!(
            state.update(Layout::FullSpectrum, false, true),
            Layout::FullSpectrum
        );
    }

    #[test]
    fn start_screen_keeps_the_toolbar() {
        let mut state = LayoutState::default();
        assert_eq!(
            state.update(Layout::FullSpectrum, true, false),
            Layout::Flexible
        );
        assert_eq!(
            state.update(Layout::FullSpectrum, false, true),
            Layout::FullSpectrum
        );
    }
}
