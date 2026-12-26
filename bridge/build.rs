fn main() {
    cxx_qt_build::CxxQtBuilder::new()
        .files(["src/lib.rs", "src/library.rs"])
        .build();
}
