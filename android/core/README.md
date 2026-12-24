# Bridge to the Rust core

Has no code of its own. The build compiles `crates/knowlify-mobile` (and with it `knowlify-core`) for the
tablet and writes the Kotlin classes that call it, using UniFFI. Both end up in `build/`.
