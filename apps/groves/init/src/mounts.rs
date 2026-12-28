//! Phases 1 & 2: PTY setup, mount propagation, host bind mounts, desktop assets,
//! and `/run/host/run` Unix socket symlinks.

use crate::emit_warn;
use crate::user::atomic_write;
use groves_core::init::{
    HOST_DESKTOP_ASSETS, HOST_MOUNTS_RO, HOST_MOUNTS_RW, MountEntry, MountFlags, ensure_tty_group,
    is_mountpoint, locked_flags_for_path, parse_mountinfo, resolve_host_symlink_target,
    should_prune_host_run_entry,
};
use rustix::mount::{
    MountFlags as RxMountFlags, MountPropagationFlags, UnmountFlags, mount, mount_bind,
    mount_bind_recursive, mount_change, mount_remount, unmount,
};
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, symlink};
use std::path::{Path, PathBuf};

/// Convert pure [`MountFlags`] into `rustix::mount::MountFlags`.
pub(crate) fn to_rustix_flags(flags: MountFlags) -> RxMountFlags {
    let mut out = RxMountFlags::empty();
    if flags.rdonly {
        out |= RxMountFlags::RDONLY;
    }
    if flags.nosuid {
        out |= RxMountFlags::NOSUID;
    }
    if flags.nodev {
        out |= RxMountFlags::NODEV;
    }
    if flags.noexec {
        out |= RxMountFlags::NOEXEC;
    }
    if flags.noatime {
        out |= RxMountFlags::NOATIME;
    }
    if flags.nodiratime {
        out |= RxMountFlags::NODIRATIME;
    }
    if flags.relatime {
        out |= RxMountFlags::RELATIME;
    }
    out
}

/// Read and parse `/proc/self/mountinfo`.
pub(crate) fn read_mountinfo() -> Vec<MountEntry> {
    fs::read_to_string("/proc/self/mountinfo")
        .map(|text| parse_mountinfo(&text))
        .unwrap_or_default()
}

/// Phase 1: ensure `tty` group, mount `/dev/pts`, bind `/dev/pts/ptmx` -> `/dev/ptmx`,
/// and set `/` propagation to `MS_SHARED | MS_REC`.
pub(crate) fn setup_pty_and_propagation(root: &Path) -> io::Result<()> {
    let group_path = root.join("etc/group");
    let existing = fs::read_to_string(&group_path).unwrap_or_default();
    let (updated, tty_gid) = ensure_tty_group(&existing);
    if updated != existing {
        atomic_write(&group_path, updated.as_bytes(), 0o644)?;
    }

    let pts_dir = root.join("dev/pts");
    if !pts_dir.exists() {
        fs::create_dir_all(&pts_dir)?;
    }

    let opts = format!("newinstance,ptmxmode=0666,mode=0620,gid={tty_gid}");
    if let Ok(opts_c) = CString::new(opts)
        && let Err(err) = mount(
            "devpts",
            &pts_dir,
            "devpts",
            RxMountFlags::NOEXEC | RxMountFlags::NOSUID,
            opts_c.as_c_str(),
        )
    {
        emit_warn(&format!("mounting devpts at /dev/pts failed: {err}"));
    }

    let pts_ptmx = root.join("dev/pts/ptmx");
    let dev_ptmx = root.join("dev/ptmx");
    if pts_ptmx.exists()
        && let Err(err) = mount_bind(&pts_ptmx, &dev_ptmx)
    {
        emit_warn(&format!("binding /dev/pts/ptmx to /dev/ptmx failed: {err}"));
    }

    if let Err(err) = mount_change(
        root,
        MountPropagationFlags::SHARED | MountPropagationFlags::REC,
    ) {
        emit_warn(&format!("setting / mount propagation shared failed: {err}"));
    }

    Ok(())
}

