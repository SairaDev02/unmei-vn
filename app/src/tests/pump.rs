use super::*;

#[test]
fn a_condition_flipped_after_more_than_64_updates_still_passes() {
    let mut app = headless_app();
    let flag = Arc::new(AtomicBool::new(false));
    let setter = Arc::clone(&flag);
    let flipper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        setter.store(true, Ordering::SeqCst);
    });

    let mut checks = 0u32;
    pump_until(&mut app, "the delayed flag", |_| {
        checks += 1;
        flag.load(Ordering::SeqCst)
    });

    flipper.join().expect("flipper thread");
    assert!(checks > 64, "the wait outlasted 64 updates, got {checks}");
}

#[test]
#[should_panic(expected = "waiting for the flag that never flips")]
fn a_condition_that_never_holds_panics_naming_what_was_awaited() {
    let mut app = headless_app();
    pump_until_within(
        &mut app,
        Duration::from_millis(100),
        "the flag that never flips",
        |_| false,
    );
}
