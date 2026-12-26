//! Download and setup bochscpu build in order to compile bochscpu
//!
//! By default, the latest build version will be attempted to be downloaded. A specific version can be
//! provided through the environment variable `BOCHSCPU_BUILD_VERSION` (e.g. `export BOCHSCPU_BUILD_VERSION=0.5`)

use serde_json::Value;
use std::env;
use std::io;
use std::fs::File;

// The build script is compiled for the host, so cfg!(target_...) describes
// the host. With --target, the RUSTFLAGS that turn on crt-static don't apply
// to the build script either, so read the target's config from cargo.
fn target_cfg(key: &str) -> String {
    env::var(format!("CARGO_CFG_{}", key)).unwrap_or_default()
}

fn crt_static() -> bool {
    target_cfg("TARGET_FEATURE")
        .split(',')
        .any(|f| f == "crt-static")
}

// bochscpu-build release asset for the target (for v0.5+)
fn artifact_name() -> String {
    let os = target_cfg("TARGET_OS");
    let arch = target_cfg("TARGET_ARCH");
    let crt = if crt_static() { "MT" } else { "MD" };

    match (os.as_str(), arch.as_str()) {
        ("windows", "x86_64") => format!("bochscpu-build-windows-latest-x64-{}.zip", crt),
        ("windows", "aarch64") => format!("bochscpu-build-windows-11-arm-arm64-{}.zip", crt),
        ("linux", "x86_64") => "bochscpu-build-ubuntu-latest-x64.zip".to_string(),
        ("linux", "aarch64") => "bochscpu-build-ubuntu-24.04-arm-arm64.zip".to_string(),
        ("macos", "aarch64") => "bochscpu-build-macos-latest-arm64.zip".to_string(),
        _ => panic!("no bochscpu-build artifact for {} {}", arch, os),
    }
}

