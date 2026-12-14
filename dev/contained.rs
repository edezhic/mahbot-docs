//! Panic containment: a decoder panic over a malformed document is a report, not a crash, and its
//! trace on the harness's stderr would read as a harness failure rather than as the contained panic
//! it is.

use std::cell::Cell;
use std::sync::Once;

thread_local! {
    static CONTAINED: Cell<bool> = const { Cell::new(false) };
}

static HOOK: Once = Once::new();

/// Install the filtering hook once per process. A panic raised inside a contained region prints
/// nothing — the caller records it as a note — while every other thread's panic prints as usual.
fn install_hook() {
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !CONTAINED.with(Cell::get) {
                previous(info);
            }
        }));
    });
}

pub(crate) fn contain_panics<T>(f: impl FnOnce() -> T) -> std::thread::Result<T> {
    install_hook();
    let previous = CONTAINED.with(|flag| flag.replace(true));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    CONTAINED.with(|flag| flag.set(previous));
    result
}

/// The message a caught panic carried. Against another engine implementation its own assertion
/// text is the best diagnostic there is, so it is quoted rather than replaced by "it panicked".
pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic without a message".to_string())
}
