// KasirHPP entry point. The app itself lives in the library target
// (src/lib.rs) so `cargo build --lib` — required by Tauri Android
// builds — has a target to build.
fn main() {
    kasirhpp_lib::run();
}
