use std::borrow::Cow;
use std::ffi::CStr;
use std::os::raw::c_char;
use std::process;

// the message bochs formatted, lossily converted since bochs can format guest
// data into it
unsafe fn message<'a>(p: *const c_char) -> Cow<'a, str> {
    assert!(!p.is_null());

    unsafe { CStr::from_ptr(p) }.to_string_lossy()
}

// print fatal messages directly: the process exits right after, and it must
// say why even with no logger installed or logging turned down
unsafe fn fatal(p: *const c_char) -> ! {
    eprintln!("{}", unsafe { message(p) });
    process::exit(1);
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_error(p: *const c_char) {
    error!("{}", unsafe { message(p) });
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_lwarn(p: *const c_char) {
    warn!("{}", unsafe { message(p) });
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_info(p: *const c_char) {
    info!("{}", unsafe { message(p) });
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_ldebug(p: *const c_char) {
    debug!("{}", unsafe { message(p) });
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_fatal1(p: *const c_char) {
    unsafe { fatal(p) }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_panic(p: *const c_char) {
    unsafe { fatal(p) }
}
