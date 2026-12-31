//! Animated 1-line mini-broom scan progress spinner on stderr (`indicatif`).

use crate::scan::ScanEvent;
use crate::ui::art;
use indicatif::{ProgressBar, ProgressStyle};
use std::io::IsTerminal;
use std::sync::mpsc;
use std::thread::JoinHandle;

pub struct ScanSpinner;

impl ScanSpinner {
    pub fn spawn(
        total: usize,
        rx: mpsc::Receiver<ScanEvent>,
        show: bool,
        unicode: bool,
    ) -> JoinHandle<()> {
        std::thread::spawn(move || {
            if !show {
                while rx.recv().is_ok() {}
                return;
            }
            let pb = ProgressBar::new(total as u64);
            let broom_frames = if unicode {
                art::SPINNER_BROOM_UNICODE
            } else {
                art::SPINNER_BROOM_ASCII
            };
            let progress_chars = if unicode { "█░" } else { "#-" };
            let template = " {spinner} [{bar:24}] {pos}/{len} rules  {msg}";
            let style = ProgressStyle::with_template(template)
                .unwrap_or_else(|_| ProgressStyle::default_bar())
                .tick_strings(&[
                    broom_frames[0],
                    broom_frames[1],
                    broom_frames[2],
                    broom_frames[3],
                    if unicode { "  ✓  " } else { "  v  " },
                ])
                .progress_chars(progress_chars);
            pb.set_style(style);
            pb.set_message(if unicode {
                "scanning…"
            } else {
                "scanning..."
            });
            pb.enable_steady_tick(std::time::Duration::from_millis(90));
            while let Ok(ev) = rx.recv() {
                if let ScanEvent::RuleDone { id, done, total } = ev {
                    pb.set_length(total as u64);
                    pb.set_position(done as u64);
                    pb.set_message(id);
                }
            }
            pb.finish_and_clear();
        })
    }
}

pub struct RuleProgress {
    pb: Option<ProgressBar>,
}

impl RuleProgress {
    pub fn new(_total: usize, requested: bool) -> Self {
        let show = requested && std::io::stderr().is_terminal();
        let pb = if show {
            let pb = ProgressBar::new_spinner();
            pb.set_style(
                ProgressStyle::with_template(" {spinner} {msg}")
                    .unwrap_or_else(|_| ProgressStyle::default_spinner())
                    .tick_strings(&art::SPINNER_BROOM_ASCII),
            );
            pb.enable_steady_tick(std::time::Duration::from_millis(90));
            Some(pb)
        } else {
            None
        };
        Self { pb }
    }

    pub fn start(&self) {
        if let Some(pb) = &self.pb {
            pb.set_message("sweeping...");
        }
    }

    pub fn start_rule(&self, id: &str) {
        if let Some(pb) = &self.pb {
            pb.set_message(format!("sweeping {id}"));
        }
    }

    pub fn update_rule(&self, _msg: &str) {}

    pub fn finish_rule(&self) {}

    pub fn finish(&self) {
        if let Some(pb) = &self.pb {
            pb.finish_and_clear();
        }
    }
}

impl Default for RuleProgress {
    fn default() -> Self {
        Self::new(0, false)
    }
}
