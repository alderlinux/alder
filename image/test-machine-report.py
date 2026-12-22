#!/usr/bin/env python3
"""alder-machine-report with made-up hardware and planted private values (#1355). No VM, no image:
every program it runs and every file it reads is made here. Run: python3 -B image/test-machine-report.py
"""

import importlib.machinery
import importlib.util
import json
import pwd
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True  # nothing may appear under image/rootfs
SCRIPT = Path(__file__).resolve().parent / "rootfs/usr/bin/alder-machine-report"
loader = importlib.machinery.SourceFileLoader("report", str(SCRIPT))
report = importlib.util.module_from_spec(importlib.util.spec_from_loader("report", loader))
loader.exec_module(report)

PLANTED = {
    "hostname": "quillon-tower",
    "user": "mbrannigan",
    "full name": "Marisela Brannigan",
    "first name": "Marisela",
    "saved network": "Brannigan Family 5G",
    "scanned network": "CafeOsprey",
    "unknown network": "NeverSaved-77",
    "mac": "3c:22:fb:9a:1e:07",
    "bluetooth mac": "F4_5C_89_AB_CD_EF",
    "ipv4": "192.168.47.113",
    "ipv6": "fe80::3e22:fbff:fe9a:1e07",
    "ipv6 full": "2a02:8071:2200:9a00:3e22:fbff:fe9a:1e07",
    "disk uuid": "7b1f0c9e-52aa-4d0e-9c1b-3f6a2e8d4b10",
    "escaped uuid": "7b1f0c9e\\x2d52aa",
    "efi uuid": "9A3F-77C1",
    "disk serial": "S4EWNX0R512345",
    "usb serial": "AA04012700009999",
    "journal serial": "PF3XK9QZ",
    "machine id": "0123456789abcdef0123456789abcdef",
    "bluetooth name": "Marisela's Headphones",
    "grove": "secret-merger",
    "volume label": "TAXES2026",
    "home file": "divorce papers.odt",
    "email": "mb@example.org",
    "url": "internal.example.net/board",
    "nas": "attic-nas.local",
    "share": "//cellar-box/ledgers",
    "mounted folder": "/mnt/holiday photos",
    "unit path": "run-media-someone-Wedding\\x20Film.mount",
}
P = PLANTED

JOURNAL = [
    ("NetworkManager", f"(wlan0): Activation: failed for connection '{P['unknown network']}'"),
    ("wpa_supplicant", f"wlan0: CTRL-EVENT-SSID-TEMP-DISABLED ssid=\"{P['unknown network']}\" auth_failures=2"),
    ("NetworkManager", f"could not join {P['saved network']} or {P['scanned network']} from {P['mac']}"),
    ("sshd", f"error from {P['ipv4']} and {P['ipv6']} and {P['ipv6 full']} on {P['hostname']}"),
    ("app", f"cannot open /var/home/{P['user']}/Documents/{P['home file']}"),
    ("app", f"cannot open ~/{P['home file']}"),
    ("udisks", f"/run/media/{P['user']}/{P['volume label']} is busy ({P['volume label']})"),
    ("kernel", f"EXT4-fs error on UUID={P['disk uuid']} and {P['efi uuid']} serial: {P['journal serial']} {P['disk serial']}"),
    ("systemd", f"Failed to start systemd-cryptsetup@luks\\x2d{P['disk uuid'].replace('-', chr(92) + 'x2d')}"),
    ("bluetoothd", f"{P['bluetooth name']} /org/bluez/hci0/dev_{P['bluetooth mac']}: {P['usb serial']}"),
    ("groves", f"grove {P['grove']} of {P['full name']} <{P['email']}>: {P['first name']}, https://{P['url']}"),
    ("dbus", f"machine {P['machine id']} user {P['user']} refused"),
    ("kernel", "Direct firmware load for iwlwifi-xx-a0-89.ucode failed with error -2"),
    ("alder-taskbar", "panicked at the disco"),
    ("mount", f"cannot reach {P['nas']} for {P['share']}"),
    ("mount", f"cannot use {P['mounted folder']}"),
    ("systemd", f"Failed to mount {P['unit path']}."),
]

DIGEST = "sha256:" + "ab12" * 16


