//! The real window on a real display. CI has none, so these are run by hand:
//! a headless compositor and `XDG_STATE_HOME` under a folder named `alder-editor-test`.

use super::*;
use std::path::PathBuf;

fn current_name(ui: &Window) -> Option<String> {
    let state = ui.state.borrow();
    let id = state.current()?;
    let path = ui.persist.borrow().docs.get(&id)?.path.clone()?;
    Some(path.name()?.as_str().to_owned())
}

/// #1480: opening a file that already has a tab selects the tab. It used to abort, both in the
/// running window and in one that had just restored its session.
#[test]
#[ignore = "requires a disposable GTK display and a temporary XDG_STATE_HOME"]
fn opening_an_open_file_selects_its_tab() -> Result<(), Box<dyn std::error::Error>> {
    let state_home = PathBuf::from(std::env::var("XDG_STATE_HOME")?);
    assert!(state_home.to_string_lossy().contains("alder-editor-test"));
    let folder = state_home.join("files");
    std::fs::create_dir_all(&folder)?;
    let (a, b) = (folder.join("a.txt"), folder.join("b.txt"));
    std::fs::write(&a, "a\n")?;
    std::fs::write(&b, "b\n")?;
    gtk::test_synced(move || {
        adw::init().unwrap();
        sourceview5::init();
        let app = adw::Application::builder()
            .flags(adw::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(adw::gio::Cancellable::NONE).unwrap();
        let options = crate::parse(&[]).unwrap();

        let (window, ui) = build(&app, &options).unwrap();
        ui.open_paths(&[a.clone(), b.clone()]);
        assert_eq!(current_name(&ui).as_deref(), Some("b.txt"));
        ui.open_paths(std::slice::from_ref(&a));
        assert_eq!(current_name(&ui).as_deref(), Some("a.txt"));
        assert_eq!(ui.shown.borrow().len(), 2);
        assert!(ui.quit());
        window.destroy();

        let (window, ui) = build(&app, &options).unwrap();
        assert_eq!(ui.shown.borrow().len(), 2, "the session was restored");
        ui.open_paths(std::slice::from_ref(&b));
        assert_eq!(current_name(&ui).as_deref(), Some("b.txt"));
        assert_eq!(ui.shown.borrow().len(), 2);
        window.destroy();
    });
    Ok(())
}
