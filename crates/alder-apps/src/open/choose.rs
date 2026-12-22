//! The choices of "Open with…": the default, the other handlers, the apps of running groves and
//! the full list, for one file, and how a chosen one reaches [`plan`](super::plan) and
//! [`run`](super::run).
//!
//! Nothing here ranks, filters or draws: the list is in catalogue order (the default first), and
//! the caller's dialog filters it with `alder-command`. Nothing is added by the caller either:
//! every row is a [`Choice`], and [`Choice::offer`] makes the [`Offer`] to give to `plan`.

use alder_domain::AppId;
use groves_core::kernel::GroveName;
use groves_core::location::Location;
use groves_core::port::GroveInfo;

use super::offer::{Detail, GroveUse, Offer, OpenLabel, Snapshot, What, grove_use};
use super::plan::{Launch, Refused, Step, plan};
use super::target::{EntryKind, PathTarget, Target};
use crate::catalog::{AppEntry, IconName, MimeType, Origin};
use crate::door::Place;

/// One row of the dialog: an app, and where it would open the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The app.
    pub app: AppId,
    /// The name the user reads.
    pub name: String,
    /// Its icon, if its entry names one.
    pub icon: Option<IconName>,
    /// The host, or the grove whose exported app this is.
    pub place: Place,
    /// The grove that is started first. `Some` only for a stopped grove's choice, and only in
    /// [`Choices::stopped_groves`]: nothing starts a grove the person did not see named.
    pub starts: Option<GroveName>,
    /// The type "Always use this app" would make this app the default for: `Some` only if the
    /// choice is on this computer and the app declares the file's type. It is what to pass to
    /// `Apps::set_default`. `None` for a grove's app (a default must not depend on a grove being
    /// up), for "Other application…" (the app does not declare the type) and for a file of unknown
    /// type.
    pub always: Option<MimeType>,
}

impl Choice {
    /// The offer that opens `target` with this choice, for [`plan`](super::plan).
    pub fn offer(&self, target: PathTarget) -> Offer {
        let detail = match (&self.place, &self.starts) {
            (Place::Host, _) => Detail::None,
            (Place::Grove(g), Some(_)) => Detail::StartsGrove(g.clone()),
            (Place::Grove(g), None) => Detail::InGrove(g.clone()),
        };
        Offer {
            target: Target::Path(target),
            what: What::Open(self.app.clone()),
            place: self.place.clone(),
            starts: self.starts.clone(),
            label: OpenLabel::Open,
            detail,
        }
    }

    /// One offer per file, for [`plan_many`].
    pub fn offers(&self, targets: &[PathTarget]) -> Vec<Offer> {
        targets.iter().map(|t| self.offer(t.clone())).collect()
    }
}

/// Everything the Open with dialog lists for one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    /// The file's type, if known. "Always use this app for the type" needs it.
    pub mime: Option<MimeType>,
    /// The app that opens the type now, on this computer.
    pub default: Option<Choice>,
    /// The other shown apps on this computer that declare the type, in catalogue order.
    pub others: Vec<Choice>,
    /// "In a grove": apps a **running** grove exported that declare the type, for a file that is
    /// in that grove. A file anywhere else has none (no mapping is invented, #1074).
    pub in_groves: Vec<Choice>,
    /// The same for a grove that is stopped: each starts it first. A caller shows these only
    /// after the person has asked for them, with the words "starts it first"; the mockup's list
    /// is [`in_groves`](Self::in_groves) alone.
    pub stopped_groves: Vec<Choice>,
    /// "Other application…": every other shown app on this computer that can open files, whether
    /// or not it declares the type. Choosing one never offers Always.
    pub other_applications: Vec<Choice>,
}

fn same_grove(app: &Origin, g: &GroveName) -> bool {
    matches!(app, Origin::Grove(n) if n.as_str() == g.as_str())
}

