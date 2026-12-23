#![windows_subsystem = "windows"]

use slint::ComponentHandle;

fn main() {
    let window = nadavoria::AppWindow::new().expect("window");
    window.run().expect("event loop");
}