def answers(args):
    """What each program says on the made-up machine."""
    a = " ".join(args)
    table = {
        "hostnamectl hostname": P["hostname"],
        "hostnamectl --pretty": f"{P['first name']}'s Tower",
        "lsblk -J": '{"blockdevices": [\n {"serial": "%s",\n "wwn": null,\n "uuid": "%s",\n "label": "%s"}]}' % (P["disk serial"], P["efi uuid"], P["volume label"]),
        "lsblk -d": "NAME    SIZE ROTA TRAN MODEL\nnvme0n1 931G    0 nvme Example SSD 1TB",
        "lsblk -n": "disk\npart\ncrypt",
        "nmcli -t -f NAME": f"{P['saved network']}\nlo",
        "nmcli -t -f SSID": P["scanned network"],
        "nmcli -t -f STATE": "connected",
        "bluetoothctl devices": f"Device F4:5C:89:AB:CD:EF {P['bluetooth name']}",
        "bootc status": None,
        "ostree admin": f"* default {'c' * 64}.0\n    Version: 45\n    origin refspec: x\n  default {'d' * 64}.0 (rollback)",
        "ostree --repo=/ostree/repo": f"'{DIGEST}'",
        "systemctl is-active": "active",
        "systemctl --user is-active": "active",
        "systemctl --user show": "0",
        "systemctl --failed": "",
        "systemctl --user --failed": f"run-media-{P['user']}-{P['volume label']}.mount loaded failed failed x",
        "udevadm info -q property -p /sys/bus/pci/devices/0000:00:02.0": "ID_VENDOR_FROM_DATABASE=Intel Corporation\nID_MODEL_FROM_DATABASE=Example Graphics",
        "udevadm info -q property -p /sys/bus/pci/devices/0000:02:00.0": "ID_VENDOR_FROM_DATABASE=Intel Corporation\nID_MODEL_FROM_DATABASE=Example Wi-Fi",
        "busctl --user --json=short": json.dumps({"data": ["Compositing Type: OpenGL\nOpenGL renderer string: Mesa Example Graphics\nKWin version: 6.8.4\n"]}),
        "busctl --user call org.kde.KWin /Effects": "b true",
        "busctl call": 's "yes"',
        "kreadconfig6": "8",
        "kscreen-doctor": "Output: 1 eDP-1 1111-uuid\n\tenabled\n\tconnected\n\tModes:  1:1920x1200@60.00*!  2:1280x800@60.00\n\tScale: 1.25\n",
        "pactl --format=json list sinks": json.dumps([{"name": f"alsa_output.usb-X_{P['usb serial']}", "description": "Built-in Speakers"},
                                                      {"name": f"bluez_output.{P['bluetooth mac']}.1", "description": P["bluetooth name"]}]),
        "pactl --format=json list sources": json.dumps([{"name": "alsa_input.pci", "description": "Built-in Microphone"}]),
        "vainfo": "vainfo: Driver version: Example driver 1.2.3\n VAProfileH264Main : VAEntrypointVLD\n VAProfileAV1Profile0: VAEntrypointVLD",
        "findmnt": "/var/home /home rw,compress=zstd:1,subvol=/home",
        "df": "Mounted on Size Avail Use%\n/var 900G 800G 11%",
        "flatpak": "org.example.One",
        "id -nG": "wheel",
        "journalctl": "\n".join(json.dumps({"SYSLOG_IDENTIFIER": w, "MESSAGE": m}) for w, m in JOURNAL),
    }
    for prefix in sorted(table, key=len, reverse=True):
        if a.startswith(prefix):
            if table[prefix] is None:
                return 1, "", "error: This command requires root privileges"
            return 0, table[prefix], ""
    return 127, "", f"{args[0]} is not installed"


FILES = {
    "etc/hostname": P["hostname"],
    "etc/machine-id": P["machine id"],
    "sys/class/dmi/id/sys_vendor": "Example Computers",
    "sys/class/dmi/id/product_name": "Model 14",
    "sys/class/dmi/id/bios_version": "1.15.0.1",
    "sys/class/net/wlan0/address": P["mac"],
    "sys/class/net/wlan0/wireless/.keep": "",
    "sys/bus/usb/devices/1-1/serial": P["usb serial"],
    "sys/bus/pci/devices/0000:00:02.0/class": "0x030000",
    "sys/bus/pci/devices/0000:00:02.0/vendor": "0x8086",
    "sys/bus/pci/devices/0000:02:00.0/class": "0x028000",
    "sys/bus/pci/devices/0000:02:00.0/vendor": "0x8086",
    "sys/class/power_supply/BAT0/.keep": "",
    "sys/power/state": "freeze mem disk",
    "proc/cpuinfo": "model name\t: Example CPU",
    "proc/meminfo": "MemTotal: 16000000 kB\nMemAvailable: 8000000 kB",
    "proc/101/cmdline": "/usr/libexec/alder-taskbar\0",
    "proc/101/smaps_rollup": "Rss: 90000 kB\nPss: 40000 kB",
    "proc/101/task/101/status": "voluntary_ctxt_switches:\t5",
    "usr/lib/os-release": 'PRETTY_NAME="Alder Linux"\nVERSION_ID=45',
    "usr/share/flatpak/preinstall.d/a.preinstall": "[Flatpak Preinstall org.example.One]",
}


