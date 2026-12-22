//! Its own target: rustc reports a private field only when name resolution found nothing else
//! wrong in the crate, and main.rs is all resolution errors.

fn main() {
    let _ = lingxia::LogicLauncher { _sealed: () };
}
