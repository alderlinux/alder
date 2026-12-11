#!/usr/bin/env python3
"""Inject an absolute pointer click through /dev/uinput (run as root inside the VM).

usage: uinput-click.py X Y [W H] [button]     X,Y in pixels of a W x H screen (default 1280x768)
Creates a virtual absolute pointer, moves to X,Y and clicks (button: left|right|middle, default left; "move" does not click).
"""
import fcntl, os, struct, sys, time

EV_SYN, EV_KEY, EV_ABS = 0, 1, 3
ABS_X, ABS_Y = 0, 1
BTN = {"left": 0x110, "right": 0x111, "middle": 0x112}
UI_SET_EVBIT, UI_SET_KEYBIT, UI_SET_ABSBIT = 0x40045564, 0x40045565, 0x40045567
UI_DEV_CREATE, UI_DEV_DESTROY = 0x5501, 0x5502
MAXV = 32767

x, y = int(sys.argv[1]), int(sys.argv[2])
w = int(sys.argv[3]) if len(sys.argv) > 3 else 1280
h = int(sys.argv[4]) if len(sys.argv) > 4 else 768
which = sys.argv[5] if len(sys.argv) > 5 else "left"
btn = BTN.get(which)  # "move" only moves the pointer (for hover tests)

fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
for ev in (EV_KEY, EV_ABS, EV_SYN):
    fcntl.ioctl(fd, UI_SET_EVBIT, ev)
for k in BTN.values():
    fcntl.ioctl(fd, UI_SET_KEYBIT, k)
fcntl.ioctl(fd, UI_SET_ABSBIT, ABS_X)
fcntl.ioctl(fd, UI_SET_ABSBIT, ABS_Y)
name = b"alder-test-pointer".ljust(80, b"\0")
absmax = [0] * 64
absmax[ABS_X] = absmax[ABS_Y] = MAXV
dev = name + struct.pack("<HHHH", 3, 0x1234, 0x5678, 1) + struct.pack("<i", 0)
dev += struct.pack("<64i", *absmax) + struct.pack("<64i", *([0] * 64))
dev += struct.pack("<64i", *([0] * 64)) + struct.pack("<64i", *([0] * 64))
os.write(fd, dev)
fcntl.ioctl(fd, UI_DEV_CREATE)
time.sleep(1.5)  # let KWin pick the device up

def emit(t, c, v):
    os.write(fd, struct.pack("<qqHHi", 0, 0, t, c, v))

def sync():
    emit(EV_SYN, 0, 0)

emit(EV_ABS, ABS_X, x * MAXV // w); emit(EV_ABS, ABS_Y, y * MAXV // h); sync()
time.sleep(0.4)
if btn is not None:
    emit(EV_KEY, btn, 1); sync(); time.sleep(0.15)
    emit(EV_KEY, btn, 0); sync(); time.sleep(0.4)
fcntl.ioctl(fd, UI_DEV_DESTROY)
os.close(fd)
