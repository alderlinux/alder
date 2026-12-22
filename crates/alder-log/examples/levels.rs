//! One line at each level, for looking at the journal path by hand (#605):
//! `ALDER_LOG=debug levels` shows all five, the default shows `info` and above, `ALDER_LOG=warn`
//! shows `warn` and `error`. Not part of the image.

fn main() {
    let id = alder_domain::AppId::new("dev.alderlinux.LogLevels");
    if alder_log::init(&id).is_err() {
        return;
    }
    tracing::error!(field = 3, "an error line");
    tracing::warn!("a warn line");
    tracing::info!("an info line");
    tracing::debug!("a debug line");
    tracing::trace!("a trace line");
}
