//! `probe <window-uuid>`: opens a stream of the window and prints what arrives for a few seconds.
//! Used to check frame delivery in the VM (#245).

use std::time::{Duration, Instant};

use alder_taskbar::screencast::{Stream, Update};

fn main() {
    let Some(uuid) = std::env::args().nth(1) else {
        eprintln!("usage: probe <window-uuid>");
        return;
    };
    let stream = Stream::open(uuid.trim_matches(|c| c == '{' || c == '}'));
    let start = Instant::now();
    let mut frames = 0u32;
    while start.elapsed() < Duration::from_secs(6) {
        for u in stream.poll() {
            match u {
                Update::Frame(f) => {
                    frames += 1;
                    let lit = f.bytes.iter().filter(|b| **b != 0).count();
                    println!(
                        "{:>5} ms frame {}x{} {:?} {} bytes, {} non-zero",
                        start.elapsed().as_millis(),
                        f.width,
                        f.height,
                        f.format,
                        f.bytes.len(),
                        lit
                    );
                }
                Update::Failed(e) => println!("failed: {e}"),
                Update::Closed => println!("closed"),
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("{frames} frames");
}
