use std::ffi::{CStr, c_char};

use cinnabar_c::CINNABAR_ABI;

unsafe extern "C" {
    fn cinnabar_abi() -> u32;
    fn cinnabar_version() -> *const c_char;
}

#[test]
fn a_rust_crate_that_depends_on_it_has_the_c_functions() {
    let version = unsafe { CStr::from_ptr(cinnabar_version()) };
    assert_eq!(unsafe { cinnabar_abi() }, CINNABAR_ABI);
    assert_eq!(version.to_str(), Ok(env!("CARGO_PKG_VERSION")));
}
