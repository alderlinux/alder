//! `alder-vscode-sync`: install or update native user-space VS Code in `~/.local/share/vscode`.

use std::process::ExitCode;

use alder_domain::AppId;
use alder_vscode_sync::core::Arch;
use alder_vscode_sync::sync::{SyncOutcome, SyncPaths, sync_with};
use alder_vscode_sync::system::{CurlFetcher, check_download_rules, is_vscode_running};

const APP_ID: &str = "dev.alderlinux.VscodeSync";
const USAGE: &str = "usage: alder-vscode-sync [--force]";

struct Options {
    force: bool,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut force = false;
    for arg in args {
        match arg.as_str() {
            "--force" => force = true,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(Options { force })
}

fn main() -> ExitCode {
    let _log = alder_log::init(&AppId::new(APP_ID));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse_args(&args) {
        Ok(opts) => opts,
        Err(message) => {
            tracing::error!(%message, usage = USAGE, "bad command line");
            return ExitCode::from(2);
        }
    };

    let Some(arch) = Arch::current() else {
        tracing::error!("unsupported CPU architecture for native VS Code");
        return ExitCode::FAILURE;
    };

    let paths = match SyncPaths::from_env() {
        Ok(paths) => paths,
        Err(err) => {
            tracing::error!(%err, "cannot resolve user directories");
            return ExitCode::FAILURE;
        }
    };

    let rules = if options.force {
        Ok(())
    } else {
        check_download_rules()
    };
    let metadata_url = arch.metadata_url();
    let fetcher = CurlFetcher;

    match sync_with(&paths, &metadata_url, rules, &fetcher, &is_vscode_running) {
        Ok(SyncOutcome::Skipped(reason)) => {
            tracing::info!(%reason, "not syncing VS Code");
            ExitCode::SUCCESS
        }
        Ok(SyncOutcome::UpToDate { commit }) => {
            tracing::info!(%commit, "VS Code is already up to date");
            ExitCode::SUCCESS
        }
        Ok(SyncOutcome::Installed {
            commit,
            product_version,
        }) => {
            tracing::info!(
                %commit,
                version = %product_version,
                path = %paths.install_dir().display(),
                "installed native VS Code"
            );
            ExitCode::SUCCESS
        }
        Ok(SyncOutcome::Updated {
            from,
            to,
            product_version,
        }) => {
            tracing::info!(
                %from,
                %to,
                version = %product_version,
                path = %paths.install_dir().display(),
                "updated native VS Code"
            );
            ExitCode::SUCCESS
        }
        Ok(SyncOutcome::DeferredRunning { target_commit }) => {
            tracing::info!(
                %target_commit,
                "VS Code is running; deferring update swap until next timer tick"
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            tracing::error!(%err, "VS Code sync failed");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_invalid_cli_flags() {
        assert!(!parse_args(&[]).expect("empty").force);
        assert!(parse_args(&["--force".into()]).expect("force").force);
        assert!(parse_args(&["--bogus".into()]).is_err());
    }
}
