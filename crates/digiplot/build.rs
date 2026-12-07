//! Compiles the Slint UI (`ui/app.slint`) into Rust, included by `slint::include_modules!()`.

fn main() {
    slint_build::compile("ui/app.slint").expect("compile ui/app.slint");
}
