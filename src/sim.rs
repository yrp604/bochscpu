use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::os::raw::c_char;
use std::ptr;
use std::sync::OnceLock;

use crate::NUM_CPUS;
use crate::params::*;
use crate::syncunsafecell::{SyncUnsafeCell, ptr_to_ref};

static PARAMS_ENUM: OnceLock<SyncUnsafeCell<BTreeMap<&'static str, ParamEnum>>> = OnceLock::new();
static PARAMS_NUM: OnceLock<SyncUnsafeCell<BTreeMap<&'static str, ParamNum>>> = OnceLock::new();
static PARAMS_BOOL: OnceLock<SyncUnsafeCell<BTreeMap<&'static str, ParamBool>>> = OnceLock::new();
static PARAMS_STRING: OnceLock<SyncUnsafeCell<BTreeMap<&'static str, ParamString>>> =
    OnceLock::new();

fn init_params_enum() -> SyncUnsafeCell<BTreeMap<&'static str, ParamEnum>> {
    let mut m = BTreeMap::new();

    // from cpudb.h
    m.insert(
        "cpu.model",
        ParamEnum::new(
            c"model",
            &[
                c"bx_generic",
                c"i486dx4",
                c"pentium",
                c"pentium_mxx",
                c"amd_k6_2_chomper",
                c"athlon_xp",
                c"p2_klamath",
                c"p3_katmai",
                c"p4_willamette",
                c"core_duo_t2500_yonah",
                c"atom_n270",
                c"p4_prescott_celeron_336",
                c"athlon64_clawhammer",
                c"athlon64_venice",
                c"turion64_tyler",
                c"phenom_8650_toliman",
                c"core2_penryn_t9600",
                c"corei5_lynnfield_750",
                c"corei5_arrandale_m520",
                c"corei7_sandy_bridge_2600k",
                c"zambezi",
                c"trinity_apu",
                c"ryzen",
                c"corei7_ivy_bridge_3770k",
                c"corei7_haswell_4770",
                c"broadwell_ult",
                c"corei7_skylake_x",
                c"corei3_cnl",
                c"corei7_icelake_u",
                c"tigerlake",
                c"sapphire_rapids",
                c"arrow_lake",
            ],
            29, // default to tigerlake
        ),
    );

    m.insert(
        "cpu.cpuid_freq",
        ParamEnum::new(c"cpuid_freq", &[c"hardware", c"none", c"ips"], 0),
    );

    // read by cpu init to seed rdrand, which we replace with bochscpu_rand anyway
    m.insert(
        "clock_cmos.clock_sync",
        ParamEnum::new(
            c"clock_sync",
            &[c"none", c"realtime", c"slowdown", c"both"],
            0,
        ),
    );

    SyncUnsafeCell::new(m)
}

fn init_params_num() -> SyncUnsafeCell<BTreeMap<&'static str, ParamNum>> {
    let mut m = BTreeMap::new();

    m.insert("cpu.n_threads", ParamNum::new(c"n_threads", 1, 4, 1));
    m.insert("cpu.n_cores", ParamNum::new(c"n_cores", 1, 8, 1));
    m.insert(
        "cpu.n_processors",
        ParamNum::new(c"n_processors", 1, NUM_CPUS as u64, 1),
    );
    m.insert("cpu.quantum", ParamNum::new(c"quantum", 1, 32, 16));
    m.insert("cpu.maxphyaddr", ParamNum::new(c"maxphyaddr", 36, 52, 40));
    // only read when cpu.cpuid_freq is ips, default and bounds from bochs config.cc
    m.insert(
        "cpu.ips",
        ParamNum::new(c"ips", 1_000_000, u32::MAX as u64, 50_000_000),
    );

    SyncUnsafeCell::new(m)
}

fn init_params_bool() -> SyncUnsafeCell<BTreeMap<&'static str, ParamBool>> {
    let mut m = BTreeMap::new();

    m.insert(
        "cpu.cpuid_limit_winnt",
        ParamBool::new(c"cpuid_limit_winnt", false),
    );
    // this needs to be set to false, because the reset path calls DEV_cmos_get_reg(0x0f),
    // which segfaults as I haven't implemented that stub yet...
    m.insert(
        "cpu.reset_on_triple_fault",
        ParamBool::new(c"reset_on_triple_fault", false),
    );
    m.insert(
        "cpu.ignore_bad_msrs",
        ParamBool::new(c"ignore_bad_msrs", true),
    );
    m.insert("cpu.force_ignne", ParamBool::new(c"force_ignne", false));
    m.insert("cpu.mwait_is_nop", ParamBool::new(c"mwait_is_nop", false));
    m.insert(
        "misc.port_e9_hack.enabled",
        ParamBool::new(c"enabled", false),
    );
    m.insert(
        "misc.port_e9_hack.all_rings",
        ParamBool::new(c"all_rings", false),
    );

    SyncUnsafeCell::new(m)
}

fn init_params_string() -> SyncUnsafeCell<BTreeMap<&'static str, ParamString>> {
    let mut m = BTreeMap::new();

    // this key just needs to exist, doesnt need to be a valid file name
    m.insert("cpu.msrs", ParamString::new(c"msrs", c""));
    m.insert(
        "cpu.brand_string",
        ParamString::new(c"Intel(R) Core(TM) i7-7800X CPU @ 3.50GHz", c""),
    );

    m.insert("cpu.add_features", ParamString::new(c"add_features", c""));

    m.insert(
        "cpu.exclude_features",
        ParamString::new(c"exclude_features", c""),
    );

    SyncUnsafeCell::new(m)
}

#[unsafe(no_mangle)]
extern "C-unwind" fn sim_get_param_enum(p: *const c_char) -> *mut c_void {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    trace!("looking up enum param for {}...", s);

    match unsafe { ptr_to_ref(PARAMS_ENUM.get_or_init(init_params_enum).0.get()) }.get(&s) {
        None => {
            warn!("no enum parameter: {}", s);
            ptr::null_mut::<c_void>()
        }
        Some(v) => v.0,
    }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn sim_get_param_num(p: *const c_char) -> *mut c_void {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    trace!("looking up num param for {}...", s);

    match unsafe { ptr_to_ref(PARAMS_NUM.get_or_init(init_params_num).0.get()) }.get(&s) {
        None => {
            warn!("no num parameter: {}", s);
            ptr::null_mut::<c_void>()
        }
        Some(v) => v.0,
    }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn sim_get_param_bool(p: *const c_char) -> *mut c_void {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    trace!("looking up bool param for {}...", s);

    match unsafe { ptr_to_ref(PARAMS_BOOL.get_or_init(init_params_bool).0.get()) }.get(&s) {
        None => {
            warn!("no bool parameter: {}", s);
            ptr::null_mut::<c_void>()
        }
        Some(v) => v.0,
    }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn sim_get_param_string(p: *const c_char) -> *mut c_void {
    let s = unsafe {
        assert!(!p.is_null());

        CStr::from_ptr(p).to_str().unwrap()
    };

    trace!("looking up string param for {}...", s);

    match unsafe { ptr_to_ref(PARAMS_STRING.get_or_init(init_params_string).0.get()) }.get(&s) {
        None => {
            warn!("no string parameter: {}", s);
            ptr::null_mut::<c_void>()
        }
        Some(v) => v.0,
    }
}
