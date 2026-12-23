#![windows_subsystem = "windows"]

use nadavoria::selftest;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AttachConsole(process: u32) -> i32;
}

/// A windows-subsystem program has no console of its own; borrow the terminal's.
fn attach_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--selftest") {
        attach_console();
        std::process::exit(if selftest::run(&args[1..]) { 0 } else { 1 });
    }
    use slint::ComponentHandle;
    let window = nadavoria::AppWindow::new().expect("window");
    window.run().expect("event loop");
}