/// Resolve a path under `/run/host` across up to 16 symlinks while staying inside `/run/host`.
pub(crate) fn resolve_host_path(initial: &str) -> PathBuf {
    let mut current = initial.to_owned();
    for _ in 0..16 {
        let Ok(meta) = fs::symlink_metadata(&current) else {
            break;
        };
        if !meta.file_type().is_symlink() {
            break;
        }
        let Ok(target) = fs::read_link(&current) else {
            break;
        };
        let target_str = target.to_string_lossy();
        let next = resolve_host_symlink_target(&current, &target_str);
        if next == current {
            break;
        }
        current = next;
    }
    PathBuf::from(current)
}

fn prepare_mount_target(src: &Path, dst: &Path, entries: &[MountEntry]) -> io::Result<bool> {
    let Ok(src_meta) = fs::metadata(src) else {
        return Ok(false);
    };
    if !src_meta.is_dir() && !src_meta.is_file() {
        return Ok(false);
    }

    let dst_str = dst.to_string_lossy();
    if is_mountpoint(entries, &dst_str) {
        let _ = unmount(dst, UnmountFlags::DETACH);
    }

    if let Ok(dst_meta) = fs::symlink_metadata(dst)
        && dst_meta.file_type().is_symlink()
    {
        let _ = fs::remove_file(dst);
    }

    if src_meta.is_dir() {
        fs::create_dir_all(dst)?;
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        if !dst.exists() {
            fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dst)?;
        }
    }
    Ok(true)
}

/// Bind-mount `src` to `dst` read-only, preserving kernel-locked mount flags
/// from `/proc/self/mountinfo` so rootless `MS_REMOUNT` never hits `EPERM` (GI2).
pub(crate) fn bind_mount_ro(src: &Path, dst: &Path, entries: &[MountEntry]) -> io::Result<()> {
    if !prepare_mount_target(src, dst, entries)? {
        return Ok(());
    }
    let src_str = src.to_string_lossy();
    let locked = locked_flags_for_path(entries, &src_str);
    let remount_flags = to_rustix_flags(locked.for_remount_ro()) | RxMountFlags::BIND;

    mount_bind_recursive(src, dst).map_err(io::Error::from)?;
    mount_remount(dst, remount_flags, "").map_err(io::Error::from)?;
    Ok(())
}

/// Bind-mount `src` to `dst` read-write (`rbind` + `rslave`).
fn bind_mount_rw(src: &Path, dst: &Path, entries: &[MountEntry]) -> io::Result<()> {
    if !prepare_mount_target(src, dst, entries)? {
        return Ok(());
    }
    mount_bind_recursive(src, dst).map_err(io::Error::from)?;
    mount_change(
        dst,
        MountPropagationFlags::DOWNSTREAM | MountPropagationFlags::REC,
    )
    .map_err(io::Error::from)?;
    Ok(())
}

