//! Writes the Kotlin code that calls this crate. Run by the Android build.

fn main() {
    uniffi::uniffi_bindgen_main();
}
