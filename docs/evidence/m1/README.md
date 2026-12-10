# M1 evidence

Screenshots taken in the QEMU VM (virtio-vga, no GL, so no blur) from a build of this repository.
Each file says whether it shows live data or demo data.

| File | Mockup beside it | Data |
|---|---|---|
| `launcher-search.png` | `m1-2-launcher.png` | Live: the VM's apps, files and windows. |
| `launcher-grid.png` | `04b-launcher-fullscreen.png` | Live. |
| `quick-settings-live.png` | `m1-3-quick-settings.png` | **Live.** The real `alder-system` adapter on the VM: wired network and no Wi-Fi adapter ("No Wi-Fi", disabled), no Bluetooth adapter ("No Bluetooth", disabled), no battery ("On mains power"), the real volume (100 %) and the real power profile (Balanced). |
| `quick-settings-fixture.png` | `m1-3-quick-settings.png` | **Demo data, not evidence that the adapters work.** A binary built with the `fixture` cargo feature and `ALDER_QS_FIXTURE=1`, showing the mockup's sample values ("Fenwick 5G", "WH-1000XM5", 82 %) to compare layout and colour. The VM has no Wi-Fi, Bluetooth or battery. The image recipe never enables that feature. |