/// The choices for `target`. Pure and total. A folder has none (Open with is for files).
///
/// - Host apps are every shown app that is not a grove's; the default is
///   [`Snapshot::handler`], marked first.
/// - A grove's exported app is offered only for a file inside that grove's home, and only if the
///   grove is running (or, in `stopped_groves`, stopped). A host handler is never assumed to be
///   installed in a grove.
/// - Always is allowed exactly where [`Choice::always`] is `Some`.
pub fn choices(target: &PathTarget, snap: &Snapshot, groves: &[GroveInfo]) -> Choices {
    if target.kind != EntryKind::File {
        return Choices::default();
    }
    let mime = target.mime.clone();
    let choice = |a: &AppEntry, place: Place, starts: Option<GroveName>, declares: bool| Choice {
        app: a.id.clone(),
        name: a.name.clone(),
        icon: a.icon.clone(),
        always: match (&place, &mime) {
            (Place::Host, Some(m)) if declares => Some(m.clone()),
            _ => None,
        },
        place,
        starts,
    };
    let on_host = |a: &&AppEntry| a.shown && !matches!(a.origin, Origin::Grove(_));
    let declares = |a: &AppEntry| mime.as_ref().is_some_and(|m| a.opens(m));

    let handler = mime.as_ref().and_then(|m| snap.handler(m));
    let default = handler
        .filter(|a| on_host(a) && declares(a))
        .map(|a| choice(a, Place::Host, None, true));
    let others: Vec<Choice> = snap
        .apps
        .iter()
        .filter(on_host)
        .filter(|a| declares(a) && default.as_ref().is_none_or(|d| d.app != a.id))
        .map(|a| choice(a, Place::Host, None, true))
        .collect();
    let listed = |a: &AppEntry| {
        default.as_ref().is_some_and(|d| d.app == a.id) || others.iter().any(|o| o.app == a.id)
    };
    let other_applications = snap
        .apps
        .iter()
        .filter(on_host)
        .filter(|a| !a.mime_types.is_empty() && !listed(a))
        .map(|a| choice(a, Place::Host, None, false))
        .collect();

    let (mut in_groves, mut stopped_groves) = (Vec::new(), Vec::new());
    if let Location::Grove { name, .. } = &target.location {
        for a in snap
            .apps
            .iter()
            .filter(|a| a.shown && declares(a) && same_grove(&a.origin, name))
        {
            match grove_use(name, groves) {
                GroveUse::Ready => {
                    in_groves.push(choice(a, Place::Grove(name.clone()), None, true));
                }
                GroveUse::Stopped => stopped_groves.push(choice(
                    a,
                    Place::Grove(name.clone()),
                    Some(name.clone()),
                    true,
                )),
                GroveUse::No => {}
            }
        }
    }
    Choices {
        mime,
        default,
        others,
        in_groves,
        stopped_groves,
        other_applications,
    }
}

/// The steps that open several files of one type with one chosen app: one start of the grove if
/// it is stopped and the offers said so, then **one** launch carrying every path, in the order
/// given. Pure and total.
///
/// `offers` are those of [`Choice::offers`], one per file. Each is checked by
/// [`plan`](super::plan) on its own (so a missing or changed app, a grove that stopped, gone or
/// does not hold the path are refused), and all must be the same choice.
///
/// # Errors
/// [`Refused::MixedSelection`] for no offers, anything but an Open with the same app, place and
/// start on a file, or files whose types are not all known and equal; otherwise whatever `plan`
/// says about the first offer that fails.
pub fn plan_many(
    offers: &[Offer],
    snap: &Snapshot,
    groves: &[GroveInfo],
) -> Result<Vec<Step>, Refused> {
    let first = offers.first().ok_or(Refused::MixedSelection)?;
    let mut mime: Option<&MimeType> = None;
    for o in offers {
        let Target::Path(p) = &o.target else {
            return Err(Refused::MixedSelection);
        };
        let same = o.what == first.what && o.place == first.place && o.starts == first.starts;
        let known = p.kind == EntryKind::File
            && p.mime.is_some()
            && mime.is_none_or(|m| Some(m) == p.mime.as_ref());
        if !(same && known && matches!(o.what, What::Open(_))) {
            return Err(Refused::MixedSelection);
        }
        mime = p.mime.as_ref();
    }
    let mut steps = plan(first, snap, groves)?;
    for o in offers.iter().skip(1) {
        let mut next = plan(o, snap, groves)?;
        match (steps.last_mut(), next.pop()) {
            (
                Some(Step::Launch(Launch::OpenWith { paths, .. })),
                Some(Step::Launch(Launch::OpenWith { paths: more, .. })),
            ) => paths.extend(more),
            _ => return Err(Refused::MixedSelection),
        }
    }
    Ok(steps)
}
