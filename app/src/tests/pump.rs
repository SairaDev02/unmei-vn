use super::*;

#[test]
fn a_condition_that_holds_after_more_than_64_updates_still_passes() {
    let mut app = headless_app();
    let mut checks = 0u32;
    pump_until(&mut app, "the hundredth check", |_| {
        checks += 1;
        checks > 100
    });
    assert_eq!(checks, 101);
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
