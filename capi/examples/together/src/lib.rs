use cinnabar_c as _;

#[unsafe(no_mangle)]
pub extern "C" fn together_twice(number: u32) -> u32 {
    number * 2
}
