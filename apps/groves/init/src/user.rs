//! Phases 3 & 4: atomic user/group/shadow updates, sudoers/doas/PAM/Kerberos,
//! `/etc/skel` copy for `own_home`, `/run/.toolboxenv`, `/etc/profile.d/groves.sh`,
//! and package-manager mount exclusions.

use crate::Config;
use groves_core::init::{
    UserSpec, render_doas_conf, render_dpkg_exclusions, render_krb5_kcm, render_pacman_post_hook,
    render_pacman_post_script, render_pacman_pre_hook, render_pacman_pre_script, render_profile_sh,
    render_rpm_macros, render_sudoers, resolve_shell, update_group, update_gshadow, update_pam_su,
    update_passwd, update_shadow,
};
use rustix::fs::{Gid, Uid, chown};
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

const USER_READY_MARKER: &str = "etc/.groves-user-ready";
const HOST_ALDER_PROMPT: &str = "/run/host/etc/profile.d/zz-alder-prompt.sh";

/// Atomically write `bytes` to `path` with exact permissions `mode` set before rename.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("groves");
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(
        ".{file_name}.groves-{}-{seq}.tmp",
        std::process::id()
    ));
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Phase 3: First-start user/group/shadow/sudo/doas/PAM/Kerberos/skel setup,
/// guarded by `/etc/.groves-user-ready` so restarts remain idempotent (GI6).
pub(crate) fn setup_user(root: &Path, config: &Config) -> io::Result<()> {
    let marker = root.join(USER_READY_MARKER);
    if marker.exists() {
        return Ok(());
    }

    let shell = resolve_shell(config.shell.as_deref(), |candidate| {
        let rel = candidate.trim_start_matches('/');
        root.join(rel).is_file()
    });

    let spec = UserSpec {
        name: &config.user_name,
        uid: config.uid,
        gid: config.gid,
        home: &config.home,
        shell: &shell,
    };

    let group_path = root.join("etc/group");
    let group_in = fs::read_to_string(&group_path).unwrap_or_default();
    let group_out = update_group(&group_in, &spec)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    atomic_write(&group_path, group_out.as_bytes(), 0o644)?;

    let passwd_path = root.join("etc/passwd");
    let passwd_in = fs::read_to_string(&passwd_path).unwrap_or_default();
    let passwd_out = update_passwd(&passwd_in, &spec)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    atomic_write(&passwd_path, passwd_out.as_bytes(), 0o644)?;

    let shadow_path = root.join("etc/shadow");
    let shadow_in = fs::read_to_string(&shadow_path).unwrap_or_default();
    let shadow_out = update_shadow(&shadow_in, &spec, true)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    atomic_write(&shadow_path, shadow_out.as_bytes(), 0o400)?;

    let gshadow_path = root.join("etc/gshadow");
    if gshadow_path.exists() {
        let gshadow_in = fs::read_to_string(&gshadow_path).unwrap_or_default();
        let gshadow_out = update_gshadow(&gshadow_in, &spec)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        atomic_write(&gshadow_path, gshadow_out.as_bytes(), 0o400)?;
    }

    // Passwordless sudo drop-in (0o440 required by sudo).
    let sudoers = render_sudoers(&config.user_name)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    atomic_write(
        &root.join("etc/sudoers.d/groves"),
        sudoers.as_bytes(),
        0o440,
    )?;

    // Configure doas if installed.
    let has_doas = root.join("usr/bin/doas").exists()
        || root.join("bin/doas").exists()
        || root.join("etc/doas.conf").exists();
    if has_doas {
        let doas = render_doas_conf(&config.user_name)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        atomic_write(&root.join("etc/doas.conf"), doas.as_bytes(), 0o644)?;
    }

    // PAM `su` config.
    let pam_su_path = root.join("etc/pam.d/su");
    let pam_existing = fs::read_to_string(&pam_su_path).ok();
    let pam_updated = update_pam_su(pam_existing.as_deref());
    if pam_existing.as_deref() != Some(pam_updated.as_str()) {
        atomic_write(&pam_su_path, pam_updated.as_bytes(), 0o644)?;
    }

    // Kerberos KCM integration when host uses KCM.
    let krb5_dir = root.join("etc/krb5.conf.d");
    let krb5_kcm = krb5_dir.join("kcm_default_ccache");
    if root.join("run/host/var/kerberos").is_dir() && krb5_dir.is_dir() && !krb5_kcm.exists() {
        let _ = atomic_write(&krb5_kcm, render_krb5_kcm().as_bytes(), 0o644);
    }

    // Copy missing skeleton files into the grove's own home without overwriting user edits.
    if config.own_home {
        let skel = root.join("etc/skel");
        let home_rel = config.home.trim_start_matches('/');
        let home_dir = root.join(home_rel);
        if skel.is_dir() && home_dir.is_dir() {
            copy_skel_missing(&skel, &home_dir, config.uid, config.gid);
        }
    }

    atomic_write(&marker, b"1\n", 0o644)?;
    Ok(())
}

