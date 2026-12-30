use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=ui/gaza_ui.c");
    println!("cargo:rerun-if-changed=input/gaza_uinput.c");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let ui_obj = out_dir.join("gaza_ui.o");
    let uinput_obj = out_dir.join("gaza_uinput.o");
    let lib_path = out_dir.join("libgaza_gtk_ui.a");

    let cflags_out = Command::new("pkg-config")
        .args(["--cflags", "gtk4", "libadwaita-1"])
        .output()
        .expect("pkg-config failed — install libgtk-4-dev libadwaita-1-dev");
    assert!(
        cflags_out.status.success(),
        "pkg-config --cflags gtk4 libadwaita-1 failed: {}",
        String::from_utf8_lossy(&cflags_out.stderr)
    );
    let cflags = String::from_utf8_lossy(&cflags_out.stdout);

    let mut cc_ui = Command::new("gcc");
    cc_ui.args([
        "-O2",
        "-fPIC",
        "-Wall",
        "-Wextra",
        "-Werror=incompatible-pointer-types",
        "-Werror=implicit-function-declaration",
        "-c",
        "ui/gaza_ui.c",
        "-o",
    ]);
    cc_ui.arg(&ui_obj);
    for flag in cflags.split_whitespace() {
        cc_ui.arg(flag);
    }
    assert!(
        cc_ui.status().expect("Failed to invoke gcc").success(),
        "gcc failed compiling ui/gaza_ui.c"
    );

    let cc_uinput = Command::new("gcc")
        .args([
            "-O2",
            "-fPIC",
            "-Wall",
            "-Wextra",
            "-Werror=incompatible-pointer-types",
            "-Werror=implicit-function-declaration",
            "-c",
            "input/gaza_uinput.c",
            "-o",
        ])
        .arg(&uinput_obj)
        .status()
        .expect("Failed to invoke gcc for gaza_uinput.c");
    assert!(cc_uinput.success(), "gcc failed compiling input/gaza_uinput.c");

    let ar_status = Command::new("ar")
        .arg("crus")
        .arg(&lib_path)
        .arg(&ui_obj)
        .arg(&uinput_obj)
        .status()
        .expect("Failed to invoke ar");
    assert!(ar_status.success(), "ar failed archiving libgaza_gtk_ui.a");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=gaza_gtk_ui");

    let libs_out = Command::new("pkg-config")
        .args(["--libs", "gtk4", "libadwaita-1"])
        .output()
        .expect("pkg-config --libs failed");
    assert!(libs_out.status.success());
    for token in String::from_utf8_lossy(&libs_out.stdout).split_whitespace() {
        if let Some(lib) = token.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={lib}");
        } else if let Some(dir) = token.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={dir}");
        }
    }
}
