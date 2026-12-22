"""Synthetic files only. Never launch QEMU."""

import contextlib
import hashlib
import io
import os
import signal
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import call, patch

import bystander
import rehearse
import review
from review import Guest


class Rehearsal(unittest.TestCase):
    def setUp(self):
        self.run_vm = self.enterContext(patch("subprocess.Popen"))
        self.child = self.run_vm.return_value
        self.child.wait.return_value = 0
        self.output = self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(patch("os.geteuid", return_value=1000))
        self.enterContext(patch("os.getuid", return_value=os.getuid() or 1000))
        self.enterContext(patch.object(rehearse, "GIB", 65536))
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.iso = self.root / "name,driver=other file.iso"
        self.media = bytes(16 * 2048) + b"\x01CD001" + bytes(2042)
        self.iso.write_bytes(self.media)
        self.digest = hashlib.sha256(self.media).hexdigest()
        self.identity = f"{len(self.media)} {self.digest}\n".encode()
        self.enterContext(contextlib.chdir(self.root))
        review.EXPECTED.write_bytes(self.identity)
        review.EXPECTED.chmod(0o600)
        self.confirm = self.enterContext(patch.object(review, "confirm"))
        self.check_efi = self.enterContext(patch.object(bystander, "verify"))

        def synthetic(directory):
            with (directory / bystander.DISK).open("xb") as disk:
                disk.truncate(16 * rehearse.GIB)

        self.enterContext(patch.object(bystander, "prepare", side_effect=synthetic))
        review.save_cancel(review.receipt(self.identity, Guest.TCG6))
        self.usage = self.enterContext(patch("shutil.disk_usage")).return_value
        self.usage.free = len(self.media) + (64 + 16 + 4) * rehearse.GIB
        for name in ("CODE", "VARS"):
            firmware = self.root / name
            firmware.write_bytes(name.encode())
            self.enterContext(patch.object(rehearse, name, firmware))

    def tearDown(self):
        for invocation in self.run_vm.call_args_list:
            self.assertFalse(invocation.kwargs["cwd"].exists())
        self.assertEqual(self.iso.read_bytes(), self.media)
        self.assertEqual(rehearse.VARS.read_bytes(), b"VARS")

    def test_cancel_unchanged(self):
        review.RECEIPT.unlink()
        rehearse.rehearse("cancel", self.iso)
        self.run_vm.assert_called_once()
        self.child.kill.assert_not_called()
        self.assertNotIn(self.digest, self.output.getvalue())
        self.assertEqual(self.check_efi.call_count, 2)
        self.confirm.assert_called_once()
        review.require_cancel(review.receipt(self.identity, Guest.TCG6))

    def test_cancel_refused_up_front_when_any_receipt_exists(self):
        other = review.receipt(self.identity, Guest.KVM32, scsi=True)
        kinds = ["file", "other-profile", "empty", "dangling-link", "link", "directory"]
        for kind in kinds:
            with self.subTest(kind):
                review.RECEIPT.unlink(missing_ok=True)
                if kind == "directory":
                    review.RECEIPT.mkdir()
                elif kind == "dangling-link":
                    review.RECEIPT.symlink_to("nowhere")
                elif kind == "link":
                    review.RECEIPT.symlink_to(review.EXPECTED)
                else:
                    review.RECEIPT.write_bytes({"file": review.receipt(self.identity, Guest.TCG6),
                                                "other-profile": other, "empty": b""}[kind])
                before = (review.RECEIPT.is_symlink(), review.RECEIPT.is_dir(),
                          None if review.RECEIPT.is_dir() or review.RECEIPT.is_symlink()
                          else review.RECEIPT.read_bytes())
                with patch.object(rehearse, "copy_iso") as copy, \
                        self.assertRaisesRegex(ValueError, "one candidate and profile"):
                    rehearse.rehearse("cancel", self.iso)
                copy.assert_not_called()
                self.run_vm.assert_not_called()
                self.confirm.assert_not_called()
                self.check_efi.assert_not_called()
                after = (review.RECEIPT.is_symlink(), review.RECEIPT.is_dir(),
                         None if review.RECEIPT.is_dir() or review.RECEIPT.is_symlink()
                         else review.RECEIPT.read_bytes())
                self.assertEqual(before, after)
                if kind == "directory":
                    review.RECEIPT.rmdir()

    def test_guest_profiles_are_not_interchangeable(self):
        for source in Guest:
            review.RECEIPT.write_bytes(review.receipt(self.identity, source, scsi=True))
            for requested in Guest:
                if source is requested:
                    continue
                with (self.subTest(source=source, requested=requested),
                      self.assertRaisesRegex(ValueError, 'review mismatch')):
                    rehearse.rehearse('boot', self.iso, guest=requested, scsi=True)
        with self.assertRaisesRegex(TypeError, 'unknown guest profile'):
            rehearse.rehearse('cancel', self.iso, guest='kvm6')
        self.run_vm.assert_not_called()
        self.check_efi.assert_not_called()

    def test_cli_profile_selection(self):
        with patch.object(rehearse, 'rehearse') as run, patch('signal.signal'):
            for flags, guest in (([], Guest.TCG6), (['--kvm'], Guest.KVM32),
                                 (['--kvm-6g'], Guest.KVM6)):
                with patch.object(sys, 'argv', ['helper', 'cancel', str(self.iso), '--scsi', *flags]):
                    rehearse.main()
                run.assert_called_once_with('cancel', self.iso, guest=guest, scsi=True)
                run.reset_mock()
            for flags in (['--kvm', '--kvm-6g'], ['--kvm-6g', '--kvm'], ['--kvm-6']):
                with (patch.object(sys, 'argv', ['helper', 'boot', str(self.iso), *flags]),
                      contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as err):
                    rehearse.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_scsi_requires_its_own_cancel_and_rechecks_efi_on_failure(self):
        with self.assertRaisesRegex(ValueError, 'review mismatch'):
            rehearse.rehearse('boot', self.iso, scsi=True)
        review.RECEIPT.write_bytes(b'cancel-v1 tcg6 ' + self.identity)
        with self.assertRaisesRegex(ValueError, 'review mismatch'):
            rehearse.rehearse('boot', self.iso)
        self.run_vm.assert_not_called()
        self.check_efi.assert_not_called()
        review.RECEIPT.unlink()
        rehearse.rehearse('cancel', self.iso, scsi=True)
        for options in ({}, {'scsi': True, 'guest': Guest.KVM32}):
            with self.assertRaisesRegex(ValueError, 'review mismatch'):
                rehearse.rehearse('boot', self.iso, **options)
        self.run_vm.assert_called_once()
        self.child.wait.return_value = 1
        with self.assertRaisesRegex(ValueError, 'media QEMU'):
            rehearse.rehearse('boot', self.iso, scsi=True)
        self.assertEqual(self.run_vm.call_count, 2)
        self.assertEqual(self.check_efi.call_count, 4)
        for invocation in self.check_efi.call_args_list:
            self.assertEqual(invocation.kwargs, {'scsi': True})

    def test_identity_mismatch_before_any_vm(self):
        review.RECEIPT.unlink()
        for size, digest in [(len(self.media) + 2048, self.digest), (len(self.media), '0' * 64)]:
            review.EXPECTED.write_text(f"{size} {digest}\n")
            with self.assertRaisesRegex(ValueError, "ISO identity"):
                rehearse.rehearse("cancel", self.iso)
        review.EXPECTED.unlink()
        with self.assertRaises(FileNotFoundError):
            rehearse.rehearse("cancel", self.iso)
        self.check_efi.assert_not_called()
        self.run_vm.assert_not_called()

    def test_missing_changed_or_unsafe_review_refused_before_launch(self):
        for data in [self.identity, review.receipt(self.identity, Guest.KVM32),
                     review.receipt(self.identity, Guest.TCG6) + b"x", b"", b"other"]:
            review.RECEIPT.write_bytes(data)
            with self.assertRaises(ValueError):
                rehearse.rehearse("boot", self.iso)
        review.RECEIPT.unlink()
        with self.assertRaises(FileNotFoundError):
            rehearse.rehearse("boot", self.iso)
        review.RECEIPT.symlink_to(review.EXPECTED)
        with self.assertRaises(ValueError):
            rehearse.rehearse("boot", self.iso)
        self.run_vm.assert_not_called()
        self.check_efi.assert_not_called()

    def test_no_automatic_review_or_overwrite(self):
        with self.assertRaises(FileExistsError):
            review.save_cancel(b"bad")
        review.RECEIPT.unlink()
        self.confirm.side_effect = review.Incomplete
        with self.assertRaises(review.Incomplete):
            rehearse.rehearse("cancel", self.iso, guest=Guest.KVM32)
        self.assertFalse(review.RECEIPT.exists())
        args = self.run_vm.call_args.args[0]
        self.assertEqual(args[3:11], ["-machine", "q35,accel=kvm", "-cpu", "host",
                                     "-smp", "4", "-m", "32768"])
        self.assertNotIn("q35,accel=tcg", args)

    def test_failed_install_checks_bystander_without_cold_boot(self):
        self.child.wait.return_value = 1
        with self.assertRaisesRegex(ValueError, "media QEMU"):
            rehearse.rehearse("boot", self.iso)
        self.assertEqual(self.check_efi.call_count, 2)
        self.run_vm.assert_called_once()
        self.confirm.assert_not_called()

    def test_failed_media_reports_partial_target_even_if_efi_fails(self):
        def partial(args, *, cwd, **kwargs):
            with (cwd / 'target.raw').open('r+b') as disk:
                disk.write(b'partial')
            return self.child

        self.run_vm.side_effect = partial
        self.child.wait.return_value = 1
        for failure, message in [(None, 'media QEMU'), (ValueError('EFI failed'), 'EFI failed')]:
            with self.subTest(message=message):
                self.check_efi.side_effect = [None, failure]
                self.output.seek(0)
                self.output.truncate()
                with self.assertRaisesRegex(ValueError, message):
                    rehearse.rehearse('boot', self.iso)
                self.assertIn('Target bytes changed', self.output.getvalue())
                self.assertIn('PASS bystander bytes', self.output.getvalue())
                self.assertNotIn(self.digest, self.output.getvalue())
        self.assertEqual(self.run_vm.call_count, 2)
        self.confirm.assert_not_called()

    def test_interrupted_cancel_checks_after_reaping_and_never_authorizes_boot(self):
        review.RECEIPT.unlink()

        def interrupt(args, *, cwd, **kwargs):
            if corrupt:
                with (cwd / 'bystander.raw').open('r+b') as disk:
                    disk.write(b'!')
            signal.getsignal(signal.SIGINT)(signal.SIGINT, None)
            return self.child

        def check(directory, *args, **kwargs):
            self.assertTrue(directory.is_dir())
            if self.check_efi.call_count == 2:
                self.assertEqual(self.child.method_calls, [call.kill(), call.wait()])
                self.assertIn('Target bytes unchanged', self.output.getvalue())
                outcome = 'FAIL' if corrupt else 'PASS'
                self.assertIn(f'{outcome} bystander bytes', self.output.getvalue())

        self.run_vm.side_effect = interrupt
        self.check_efi.side_effect = check
        for corrupt, error in [(False, KeyboardInterrupt), (True, ValueError)]:
            with self.subTest(corrupt=corrupt):
                self.run_vm.reset_mock()
                self.check_efi.reset_mock()
                self.output.seek(0)
                self.output.truncate()
                with self.assertRaises(error):
                    rehearse.rehearse('cancel', self.iso, scsi=True)
                self.assertEqual(self.check_efi.call_count, 2)
                self.run_vm.assert_called_once()
                self.confirm.assert_not_called()
                self.assertFalse(review.RECEIPT.exists())

    def test_timeout_reaps_and_checks_disks(self):
        with (
            patch.object(rehearse, "monotonic", side_effect=[0, 5400]),
            self.assertRaises(review.Incomplete),
        ):
            rehearse.rehearse("boot", self.iso)
        self.assertEqual(self.child.method_calls, [call.kill(), call.wait()])
        self.assertEqual(self.check_efi.call_count, 2)

    def test_insufficient_space_refused_before_copy(self):
        self.usage.free -= 1
        with self.assertRaisesRegex(ValueError, "free bytes"):
            rehearse.copy_iso(self.iso, self.root)
        self.assertFalse((self.root / "media.iso").exists())

    def test_iso_copy_bounded_by_original_size(self):
        for changed in (self.media[:-1], self.media + bytes(2048)):
            with (
                self.subTest(size=len(changed)),
                patch("builtins.open", return_value=io.BytesIO(changed)),
                self.assertRaisesRegex(ValueError, "size changed"),
            ):
                rehearse.copy_iso(self.iso, self.root)
            copy = self.root / "media.iso"
            self.assertEqual(copy.read_bytes(), changed[:len(self.media)])
            copy.unlink()
        self.assertNotIn("SHA256", self.output.getvalue())

    def test_exact_media_and_cold_boot_arguments(self):
        self.check_arguments(scsi=False)

    def test_exact_scsi_media_and_cold_boot_arguments(self):
        review.RECEIPT.write_bytes(review.receipt(self.identity, Guest.TCG6, scsi=True))
        self.check_arguments(scsi=True)
        self.assertIn('WWN 5000000000001234 (64 GiB)', self.output.getvalue())
        self.assertIn('WWN 5000000000009876 (16 GiB)', self.output.getvalue())

    def test_exact_kvm6_scsi_media_and_cold_boot_arguments(self):
        review.RECEIPT.unlink()
        rehearse.rehearse('cancel', self.iso, guest=Guest.KVM6, scsi=True)
        self.assertEqual(self.run_vm.call_args.args[0][3:11],
                         ['-machine', 'q35,accel=kvm', '-cpu', 'host', '-smp', '4', '-m', '6144'])
        self.run_vm.reset_mock()
        self.confirm.reset_mock()
        self.check_arguments(scsi=True, guest=Guest.KVM6)

    def check_arguments(self, scsi, guest=Guest.TCG6):
        # Independent allowlist at the subprocess boundary, not the command builder.
        common = [
            "/usr/bin/qemu-system-x86_64", "-no-user-config", "-nodefaults",
            "-machine", "q35,accel=tcg", "-cpu", "max", "-smp", "4", "-m", "6144",
            "-nic", "none", "-monitor", "none", "-serial", "none", "-parallel", "none",
            "-display", "gtk,gl=off", "-device", "virtio-vga",
            "-device", "qemu-xhci", "-device", "usb-tablet",
            "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={self.root}/CODE",
        ]
        if guest is Guest.KVM6:
            common[4] = 'q35,accel=kvm'
            common[6] = 'host'
        target = [
            "-drive", "if=none,id=target,format=raw,file=target.raw",
            "-device", "virtio-blk-pci,drive=target,serial=ALDER-TARGET",
        ]
        other = 'virtio-blk-pci,drive=other,serial=DO-NOT-SELECT'
        if scsi:
            target[2:] = [
                '-device', 'virtio-scsi-pci,id=storage',
                '-device', ('scsi-hd,bus=storage.0,channel=0,scsi-id=1,lun=0,drive=target,'
                            'vendor=TestVM,product=LocalDisk,serial=ALDER-TARGET,wwn=0x5000000000001234'),
            ]
            other = ('scsi-hd,bus=storage.0,channel=0,scsi-id=0,lun=0,drive=other,'
                     'vendor=TestVM,product=LocalDisk,serial=DO-NOT-SELECT,wwn=0x5000000000009876')
        media = common + ["-drive", "if=pflash,unit=1,format=raw,file=media-vars.fd"] + target + [
            "-no-reboot",
            "-drive", "if=none,id=other,format=raw,file=bystander.raw",
            "-device", other,
            "-drive", "if=none,id=cd,media=cdrom,format=raw,readonly=on,file=media.iso",
            "-device", "ide-cd,drive=cd,bootindex=1",
        ]
        cold = common + ["-drive", "if=pflash,unit=1,format=raw,file=cold-vars.fd"] + target

        def inspect(args, *, cwd, env, stdin):
            self.assertEqual(cwd.stat().st_mode & 0o777, 0o700)
            self.assertEqual(env["GDK_BACKEND"], "wayland")
            self.assertNotIn("DISPLAY", env)
            self.assertEqual(stdin, subprocess.DEVNULL)
            if self.run_vm.call_count == 1:
                self.assertEqual(args, media)
                self.assertEqual((cwd / "media.iso").read_bytes(), self.media)
                self.assertEqual((cwd / "media-vars.fd").read_bytes(), b"VARS")
                (cwd / "media-vars.fd").write_bytes(b"used")
                self.assertEqual((cwd / "target.raw").stat().st_size, 64 * 65536)
                self.assertEqual((cwd / "bystander.raw").stat().st_size, 16 * 65536)
                with (cwd / "target.raw").open("r+b") as disk:
                    disk.write(b"changed")
            else:
                self.assertEqual(args, cold)
                self.assertFalse((cwd / "media.iso").exists())
                self.assertFalse((cwd / "bystander.raw").exists())
                self.assertEqual((cwd / "cold-vars.fd").read_bytes(), b"VARS")
                (cwd / "cold-vars.fd").write_bytes(b"used")
                with (cwd / "target.raw").open("rb") as disk:
                    self.assertEqual(disk.read(7), b"changed")
            return self.child

        self.run_vm.side_effect = inspect
        rehearse.rehearse("boot", self.iso, guest=guest, scsi=scsi)
        self.assertEqual(self.run_vm.call_count, 3)
        self.assertEqual(self.confirm.call_count, 3)

    def test_failed_review_never_cold_boots_even_if_target_changed(self):
        def failed(args, *, cwd, **kwargs):
            with (cwd / "target.raw").open("r+b") as disk:
                disk.write(b"partly installed")
            return self.child

        self.run_vm.side_effect = failed
        self.confirm.side_effect = review.Incomplete
        with self.assertRaises(review.Incomplete):
            rehearse.rehearse("boot", self.iso)
        self.run_vm.assert_called_once()
        self.assertEqual(self.check_efi.call_count, 2)

    def test_missing_marker_after_media_prevents_receipt(self):
        review.RECEIPT.unlink()
        self.check_efi.side_effect = [None, ValueError("missing marker")]
        with self.assertRaisesRegex(ValueError, "missing marker"):
            rehearse.rehearse("cancel", self.iso)
        self.assertFalse(review.RECEIPT.exists())
        self.run_vm.assert_called_once()
        self.confirm.assert_not_called()

    def test_sparse_changes_fail_closed(self):
        for mode, name in [
            ("cancel", "target.raw"), ("cancel", "bystander.raw"), ("boot", "bystander.raw")
        ]:
            with self.subTest(mode=mode, name=name):
                def change(args, *, cwd, name=name, **kwargs):
                    with (cwd / name).open("r+b") as disk:
                        disk.seek(-1, os.SEEK_END)
                        disk.write(b"!")
                    return self.child

                self.run_vm.reset_mock()
                self.run_vm.side_effect = change
                review.RECEIPT.unlink(missing_ok=True)
                if mode == "boot":
                    review.save_cancel(review.receipt(self.identity, Guest.TCG6))
                with self.assertRaisesRegex(ValueError, name.split(".")[0] + " changed"):
                    rehearse.rehearse(mode, self.iso)
                self.run_vm.assert_called_once()

    def test_swapped_disk_names_fail_closed(self):
        def swap(args, *, cwd, **kwargs):
            (cwd / "target.raw").rename(cwd / "old.raw")
            (cwd / "bystander.raw").rename(cwd / "target.raw")
            (cwd / "old.raw").rename(cwd / "bystander.raw")
            return self.child

        self.run_vm.side_effect = swap
        with self.assertRaisesRegex(ValueError, "replaced or resized"):
            rehearse.rehearse("boot", self.iso)
        self.run_vm.assert_called_once()

    def test_replaced_target_is_not_booted(self):
        def replace(args, *, cwd, **kwargs):
            (cwd / "target.raw").rename(cwd / "old.raw")
            (cwd / "target.raw").symlink_to(self.iso)
            return self.child

        self.run_vm.side_effect = replace
        with self.assertRaisesRegex(ValueError, "not a regular disk"):
            rehearse.rehearse("boot", self.iso)
        self.run_vm.assert_called_once()

    def test_unchanged_target_is_not_booted(self):
        with self.assertRaisesRegex(ValueError, "target unchanged"):
            rehearse.rehearse("boot", self.iso)
        self.run_vm.assert_called_once()

    def test_launch_failure_and_interruption(self):
        self.child.wait.return_value = 1
        for failure, expected in [
            (FileNotFoundError(), FileNotFoundError),
            (KeyboardInterrupt(), KeyboardInterrupt),
            (self.child, ValueError),
        ]:
            with self.subTest(failure=failure):
                self.run_vm.reset_mock()
                self.run_vm.side_effect = [failure]
                with self.assertRaises(expected):
                    rehearse.rehearse("boot", self.iso)
                self.run_vm.assert_called_once()
                self.assertFalse(self.run_vm.call_args.kwargs["cwd"].exists())

    def test_interrupt_during_acquisition_reaps_before_cleanup(self):
        def spawn(args, *, cwd, **kwargs):
            signal.getsignal(sig)(sig, None)
            return self.child

        def reap():
            signal.getsignal(sig)(sig, None)  # A second interruption must not break cleanup.
            self.assertTrue(self.run_vm.call_args.kwargs["cwd"].exists())
            return -9

        self.run_vm.side_effect = spawn
        self.child.wait.side_effect = reap
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            with self.subTest(sig=sig), patch("signal.pthread_sigmask") as mask:
                previous = signal.getsignal(sig)
                self.child.reset_mock()
                with self.assertRaises(KeyboardInterrupt):
                    rehearse.rehearse("boot", self.iso)
                self.assertEqual(self.child.method_calls, [call.kill(), call.wait()])
                self.assertIs(signal.getsignal(sig), previous)
                mask.assert_not_called()

    def test_interrupt_while_waiting_kills_and_reaps(self):
        def wait(timeout=None):
            if timeout is not None:
                signal.getsignal(signal.SIGTERM)(signal.SIGTERM, None)
                raise subprocess.TimeoutExpired("mock", timeout)
            return -9

        self.child.wait.side_effect = wait
        with self.assertRaises(KeyboardInterrupt):
            rehearse.rehearse("boot", self.iso)
        self.assertEqual(self.child.method_calls, [call.wait(timeout=1), call.kill(), call.wait()])
        self.assertEqual(self.check_efi.call_count, 2)
        self.assertIn('Target bytes unchanged', self.output.getvalue())
        self.assertIn('PASS independent EFI after', self.output.getvalue())
        self.confirm.assert_not_called()

    def test_bad_media(self):
        (self.root / "link.iso").symlink_to(self.iso)
        (self.root / "folder.iso").mkdir()
        os.mkfifo(self.root / "pipe.iso")
        (self.root / "bad.iso").write_bytes(bytes(len(self.media)))
        (self.root / "disk.raw").write_bytes(self.media)
        for name in ("link.iso", "folder.iso", "pipe.iso", "bad.iso", "disk.raw", "missing.iso"):
            with self.subTest(name=name), self.assertRaises((ValueError, OSError)):
                rehearse.rehearse("cancel", self.root / name)
        self.run_vm.assert_not_called()

    def test_device_metadata_rejected_before_reading(self):
        with patch("os.fstat") as info, patch("builtins.open") as read:
            info.return_value.st_mode = stat.S_IFBLK
            with self.assertRaisesRegex(ValueError, "regular ISO"):
                rehearse.copy_iso(self.iso, self.root)
            read.assert_not_called()

    def test_root_and_extra_arguments_refused(self):
        with patch("os.geteuid", return_value=0), self.assertRaisesRegex(ValueError, "root"):
            rehearse.rehearse("cancel", self.iso)
        with (
            patch.object(sys, "argv", ["rehearse", "boot", str(self.iso), "extra.raw"]),
            contextlib.redirect_stderr(io.StringIO()),
            self.assertRaises(SystemExit) as error,
        ):
            rehearse.main()
        self.assertEqual(error.exception.code, 2)
        self.run_vm.assert_not_called()


if __name__ == "__main__":
    unittest.main()
