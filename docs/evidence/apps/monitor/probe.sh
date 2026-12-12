#!/usr/bin/env bash
# Prints what each Monitor source (docs/rfcs/2026-12-12-alder-monitor.md, "Where each reading comes from")
# looks like on this machine. Read-only. Run it on a machine, paste the output under docs/evidence/apps/monitor/.
echo "kernel $(uname -r)"
echo "--- /proc/stat"; head -2 /proc/stat
echo "--- uptime"; cat /proc/uptime
echo "--- meminfo keys"; grep -E "^(MemTotal|MemAvailable|Cached|SReclaimable|SwapTotal|SwapFree):" /proc/meminfo
echo "--- pressure"; cat /proc/pressure/memory 2>&1
echo "--- diskstats (first 3)"; head -3 /proc/diskstats
echo "--- /sys/block"; ls /sys/block
echo "--- zram mm_stat"; cat /sys/block/zram*/mm_stat 2>&1
echo "--- net/dev"; sed -n 3,5p /proc/net/dev
echo "--- cpufreq"; ls /sys/devices/system/cpu/cpu0/cpufreq 2>&1 | head -3
echo "--- hwmon"; for h in /sys/class/hwmon/hwmon*; do [ -d $h ] && echo "$h $(cat $h/name)"; done; ls /sys/class/hwmon 2>&1 | head -1
echo "--- thermal"; for z in /sys/class/thermal/thermal_zone*; do [ -d $z ] && echo "$z $(cat $z/type) $(cat $z/temp 2>&1)"; done; ls /sys/class/thermal | head -2
echo "--- power1_average"; ls /sys/class/hwmon/*/power1_average 2>&1 | head -2
echo "--- drm"; for c in /sys/class/drm/card?; do [ -d $c ] && echo "$c driver=$(basename $(readlink $c/device/driver)) vendor=$(cat $c/device/vendor) device=$(cat $c/device/device) pdev=$(basename $(readlink -f $c/device))"; done
echo "--- gpu files"; ls /sys/class/drm/card?/device/ | grep -E "gpu_busy|mem_info|pp_dpm|gt_" | head
echo "--- pci.ids"; ls -l /usr/share/hwdata/pci.ids 2>&1; grep -m1 -E "^1af4" /usr/share/hwdata/pci.ids 2>&1
echo "--- cgroup cpuset"; cat /sys/fs/cgroup/cgroup.controllers; cat /sys/fs/cgroup/cpuset.cpus.effective 2>&1; cat /sys/fs/cgroup/user.slice/cpuset.cpus.effective 2>&1; cat /sys/fs/cgroup/cgroup.subtree_control
echo "--- fdinfo of drm holders"; for p in /proc/[0-9]*; do for f in $p/fd/*; do case "$(readlink $f 2>/dev/null)" in /dev/dri/*) echo "$f -> $(readlink $f)"; cat $p/fdinfo/$(basename $f) 2>&1 | head -12;; esac; done; done 2>/dev/null | head -20
echo "--- Uid/Threads"; grep -E "^(Uid|Threads):" /proc/self/status