class Made(unittest.TestCase):
    def build(self):
        with tempfile.TemporaryDirectory() as d:
            root, home = Path(d) / "root", Path(d) / "home"
            for name, body in FILES.items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(body + "\n")
            (home / "Groves" / P["grove"]).mkdir(parents=True)
            person = pwd.struct_passwd((P["user"], "x", 1000, 1000, P["full name"] + ",,,", f"/var/home/{P['user']}", "/bin/bash"))
            with mock.patch.object(report, "ROOT", root), mock.patch.object(report, "run", lambda args, timeout=30: answers(args)), \
                    mock.patch.object(report.pwd, "getpwall", lambda: [person]), mock.patch.dict(report.os.environ, {"HOME": str(home), "USER": P["user"]}):
                return report.build(idle_seconds=0)

    def test_nothing_private_is_left(self):
        text, _ = self.build()
        for what, value in PLANTED.items():
            self.assertNotIn(value.lower(), text.lower(), f"the {what} is in the report")
        # Parts that would give a value away.
        for piece in ("brannigan", "osprey", "quillon", "divorce", "secret-merger", "TAXES", "fbff:fe9a", "F4_5C", "7b1f0c9e", "/var/home/m"):
            self.assertNotIn(piece.lower(), text.lower())

    def test_what_is_wanted_is_there(self):
        text, r = self.build()
        for wanted in ("Example Computers Model 14", "version 1.15.0.1", DIGEST, "Mesa Example Graphics", "1920x1200@60.00", "Scale: 1.25",
                       "output: Built-in Speakers", "output: a Bluetooth device", "Example driver 1.2.3",
                       "alder-taskbar: RSS 87 MB, PSS 39 MB", "panicked at the disco", "firmware failed to load: iwlwifi-xx-a0-89.ucode",
                       "bootc status needs root", "Close the lid"):
            self.assertIn(wanted, text)
        self.assertIn("KWin has blur behind the bar and the launcher", r.verdicts[report.WORKS])

    def test_a_thread_that_leaves_does_not_hide_the_wakes_of_the_others(self):
        counts = iter([{"a": 100, "gone": 900}, {"a": 130, "new": 10}])
        with mock.patch.object(report, "switches", lambda p: next(counts)), mock.patch.object(report.time, "sleep", lambda s: None), \
                mock.patch.object(report, "processes", lambda: [("/proc/101", "alder-taskbar")]):
            r = report.Report()
            with tempfile.TemporaryDirectory() as d:
                (Path(d) / "proc/101").mkdir(parents=True)
                (Path(d) / "proc/101/smaps_rollup").write_text("Rss: 1024 kB\nPss: 1024 kB\n")
                with mock.patch.object(report, "ROOT", Path(d)):
                    report.memory(r, 10)
        self.assertIn("woke 4.0/s", r.sections[0][1][0])

    def test_no_section_is_empty(self):
        text, _ = self.build()
        bodies = re.split(r"^== .* ==$", text, flags=re.M)[1:]
        self.assertGreaterEqual(len(bodies), 18)
        for body in bodies:
            self.assertTrue(body.strip(), "an empty section")
        self.assertNotIn("this part of the report failed", text)

    def test_a_bare_machine_is_reported_not_crashed(self):
        with tempfile.TemporaryDirectory() as d:
            with mock.patch.object(report, "ROOT", Path(d)), mock.patch.object(report, "run", lambda args, timeout=30: (127, "", "not installed")):
                text, r = report.build(idle_seconds=0)
        for body in re.split(r"^== .* ==$", text, flags=re.M)[1:]:
            self.assertTrue(body.strip())
        self.assertNotIn("this part of the report failed", text)
        self.assertTrue(r.verdicts[report.UNKNOWN])

    def test_an_account_named_like_the_system_leaves_the_system_readable(self):
        scrub = report.Scrubber()
        scrub.add("alder", "<user>")
        self.assertEqual(scrub("Alder Linux: alder-taskbar failed for user alder"), "Alder Linux: alder-taskbar failed for user <user>")

    def test_a_software_renderer_does_not_work(self):
        real = answers

        def llvm(args):
            if "--json=short" in args:
                return 0, json.dumps({"data": ["OpenGL renderer string: llvmpipe (LLVM 21)\n"]}), ""
            return real(args)

        with mock.patch(f"{__name__}.answers", llvm):
            _, r = self.build()
        self.assertTrue(any("processor" in w for w in r.verdicts[report.BROKEN]))


if __name__ == "__main__":
    unittest.main()
