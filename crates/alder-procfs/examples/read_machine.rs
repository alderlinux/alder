//! Prints two readings of this machine, one second apart, and what they say.
//! `cargo run -p alder-procfs --example read_machine`

use alder_proc::machine::{Machine, core_uses, disk_rates, machine_use, network_rates};
use alder_procfs::MachineFs;

fn main() {
    let mut m = MachineFs::new("/proc", "/sys");
    let a = m.read();
    std::thread::sleep(std::time::Duration::from_secs(1));
    let b = m.read();
    match (a, b) {
        (Ok(a), Ok(b)) => {
            println!("{b:#?}");
            println!("use: {:?}", machine_use(&a.processor, &b.processor));
            println!("cores: {:?}", core_uses(&a.processor, &b.processor));
            println!("disk: {:?}", disk_rates(&a, &b));
            println!("net: {:?}", network_rates(&a, &b));
        }
        (a, b) => println!("read failed: {a:?} {b:?}"),
    }
}
