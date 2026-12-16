fn main() {
    // objc2 links Foundation unconditionally, and enabling the AppKit crates turns
    // on objc2 inside sysinfo's CoreFoundation crate, so every binary would load
    // Foundation. The linker keeps only the dylibs a binary calls into.
    println!("cargo::rustc-link-arg-bins=-Wl,-dead_strip_dylibs");
}