/// Copy a file as a fallback when read-only bind mounting fails.
fn copy_fallback(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    if !meta.is_file() {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = fs::read(src)?;
    atomic_write(dst, &bytes, 0o644)
}

/// Phase 2a: Bind-mount host RO paths (with copy fallback), RW paths, ostree home,
/// and host desktop assets.
pub(crate) fn setup_host_mounts(user_name: &str) {
    let entries = read_mountinfo();

    for path in HOST_MOUNTS_RO {
        let host_path = format!("/run/host{path}");
        let src = resolve_host_path(&host_path);
        if !src.exists() {
            continue;
        }
        let dst = Path::new(path);
        if let Err(err) = bind_mount_ro(&src, dst, &entries) {
            emit_warn(&format!(
                "RO bind mount {path} failed ({err}); trying copy fallback"
            ));
            if let Err(copy_err) = copy_fallback(&src, dst) {
                emit_warn(&format!("copy fallback for {path} failed: {copy_err}"));
            }
        }
    }

    // On ostree systems (such as Alder / Fedora Silverblue), host homes live at /var/home/<user>.
    let var_home_guest = PathBuf::from(format!("/var/home/{user_name}"));
    let var_home_host = resolve_host_path(&format!("/run/host/var/home/{user_name}"));
    let home_dst = PathBuf::from(format!("/home/{user_name}"));
    if var_home_guest.exists()
        && var_home_host.exists()
        && !is_mountpoint(&entries, &home_dst.to_string_lossy())
        && let Err(err) = bind_mount_rw(&var_home_host, &home_dst, &entries)
    {
        emit_warn(&format!("ostree home bind mount failed: {err}"));
    }

    for path in HOST_MOUNTS_RW {
        let host_path = format!("/run/host{path}");
        let src = resolve_host_path(&host_path);
        if !src.exists() {
            continue;
        }
        let dst = Path::new(path);
        if let Err(err) = bind_mount_rw(&src, dst, &entries) {
            emit_warn(&format!("RW bind mount {path} failed: {err}"));
        }
    }

    for (host_asset, guest_asset) in HOST_DESKTOP_ASSETS {
        let src = resolve_host_path(host_asset);
        if !src.is_dir() {
            continue;
        }
        let dst = Path::new(guest_asset);
        if let Err(err) = bind_mount_ro(&src, dst, &entries)
            && let Err(rw_err) = bind_mount_rw(&src, dst, &entries)
        {
            emit_warn(&format!(
                "desktop asset mount {guest_asset} failed: ro={err}, rw={rw_err}"
            ));
        }
    }
}

/// Phase 2b: Walk `/run/host/run` on a single filesystem (`-xdev`), pruning excluded
/// directories/sockets, and symlink discovered Unix domain sockets into `/run/...`.
pub(crate) fn setup_host_sockets() {
    let root = Path::new("/run/host/run");
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return;
    };
    if !root_meta.is_dir() {
        return;
    }
    let root_dev = root_meta.dev();
    walk_host_run(root, root, Path::new("/run"), root_dev);
}

fn walk_host_run(root: &Path, current: &Path, guest_run: &Path, root_dev: u64) {
    let Ok(read_dir) = fs::read_dir(current) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.dev() != root_dev {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy();
        if should_prune_host_run_entry(&rel_str, &name_str) {
            continue;
        }

        let ft = meta.file_type();
        if ft.is_dir() {
            walk_host_run(root, &path, guest_run, root_dev);
        } else if ft.is_socket() {
            let dst = guest_run.join(rel);
            let already_linked = fs::symlink_metadata(&dst)
                .is_ok_and(|m| m.file_type().is_socket() || m.file_type().is_symlink());
            if already_linked {
                continue;
            }
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::remove_file(&dst);
            if let Err(err) = symlink(&path, &dst) {
                emit_warn(&format!(
                    "linking socket {} -> {} failed: {err}",
                    path.display(),
                    dst.display()
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn host_socket_walk_links_valid_sockets_and_prunes_excluded() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let host_run = tmp.path().join("host_run");
        let guest_run = tmp.path().join("guest_run");
        fs::create_dir_all(host_run.join("podman")).expect("podman dir");
        fs::create_dir_all(host_run.join("dbus")).expect("dbus dir");
        fs::create_dir_all(host_run.join("user/1000")).expect("user dir");
        fs::create_dir_all(host_run.join("systemd")).expect("systemd dir");
        fs::create_dir_all(&guest_run).expect("guest run");

        let _podman = UnixListener::bind(host_run.join("podman/podman.sock")).expect("sock");
        let _dbus = UnixListener::bind(host_run.join("dbus/system_bus_socket")).expect("dbus");
        let _user = UnixListener::bind(host_run.join("user/1000/bus")).expect("user sock");
        let _sd =
            UnixListener::bind(host_run.join("systemd/io.systemd.Multiplexer")).expect("sd sock");

        let dev = fs::symlink_metadata(&host_run).expect("meta").dev();
        walk_host_run(&host_run, &host_run, &guest_run, dev);

        let linked = guest_run.join("podman/podman.sock");
        assert!(
            fs::symlink_metadata(&linked)
                .expect("linked")
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_link(&linked).expect("readlink"),
            host_run.join("podman/podman.sock")
        );
        assert!(!guest_run.join("dbus/system_bus_socket").exists());
        assert!(!guest_run.join("user/1000/bus").exists());
        assert!(!guest_run.join("systemd/io.systemd.Multiplexer").exists());
    }
}
