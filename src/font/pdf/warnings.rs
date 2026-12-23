//! The interpreter warnings one PDF page raised, counted per fact across its interpretations.
//!
//! A page is interpreted more than once — the survey, then each drawing pass — so the same warning
//! repeats. Each interpretation's counts are merged by taking the largest, so a fact is reported
//! once on its page however many interpretations met it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hayro_current::hayro_interpret::{InterpreterWarning, WarningSinkFn};

#[derive(Default)]
pub(crate) struct Warnings {
    unsupported_font: usize,
    image_decode_failure: usize,
}

impl Warnings {
    /// Run one interpretation with a warning sink, merging what it raised into this page's facts.
    pub(crate) fn interpretation<T>(&mut self, run: impl FnOnce(&WarningSinkFn) -> T) -> T {
        let seen = Arc::new(Seen::default());
        let sink: WarningSinkFn = {
            let seen = Arc::clone(&seen);
            Arc::new(move |warning| match warning {
                InterpreterWarning::UnsupportedFont => {
                    seen.unsupported_font.fetch_add(1, Ordering::Relaxed);
                }
                InterpreterWarning::ImageDecodeFailure => {
                    seen.image_decode_failure.fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            })
        };
        let answer = run(&sink);
        self.unsupported_font = self
            .unsupported_font
            .max(seen.unsupported_font.load(Ordering::Relaxed));
        self.image_decode_failure = self
            .image_decode_failure
            .max(seen.image_decode_failure.load(Ordering::Relaxed));
        answer
    }

    pub(crate) fn unsupported_font(&self) -> bool {
        self.unsupported_font > 0
    }

    pub(crate) fn image_decode_failure(&self) -> usize {
        self.image_decode_failure
    }
}

#[derive(Default)]
struct Seen {
    unsupported_font: AtomicUsize,
    image_decode_failure: AtomicUsize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fact_repeated_by_another_interpretation_is_counted_once() {
        let mut warnings = Warnings::default();
        for _ in 0..3 {
            warnings.interpretation(|sink| {
                sink(InterpreterWarning::UnsupportedFont);
                sink(InterpreterWarning::ImageDecodeFailure);
                sink(InterpreterWarning::ImageDecodeFailure);
            });
        }
        assert!(warnings.unsupported_font());
        assert_eq!(warnings.image_decode_failure(), 2);
    }
}
