fn main() {
    // No -dev packages on the CPZ: link straight at the versioned runtime libs.
    println!("cargo:rustc-link-arg=-l:libX11.so.6");
    println!("cargo:rustc-link-arg=-l:libEGL.so.1");
    println!("cargo:rustc-link-arg=-l:libGLESv2.so.2");
    println!("cargo:rustc-link-arg=-lm");
}
