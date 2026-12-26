use std::ffi::CStr;
use std::os::raw::c_char;
use std::process;

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_error(p: *const c_char) {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    error!("{}", s);
}

// error! is compiled out in release builds, so print fatal messages directly
#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_fatal1(p: *const c_char) {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_string_lossy()
    };

    eprintln!("{}", s);
    process::exit(1);
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_info(p: *const c_char) {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    info!("{}", s);
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_ldebug(p: *const c_char) {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    debug!("{}", s);
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_lwarn(p: *const c_char) {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    warn!("{}", s);
}

#[unsafe(no_mangle)]
extern "C-unwind" fn logfunctions_panic(p: *const c_char) {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_string_lossy()
    };

    eprintln!("{}", s);
    process::exit(1);
}
