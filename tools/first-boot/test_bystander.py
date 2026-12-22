"""Exercise the independent firmware boundary without starting a VM."""

import tempfile
import unittest
from pathlib import Path

import bystander


class Bystander(unittest.TestCase):
    def setUp(self):
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.template = self.directory / 'template'
        self.template.write_bytes(b'fresh')
        self.disk = self.directory / bystander.DISK
        with self.disk.open('xb') as disk:
            disk.truncate(bystander.SIZE)

    def test_scsi_boot_preserves_bystander_identity_without_target(self):
        def inspect(args, work, env, seconds):
            self.assertEqual(args.count('-drive'), 3)
            self.assertEqual(args[-6:], [
                '-drive', 'if=none,id=other,format=raw,readonly=on,file=../bystander.raw',
                '-device', 'virtio-scsi-pci,id=storage',
                '-device', ('scsi-hd,bus=storage.0,channel=0,scsi-id=0,lun=0,drive=other,'
                            'vendor=TestVM,product=LocalDisk,serial=DO-NOT-SELECT,wwn=0x5000000000009876'),
            ])
            self.assertNotIn('target', str(args))
            self.assertNotIn('media.iso', str(args))
            (work / 'marker').write_text(bystander.MARKER)
            return 0

        bystander.verify(self.directory, Path('/code'), self.template, inspect, scsi=True)

    def test_requires_fresh_firmware_isolation_and_successful_marker(self):
        def inspect(args, work, env, seconds):
            self.assertEqual(seconds, 90)
            self.assertEqual(work.parent, self.directory)
            self.assertEqual((work / 'vars.fd').read_bytes(), b'fresh')
            (work / 'vars.fd').write_bytes(b'used')
            self.assertEqual(env, {'HOME': str(work)})
            self.assertEqual(args.count('-drive'), 3)
            self.assertIn('if=none,id=other,format=raw,readonly=on,file=../bystander.raw', args)
            self.assertNotIn('target.raw', str(args))
            self.assertNotIn('media.iso', str(args))
            for flag in ('-nic', '-monitor', '-display', '-parallel'):
                self.assertEqual(args[args.index(flag) + 1], 'none')
            self.assertEqual(args[args.index('-serial') + 1], 'file:marker')
            (work / 'marker').write_bytes(data)
            return status

        def check():
            bystander.verify(self.directory, Path('/code'), self.template, inspect)

        data, status = bystander.MARKER.encode(), 0
        check()
        status = 1
        with self.assertRaisesRegex(ValueError, 'firmware boot failed'):
            check()
        data, status = b'no marker', 0
        with self.assertRaisesRegex(ValueError, 'missing bystander EFI marker'):
            check()
        self.assertEqual(set(self.directory.iterdir()), {self.template, self.disk})
        self.disk.unlink()
        self.disk.symlink_to(self.template)
        with self.assertRaisesRegex(ValueError, 'invalid bystander'):
            check()
