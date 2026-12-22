#!/usr/bin/env python3
"""Press keys on a virtual keyboard made through /dev/uinput (run as root inside the VM).

usage: uinput-keys.py TOKEN...   TOKEN: +name (press), -name (release), name (tap).

QEMU's own `sendkey alt-print` releases both keys at once, and the kernel's SysRq handling then
never passes Print on, so Alt+Print has to be pressed the way a hand does it (#1470).
"""
import fcntl, os, struct, sys, time

EV_SYN, EV_KEY = 0, 1
UI_SET_EVBIT, UI_SET_KEYBIT = 0x40045564, 0x40045565
UI_DEV_CREATE, UI_DEV_DESTROY = 0x5501, 0x5502
KEYS = {"alt": 56, "print": 99}

fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
for code in KEYS.values():
    fcntl.ioctl(fd, UI_SET_KEYBIT, code)
name = b"alder-test-keyboard".ljust(80, b"\0")
os.write(fd, name + struct.pack("<HHHH", 3, 0x1234, 0x5679, 1) + struct.pack("<i", 0) + bytes(4 * 64 * 4))
fcntl.ioctl(fd, UI_DEV_CREATE)
time.sleep(1.5)  # let KWin pick the device up


def emit(kind, code, value):
    os.write(fd, struct.pack("<qqHHi", 0, 0, kind, code, value))


def key(code, value):
    emit(EV_KEY, code, value)
    emit(EV_SYN, 0, 0)
    time.sleep(0.2)


for token in sys.argv[1:]:
    if token[0] in "+-":
        key(KEYS[token[1:]], int(token[0] == "+"))
    else:
        key(KEYS[token], 1)
        key(KEYS[token], 0)
time.sleep(0.5)
fcntl.ioctl(fd, UI_DEV_DESTROY)
