# Verification Evidence & Hardware Reports

This directory stores verification evidence for Alder Linux features, desktop
visuals, and real-hardware testing.

## Collecting a Machine Report (`alder-machine-report`)

When reporting a hardware issue, sleep/resume problem, graphics glitch, or
post-install check on real hardware, run:

```sh
alder-machine-report
```

The command requires **no root privileges**, makes **no system changes**, writes
the report to `~/alder-machine-report.txt`, and prints the output path. You can
also choose a custom destination:

```sh
alder-machine-report /path/to/report.txt
```

### What is included

- OS / build identity and kernel version
- Machine model, vendor, BIOS/firmware version, and boot mode
- CPU and memory / zram summary
- Disks, mount options, and btrfs subvolume / compression layout
- Secure Boot state and NVIDIA / Broadcom `wl` kernel module status
- GPU, driver, renderer, and KWin blur state
- Connected outputs (resolution, refresh rate, scale)
- Audio sinks and sources
- Wi-Fi and Bluetooth adapters, drivers, and RFKill state
- `vainfo` hardware video acceleration capabilities
- Sleep states (`/sys/power/mem_sleep`)
- `bootc status`
- Failed system and user systemd units
- Boot journal errors (`err..emerg`)
- RSS / PSS memory footprint of Alder session processes

### Privacy & Scrubbing

Before writing the file, `alder-machine-report` automatically scrubs:

- Serial numbers and hardware UUIDs (`<SERIAL>`, `<UUID>`)
- MAC addresses (`<MAC>`)
- Wi-Fi SSIDs (`<SSID>`)
- Hostnames (`<HOSTNAME>`)
- Usernames (`<USER>`)
- Home directory paths (`<HOME>`)

Skim `~/alder-machine-report.txt` once before attaching it to a GitHub issue or
pull request in case a custom device label or log line contains personal
details.
