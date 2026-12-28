//! Modal dialog hosts wrapping [`crate::widgets::confirm`] and [`crate::widgets::conflict`] in
//! `adw::Dialog` with consistent Escape / dismiss handling (#1532).

use std::cell::Cell;
use std::rc::Rc;

use alder_view::{ActionId, Confirm, Conflict};
use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::widgets;

/// Presents a [`Confirm`] view inside an `adw::Dialog` attached to `parent`.
///
/// Clicking any button closes the dialog and invokes `on_answer` once with that button's
/// [`ActionId`]. Dismissing the dialog with Escape or the window close button invokes `on_answer`
/// once with `view.cancel().id`.
pub fn present_confirm(
    parent: &impl IsA<gtk::Widget>,
    view: &Confirm,
    on_answer: impl Fn(&ActionId) + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(view.title().as_str())
        .can_close(true)
        .build();
    let on_answer: Rc<dyn Fn(&ActionId)> = Rc::new(on_answer);
    let answered = Rc::new(Cell::new(false));
    let cancel_id = view.cancel().id.clone();

    let d = dialog.downgrade();
    let cb = Rc::clone(&on_answer);
    let done = Rc::clone(&answered);
    let child = widgets::confirm(view, move |id| {
        if !done.replace(true) {
            cb(id);
        }
        if let Some(d) = d.upgrade() {
            d.close();
        }
    });
    dialog.set_child(Some(&child));
    // Never default to a destructive button: focus the leading Cancel button when present.
    if let Some(cancel) = child
        .last_child()
        .and_then(|row| row.first_child())
        .and_downcast::<gtk::Button>()
        .filter(|button| !button.has_css_class("danger"))
    {
        dialog.set_default_widget(Some(&cancel));
        dialog.set_focus(Some(&cancel));
    }

    let cb = Rc::clone(&on_answer);
    let done = Rc::clone(&answered);
    dialog.connect_closed(move |_| {
        if !done.replace(true) {
            cb(&cancel_id);
        }
    });

    dialog.present(Some(parent));
    dialog
}

type ConflictCallback = Rc<dyn Fn(&ActionId, bool)>;

/// Presents a [`Conflict`] view inside an `adw::Dialog` attached to `parent`.
///
/// Clicking any choice closes the dialog and invokes `on_answer` once with `(choice_id,
/// apply_to_rest)`. Dismissing with Escape invokes `on_answer` once with the last choice's id
/// (conventionally cancel/skip) and `false`.
pub fn present_conflict(
    parent: &impl IsA<gtk::Widget>,
    view: &Conflict,
    on_answer: impl Fn(&ActionId, bool) + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title(view.title().as_str())
        .can_close(true)
        .build();
    let on_answer: ConflictCallback = Rc::new(on_answer);
    let answered = Rc::new(Cell::new(false));
    let fallback_id = view.choices().last().map(|c| c.id.clone());

    let d = dialog.downgrade();
    let cb = Rc::clone(&on_answer);
    let done = Rc::clone(&answered);
    let child = widgets::conflict(view, move |id, rest| {
        if !done.replace(true) {
            cb(id, rest);
        }
        if let Some(d) = d.upgrade() {
            d.close();
        }
    });
    dialog.set_child(Some(&child));
    // Never default to a destructive button: focus the leading Cancel button when present.
    if let Some(cancel) = child
        .last_child()
        .and_then(|row| row.first_child())
        .and_downcast::<gtk::Button>()
        .filter(|button| !button.has_css_class("danger"))
    {
        dialog.set_default_widget(Some(&cancel));
        dialog.set_focus(Some(&cancel));
    }

    let cb = Rc::clone(&on_answer);
    let done = Rc::clone(&answered);
    dialog.connect_closed(move |_| {
        if !done.replace(true)
            && let Some(id) = &fallback_id
        {
            cb(id, false);
        }
    });

    dialog.present(Some(parent));
    dialog
}
