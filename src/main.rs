#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    octant::run()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    octant::run();
}
