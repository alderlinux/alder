"""Fixed synthetic disk identities for the private First Boot guests."""

from dataclasses import dataclass


@dataclass(frozen=True)
class Disk:
    name: str
    gib: int
    serial: str
    address: int
    wwn: str

    def device(self, scsi):
        if not scsi:
            return f'virtio-blk-pci,drive={self.name},serial={self.serial}'
        return (f'scsi-hd,bus=storage.0,channel=0,scsi-id={self.address},lun=0,'
                f'drive={self.name},vendor=TestVM,product=LocalDisk,'
                f'serial={self.serial},wwn=0x{self.wwn}')

    def identify(self, scsi):
        label = f'WWN {self.wwn}' if scsi else f'serial {self.serial}'
        return f'{label} ({self.gib} GiB)'


# Test values, not identifiers from a host or a particular rehearsal.
TARGET = Disk('target', 64, 'ALDER-TARGET', 1, '5000000000001234')
OTHER = Disk('other', 16, 'DO-NOT-SELECT', 0, '5000000000009876')


def controller(scsi):
    return ['-device', 'virtio-scsi-pci,id=storage'] if scsi else []
