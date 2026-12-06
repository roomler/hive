//! A seeded failure for the checks of block B02. It is never merged.

#[test]
#[cfg(target_os = "windows")]
fn a_test_that_fails_on_one_system_only() {
    panic!("seeded: this test fails on windows only");
}
