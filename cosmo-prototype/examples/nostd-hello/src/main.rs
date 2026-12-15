#![no_std]
#![no_main]

use core::ffi::{CStr, c_char, c_int};
use core::panic::PanicInfo;

const HOST_LINUX: c_int = 1;
const HOST_WINDOWS: c_int = 4;
const HOST_XNU: c_int = 8;

unsafe extern "C" {
    static __hostos: c_int;
    fn puts(s: *const c_char) -> c_int;
    fn printf(fmt: *const c_char, ...) -> c_int;
    fn GetProgramExecutableName() -> *const c_char;
    fn exit(status: c_int) -> !;
}

#[unsafe(no_mangle)]
pub extern "C" fn main(_argc: c_int, _argv: *const *const u8) -> c_int {
    unsafe {
        puts(c"hello from no_std Rust APE!".as_ptr());

        let hostos = __hostos;
        let is_linux = (hostos & HOST_LINUX) != 0;
        let is_windows = (hostos & HOST_WINDOWS) != 0;
        let is_xnu = (hostos & HOST_XNU) != 0;
        let exe_ptr = GetProgramExecutableName();
        let exe = if exe_ptr.is_null() {
            c"<unknown>"
        } else {
            CStr::from_ptr(exe_ptr)
        };

        printf(
            c"cosmo hostos=0x%x (IsLinux=%d IsWindows=%d IsXnu=%d) exe=%s\n".as_ptr(),
            hostos,
            is_linux as c_int,
            is_windows as c_int,
            is_xnu as c_int,
            exe.as_ptr(),
        );
    }
    0
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe {
        puts(c"no_std panic!".as_ptr());
        exit(1);
    }
}