fn get_bochscpu_build_url(version: &str) -> String {
    let url = format!(
        "https://api.github.com/repos/yrp604/bochscpu-build/releases/{}",
        version
    );

    let mut req = ureq::get(&url)
        .header("User-Agent", "Mozilla/5.0");

    if let Ok(token) = std::env::var("GH_TOKEN") {
        req = req.header("Authorization", &format!("Bearer {}", token));
    }

    let res = req.call().unwrap();
    let text = res.into_body().read_to_string().unwrap();

    dbg!(&text);

    let js: Value = serde_json::from_str(text.as_str()).unwrap();

    let filename = artifact_name();

    let asset = js["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == filename.as_str())
        .unwrap();

    asset["browser_download_url"].as_str().unwrap().to_string()
}

fn download_bochscpu_build(url: &str) -> File {
    dbg!(url);

    let response = ureq::get(url).call().unwrap();
    let mut reader = response.into_body().into_reader();

    let mut tempfile = tempfile::tempfile().unwrap();

    io::copy(&mut reader, &mut tempfile).unwrap();

    tempfile
}

fn unpack_bochscpu_build(tempfile: File) {
    let mut archive = zip::ZipArchive::new(tempfile).unwrap();

    archive.extract(".").unwrap();
}

// bochs picks the cpu model by its index in cpudb.h, so generate the
// cpu.model choices from that header instead of keeping a copy that drifts
// whenever upstream adds a model
fn gen_cpu_models(out_dir: &str) {
    let hdr = std::fs::read_to_string("bochs/cpudb.h").unwrap();
    let models: Vec<&str> = hdr
        .lines()
        .filter_map(|l| l.trim().strip_prefix("bx_define_cpudb(")?.strip_suffix(')'))
        .collect();
    assert!(!models.is_empty(), "no cpu models in bochs/cpudb.h");

    let mut s = String::from("static CPU_MODELS: &[&std::ffi::CStr] = &[\n");
    for m in models {
        s += &format!("    c\"{}\",\n", m);
    }
    s += "];\n";

    std::fs::write(std::path::Path::new(out_dir).join("cpu_models.rs"), s).unwrap();
    println!("cargo:rerun-if-changed=bochs/cpudb.h");
}

// the c++ side of bochscpu, built from cabi/<name>.cc. On windows cc emits
// the link directives in this order
const CABI: &[&str] = &[
    "cpu-cabi",
    "mem-cabi",
    "instr-cabi",
    "logfunctions-cabi",
    "siminterface-cabi",
    "paramtree",
    "devices-cabi",
    "dbg",
    "gui",
    "system-cabi",
    "apic",
];

// CABI libs linked after the bochs libs on non-windows targets
#[cfg(not(target_os = "windows"))]
const LINK_LAST: &[&str] = &["mem-cabi", "devices-cabi", "logfunctions-cabi"];

// from the bochscpu-build artifact
const BOCHS_LIBS: &[&str] = &["cpu", "fpu", "cpudb", "avx", "softfloat"];

fn cabi_build() -> cc::Build {
    let mut b = cc::Build::new();
    b.cpp(true)
        .include("bochs")
        .include("bochs/instrument/bochscpu");

    #[cfg(target_os = "windows")]
    b.define("WIN32", None)
        .static_crt(crt_static());

    #[cfg(not(target_os = "windows"))]
    b.cargo_metadata(false)
        .flag_if_supported("-Wno-unused-parameter");

    b
}

fn main() {
    if !std::fs::exists("./lib").unwrap() {
        let zip = match env::var("BOCHSCPU_BUILD_ARTIFACT_PATH") {
            Ok(path) => File::open(path).unwrap(),
            Err(_) => {
                let ver = std::env::var("BOCHSCPU_BUILD_VERSION").unwrap_or("latest".to_string());
                let url = get_bochscpu_build_url(&ver);
                download_bochscpu_build(url.as_str())
            }
        };
        unpack_bochscpu_build(zip);
    }

    let out_dir = env::var("OUT_DIR").unwrap();
    println!("cargo:rustc-link-search=native={}", out_dir);

    gen_cpu_models(&out_dir);

    // TODO figure out why the CFLAGS arent being inherited...
    // .flag("-fsanitize=address").flag("-Wno-unused-parameter")
    let release = env::var("PROFILE").unwrap() == "release";

    for name in CABI {
        let mut b = cabi_build();
        if *name == "paramtree" {
            b.include("bochs/gui");
        }
        if *name == "logfunctions-cabi" && release {
            b.define("RUST_CC_RELEASE", None);
        }
        b.file(format!("cabi/{}.cc", name)).compile(name);
    }

    // intentionally not linked, just compiled to get the C_ASSERTs to check
    // the mappings
    cabi_build()
        .cargo_metadata(false)
        .file("cabi/opcode-cabi.cc")
        .compile("opcode");

    // on windows cc emitted the link directives for the shims as it built
    // them, elsewhere they need whole-archive so nothing bochs calls into gets
    // dropped
    #[cfg(not(target_os = "windows"))]
    for name in CABI.iter().filter(|n| !LINK_LAST.contains(n)) {
        println!("cargo:rustc-link-lib=static:+whole-archive={}", name);
    }

    // rebuild if the cabi sources change, or the bochscpu-build artifact they
    // compile and link against (the bochs headers and lib/) is replaced
    println!("cargo:rerun-if-changed=cabi");
    println!("cargo:rerun-if-changed=bochs");
    println!("cargo:rerun-if-changed=lib");

    // Absolute dir for linker search
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-search={}/lib", manifest_dir);

    for lib in BOCHS_LIBS {
        #[cfg(target_os = "windows")]
        println!("cargo:rustc-link-lib=static={}", lib);
        #[cfg(not(target_os = "windows"))]
        println!("cargo:rustc-link-lib=static:+whole-archive={}", lib);
    }

    #[cfg(not(target_os = "windows"))]
    for name in LINK_LAST {
        println!("cargo:rustc-link-lib=static:+whole-archive={}", name);
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    println!("cargo:rustc-link-lib=dylib=stdc++");

    #[cfg(target_os = "macos")]
    println!("cargo:rustc-link-lib=dylib=c++");
}
