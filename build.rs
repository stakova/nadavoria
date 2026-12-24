fn main() {
    let style = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", style).expect("ui/app.slint compiles");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new().set_icon("assets/icon.ico").compile().expect("the exe's icon");
}
