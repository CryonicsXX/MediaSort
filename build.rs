fn main() {
    println!("cargo:rerun-if-changed=MediaSort.ico");
    winresource::WindowsResource::new()
        .set_icon("MediaSort.ico")
        .set("FileDescription", "MediaSort")
        .compile()
        .expect("Windows icon resource");
}
