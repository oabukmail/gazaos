use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=ui/gaza_ui.c");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let obj_path = out_dir.join("gaza_ui.o");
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

    let mut cc = Command::new("gcc");
    cc.args(["-O2", "-fPIC", "-Wall", "-Wextra", "-c", "ui/gaza_ui.c", "-o"]);
    cc.arg(&obj_path);
    for flag in cflags.split_whitespace() {
        cc.arg(flag);
    }
    let cc_status = cc.status().expect("Failed to invoke gcc");
    assert!(cc_status.success(), "gcc failed compiling ui/gaza_ui.c");

    let ar_status = Command::new("ar")
        .arg("crus")
        .arg(&lib_path)
        .arg(&obj_path)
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
