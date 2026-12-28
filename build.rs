fn main() {
    // Only the local, post-0.0.3 rjtd workspace has the extended JTD writer.
    println!("cargo:rustc-check-cfg=cfg(nihime_jtd_writer)");
    println!("cargo:rerun-if-env-changed=NIHIME_JTD_WRITER");
    if std::env::var("NIHIME_JTD_WRITER").as_deref() == Ok("1") {
        println!("cargo:rustc-cfg=nihime_jtd_writer");
    }
}
