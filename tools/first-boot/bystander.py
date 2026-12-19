"""One synthetic, independently bootable disk for private installer rehearsals."""

import os
import shutil
import stat
import subprocess
import tempfile
from pathlib import Path

import drives

DISK = 'bystander.raw'
GIB = 1024**3
SIZE = drives.OTHER.gib * GIB
MARKER = 'ALDER-BYSTANDER-EFI-OK'


def prepare(directory):
    """Create new regular files only. No loop devices, host mounts or input paths."""
    env = {'HOME': str(directory), 'PATH': os.defpath + ':/usr/sbin', 'MTOOLSRC': '/dev/null'}

    def run(*args):
        subprocess.run(
            args, cwd=directory, env=env, stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL, check=True, timeout=60,
        )

    with (directory / DISK).open('xb') as disk:
        disk.truncate(SIZE)
    run('sgdisk', '-n1:2048:+128M', '-t1:ef00', '-n2:264192:+128M', '-t2:0700', '-v', DISK)
    (directory / 'boot.cfg').write_text(
        f'serial --unit=0 --speed=115200\nterminal_output serial\necho {MARKER}\nhalt\n'
    )
    run('grub-mkimage', '-O', 'x86_64-efi', '-p', '/EFI/BOOT', '-c', 'boot.cfg',
        '-o', 'BOOTX64.EFI', 'normal', 'serial', 'terminal', 'echo', 'halt', 'part_gpt', 'fat')
    (directory / 'KEEP.TXT').write_text('Alder disposable test: leave this disk alone.\n')
    with (directory / DISK).open('r+b') as disk:
        for offset, name in ((1, 'esp.fat'), (129, 'data.fat')):
            volume = directory / name
            with volume.open('xb') as image:
                image.truncate(128 * 1024**2)
            run('mformat', '-i', name, '-F', '::')
            if offset == 1:
                run('mmd', '-i', name, '::EFI', '::EFI/BOOT')
                run('mcopy', '-i', name, 'BOOTX64.EFI', '::EFI/BOOT/')
            else:
                run('mcopy', '-i', name, 'KEEP.TXT', '::')
            disk.seek(offset * 1024**2)
            with volume.open('rb') as image:
                shutil.copyfileobj(image, disk)
            volume.unlink()


def verify(directory, code, template, run_vm, *, scsi=False):
    """Read-only, one drive, plain firmware and no inherited installer variables."""
    disk = (directory / DISK).lstat()
    if not stat.S_ISREG(disk.st_mode) or disk.st_size != SIZE:
        raise ValueError('invalid bystander')
    with tempfile.TemporaryDirectory(dir=directory) as temp:
        work = Path(temp)
        shutil.copyfile(template, work / 'vars.fd')
        args = [
            '/usr/bin/qemu-system-x86_64', '-no-user-config', '-nodefaults',
            '-machine', 'q35,accel=tcg', '-cpu', 'max', '-m', '1024',
            '-nic', 'none', '-monitor', 'none', '-display', 'none', '-parallel', 'none',
            '-serial', 'file:marker', '-no-reboot',
            '-drive', f'if=pflash,unit=0,format=raw,readonly=on,file={code}',
            '-drive', 'if=pflash,unit=1,format=raw,file=vars.fd',
            '-drive', f'if=none,id=other,format=raw,readonly=on,file=../{DISK}',
            *drives.controller(scsi),
            '-device', drives.OTHER.device(scsi),
        ]
        if run_vm(args, work, {'HOME': temp}, seconds=90):
            raise ValueError('bystander firmware boot failed')
        with (work / 'marker').open('rb') as stream:
            if MARKER.encode() not in stream.read(65536):
                raise ValueError('missing bystander EFI marker')
