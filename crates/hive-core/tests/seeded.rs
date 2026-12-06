//! A seeded failure for the checks of block B02. It is never merged.

#[test]
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
fn a_test_that_fails_on_one_system_only() {
    panic!("seeded: this test fails on linux-aarch64 only");
}
