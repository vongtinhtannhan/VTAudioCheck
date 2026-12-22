//! Startup update check and the "new version" window.
use super::App;
use eframe::egui;
use std::sync::mpsc::{Receiver, TryRecvError};
use vt_audio_check::update::{self, Release};

#[derive(Default)]
pub(super) struct UpdateState {
    pending: Option<Receiver<Release>>,
    found: Option<Release>,
}

/// Asks the store for the latest version on a thread, unless the user switched it off.
/// A failed request is silent: being offline is normal.
/// Unit tests build the whole `App`, so they never reach the real store.
fn start_check(enabled: bool) -> Option<Receiver<Release>> {
    if !enabled || cfg!(test) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok(release) = update::fetch() {
            let _ = tx.send(release);
        }
    });
    Some(rx)
}

impl UpdateState {
    pub(super) fn start(enabled: bool) -> Self {
        Self {
            pending: start_check(enabled),
            found: None,
        }
    }

    fn poll(&mut self, current: &str) {
        let Some(answer) = self.pending.as_ref().map(Receiver::try_recv) else {
            return;
        };
        match answer {
            Err(TryRecvError::Empty) => return,
            Ok(release) if update::is_newer(current, &release.version) => {
                self.found = Some(release);
            }
            // An older version, or the request failed and dropped its sender.
            _ => {}
        }
        self.pending = None;
    }
}

impl App {
    pub(super) fn update_ui(&mut self, ctx: &egui::Context) {
        self.update.poll(env!("CARGO_PKG_VERSION"));
        if self.update.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        let Some(release) = &self.update.found else {
            return;
        };
        let en = self.prefs.language == "en";
        let mut open = true;
        egui::Window::new(if en { "New version" } else { "Có bản mới" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!(
                    "VT Audio Check {} {}",
                    release.version,
                    if en {
                        "is available."
                    } else {
                        "đã phát hành."
                    }
                ));
                ui.hyperlink_to(
                    if en {
                        "Open the download page"
                    } else {
                        "Mở trang tải về"
                    },
                    &release.url,
                );
            });
        if !open {
            self.update.found = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::app_with;

    fn answer(app: &mut App, version: &str) {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Release {
            version: version.into(),
            url: "https://example.com".into(),
        })
        .unwrap();
        app.update.pending = Some(rx);
        app.update.poll(env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn the_check_is_on_by_default_and_sends_nothing_when_switched_off() {
        assert!(vt_audio_check::config::Settings::default().update_notice);
        assert!(start_check(false).is_none());
    }

    #[test]
    fn unit_tests_never_ask_the_store() {
        assert!(start_check(true).is_none());
        let (app, _dir) = app_with(0);
        assert!(app.update.pending.is_none());
    }

    #[test]
    fn a_failed_request_stops_waiting() {
        let (mut app, _dir) = app_with(0);
        let (tx, rx) = std::sync::mpsc::channel::<Release>();
        app.update.pending = Some(rx);
        app.update.poll("1.0.0");
        assert!(app.update.pending.is_some(), "still in flight");
        // A request that fails drops the sender without answering.
        drop(tx);
        app.update.poll("1.0.0");
        assert!(app.update.pending.is_none());
    }

    #[test]
    fn only_a_newer_version_is_announced() {
        let (mut app, _dir) = app_with(0);
        answer(&mut app, "0.0.1");
        assert!(app.update.found.is_none());
        answer(&mut app, "999.0.0");
        assert_eq!(app.update.found.as_ref().unwrap().version, "999.0.0");
    }
}