fn copy_skel_missing(src_dir: &Path, dst_dir: &Path, uid: u32, gid: u32) {
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
    let owner_uid = Some(Uid::from_raw(uid));
    let owner_gid = Some(Gid::from_raw(gid));
    for entry in entries.flatten() {
        let src = entry.path();
        let dst = dst_dir.join(entry.file_name());
        let Ok(meta) = fs::symlink_metadata(&src) else {
            continue;
        };
        if meta.is_dir() {
            let created = !dst.exists();
            if created && fs::create_dir_all(&dst).is_ok() {
                let _ = chown(&dst, owner_uid, owner_gid);
            }
            if dst.is_dir() {
                copy_skel_missing(&src, &dst, uid, gid);
            }
        } else if meta.is_file() && !dst.exists() {
            if fs::copy(&src, &dst).is_ok() {
                let _ = chown(&dst, owner_uid, owner_gid);
            }
        } else if meta.file_type().is_symlink()
            && fs::symlink_metadata(&dst).is_err()
            && let Ok(target) = fs::read_link(&src)
        {
            let _ = symlink(target, &dst);
        }
    }
}

/// Phase 4: Create `/run/.toolboxenv`, `/etc/profile.d/groves.sh`, Alder's
/// prompt symlink (if present on the host), and package-manager mount exclusions.
pub(crate) fn setup_profile_and_exclusions(root: &Path) -> io::Result<()> {
    // Recreated every start because `/run` is tmpfs.
    atomic_write(&root.join("run/.toolboxenv"), b"", 0o644)?;

    let profile_dir = root.join("etc/profile.d");
    fs::create_dir_all(&profile_dir)?;
    let groves_profile = profile_dir.join("groves.sh");
    if !groves_profile.exists() {
        atomic_write(&groves_profile, render_profile_sh().as_bytes(), 0o644)?;
    }

    // Preserve Alder's prompt hook when the host ships it.
    let alder_prompt_dst = profile_dir.join("zz-alder-prompt.sh");
    let host_prompt_path = root.join(HOST_ALDER_PROMPT.trim_start_matches('/'));
    if host_prompt_path.is_file() && fs::symlink_metadata(&alder_prompt_dst).is_err() {
        let _ = symlink(HOST_ALDER_PROMPT, &alder_prompt_dst);
    }

    // dpkg / apt mount exclusions.
    let dpkg_dir = root.join("etc/dpkg/dpkg.cfg.d");
    if dpkg_dir.is_dir() {
        let excl_path = dpkg_dir.join("99-groves-exclusions");
        if !excl_path.exists() {
            atomic_write(&excl_path, render_dpkg_exclusions().as_bytes(), 0o644)?;
        }
    }

    // pacman pre/post transaction hooks.
    let pacman_dir = root.join("etc/pacman.d");
    if pacman_dir.is_dir() {
        let hooks_dir = pacman_dir.join("hooks");
        fs::create_dir_all(&hooks_dir)?;
        let pre_script = root.join("etc/groves-pacman-pre.sh");
        let post_script = root.join("etc/groves-pacman-post.sh");
        if !pre_script.exists() {
            atomic_write(&pre_script, render_pacman_pre_script().as_bytes(), 0o755)?;
        }
        if !post_script.exists() {
            atomic_write(&post_script, render_pacman_post_script().as_bytes(), 0o755)?;
        }
        let pre_hook = hooks_dir.join("99-groves-pre.hook");
        let post_hook = hooks_dir.join("99-groves-post.hook");
        if !pre_hook.exists() {
            atomic_write(&pre_hook, render_pacman_pre_hook().as_bytes(), 0o644)?;
        }
        if !post_hook.exists() {
            atomic_write(&post_hook, render_pacman_post_hook().as_bytes(), 0o644)?;
        }
    }

    // rpm / dnf / zypper %_netsharedpath macro.
    if root.join("etc/rpm").is_dir() || root.join("usr/lib/rpm").is_dir() {
        let rpm_macro = root.join("etc/rpm/macros.groves");
        if !rpm_macro.exists() {
            atomic_write(&rpm_macro, render_rpm_macros().as_bytes(), 0o644)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_setup_is_atomic_sets_modes_and_is_idempotent_across_restarts() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        fs::create_dir_all(root.join("etc/skel")).expect("skel");
        fs::create_dir_all(root.join("bin")).expect("bin");
        fs::create_dir_all(root.join("home/alice/Groves/work")).expect("home");
        fs::write(root.join("bin/bash"), b"#!/bin/sh\n").expect("bash");
        fs::write(root.join("etc/skel/.bashrc"), b"# default\n").expect("skel bashrc");
        fs::write(root.join("etc/skel/.profile"), b"# profile\n").expect("skel profile");
        fs::write(
            root.join("home/alice/Groves/work/.bashrc"),
            b"# user edit\n",
        )
        .expect("existing user bashrc");
        fs::write(
            root.join("etc/passwd"),
            "root:x:0:0:root:/root:/bin/bash\nubuntu:x:1000:1000:Ubuntu:/home/ubuntu:/bin/bash\n",
        )
        .expect("passwd");
        fs::write(
            root.join("etc/group"),
            "root:x:0:\nsudo:x:27:\nubuntu:x:1000:\n",
        )
        .expect("group");
        fs::write(root.join("etc/shadow"), "root:*:19000:0:99999:7:::\n").expect("shadow");
        fs::write(root.join("etc/gshadow"), "root:*::\nsudo:*::\n").expect("gshadow");

        let cfg = Config {
            user_name: "alice".into(),
            uid: 1000,
            gid: 1000,
            home: "/home/alice/Groves/work".into(),
            shell: Some("zsh".into()),
            own_home: true,
        };

        setup_user(root, &cfg).expect("first start setup");

        let passwd = fs::read_to_string(root.join("etc/passwd")).expect("passwd");
        assert!(passwd.contains("alice:x:1000:1000:alice:/home/alice/Groves/work:/bin/bash\n"));
        assert!(!passwd.contains("ubuntu:x:1000:"));

        let shadow_mode = fs::metadata(root.join("etc/shadow"))
            .expect("shadow meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(shadow_mode, 0o400);

        let sudoers_mode = fs::metadata(root.join("etc/sudoers.d/groves"))
            .expect("sudoers meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(sudoers_mode, 0o440);

        // User's existing .bashrc was NOT overwritten, while missing .profile WAS copied.
        assert_eq!(
            fs::read_to_string(root.join("home/alice/Groves/work/.bashrc")).expect("bashrc"),
            "# user edit\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("home/alice/Groves/work/.profile")).expect("profile"),
            "# profile\n"
        );

        // Simulate user editing /etc/sudoers.d/groves and restarting: marker skips re-running.
        atomic_write(&root.join("etc/sudoers.d/groves"), b"# custom\n", 0o440)
            .expect("custom sudoers");
        setup_user(root, &cfg).expect("second start setup");
        assert_eq!(
            fs::read_to_string(root.join("etc/sudoers.d/groves")).expect("sudoers"),
            "# custom\n"
        );
    }

    #[test]
    fn profile_and_package_exclusions_written_only_for_present_managers() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        fs::create_dir_all(root.join("etc/dpkg/dpkg.cfg.d")).expect("dpkg");
        fs::create_dir_all(root.join("etc/pacman.d")).expect("pacman");
        fs::create_dir_all(root.join("etc/rpm")).expect("rpm");
        fs::create_dir_all(root.join("run")).expect("run");

        setup_profile_and_exclusions(root).expect("profile setup");

        assert!(root.join("run/.toolboxenv").exists());
        assert!(root.join("etc/profile.d/groves.sh").exists());
        assert!(
            root.join("etc/dpkg/dpkg.cfg.d/99-groves-exclusions")
                .exists()
        );
        assert!(root.join("etc/pacman.d/hooks/99-groves-pre.hook").exists());
        assert!(root.join("etc/pacman.d/hooks/99-groves-post.hook").exists());
        assert!(root.join("etc/groves-pacman-pre.sh").exists());
        assert!(root.join("etc/groves-pacman-post.sh").exists());
        assert!(root.join("etc/rpm/macros.groves").exists());
    }
}
