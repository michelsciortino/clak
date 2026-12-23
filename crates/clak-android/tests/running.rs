//! The same calls the Android app makes, on the computer that runs the tests.

use clak_android::Running;
use clak_wire::location;

#[test]
fn starts_once_and_leaves_nothing_behind() {
    let home = std::env::temp_dir().join(format!("clak-android-{}", std::process::id()));
    let hub = Running::start(&home).unwrap();
    assert_ne!(hub.port(), 0);
    assert!(location::lockfile(&home).exists());
    assert!(Running::start(&home).is_err());

    hub.stop();
    assert!(!location::lockfile(&home).exists());
    Running::start(&home).unwrap().stop();
    std::fs::remove_dir_all(&home).unwrap();
}
