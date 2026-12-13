fn main() {
    // The front end is embedded in the binary, so a change to it must rebuild the app.
    println!("cargo:rerun-if-changed=../ui");
    tauri_build::build();
}
