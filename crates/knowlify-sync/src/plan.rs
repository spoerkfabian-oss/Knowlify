//! What has to happen so that two devices are alike.

use std::collections::{BTreeSet, HashMap};

use crate::store::{Index, Print};
use crate::version::{Relation, Version};

/// One of the two devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The one that makes the plan.
    Here,
    /// The other one.
    There,
}

/// One step for one note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// `to` gets the content `new` in the place of `old`; `None` = the note is not there.
    Copy {
        /// The note.
        path: String,
        /// Who gets it.
        to: Side,
        /// The content it has there now.
        old: Option<Print>,
        /// The content it gets.
        new: Print,
        /// Its version then.
        version: Version,
    },
    /// The note is deleted on the device `on`.
    Delete {
        /// The note.
        path: String,
        /// Where.
        on: Side,
        /// The content it has there now.
        old: Print,
        /// Its version then.
        version: Version,
    },
    /// The note gets another place on the device `on`.
    Move {
        /// The old place.
        from: String,
        /// The new place.
        to: String,
        /// Where.
        on: Side,
        /// Its content.
        print: Print,
        /// The versions of the old and the new place.
        versions: [Version; 2],
    },
    /// Both have the same content, and now also the same version.
    Agree {
        /// The note.
        path: String,
        /// Its content.
        print: Print,
        /// The version.
        version: Version,
    },
    /// Both changed the note without knowing of each other. Both changes must stay.
    Both {
        /// The note.
        path: String,
        /// The content here.
        here: Print,
        /// The content there.
        there: Print,
        /// A version that knows both.
        version: Version,
    },
}

fn step(path: &str, here: &Index, there: &Index) -> Option<Step> {
    let path = path.to_owned();
    let (mine, theirs) = (here.get(&path), there.get(&path));
    let version = match (mine, theirs) {
        (Some(a), Some(b)) => a.version.joined(&b.version),
        (Some(one), None) | (None, Some(one)) => one.version.clone(),
        (None, None) => return None,
    };
    let relation = match (mine, theirs) {
        (Some(a), Some(b)) => a.version.relation(&b.version),
        (Some(_), None) => Relation::Newer,
        (None, _) => Relation::Older,
    };
    let print = |entry: Option<&crate::store::Entry>| entry.and_then(|e| e.print.clone());
    let copy = |to, old, new| Step::Copy {
        path: path.clone(),
        to,
        old,
        new,
        version: version.clone(),
    };
    let delete = |on, old| Step::Delete {
        path: path.clone(),
        on,
        old,
        version: version.clone(),
    };
    Some(match (print(mine), print(theirs), relation) {
        (None, None, _) => return None,
        (Some(a), Some(b), relation) if a == b => {
            if relation == Relation::Same {
                return None;
            }
            Step::Agree {
                path,
                print: a,
                version,
            }
        }
        (Some(new), old, Relation::Newer) => copy(Side::There, old, new),
        (old, Some(new), Relation::Older) => copy(Side::Here, old, new),
        (None, Some(old), Relation::Newer) => delete(Side::There, old),
        (Some(old), None, Relation::Older) => delete(Side::Here, old),
        // Changed on one device and deleted on the other: what was written stays.
        (Some(new), None, _) => copy(Side::There, None, new),
        (None, Some(new), _) => copy(Side::Here, None, new),
        (Some(here), Some(there), _) => Step::Both {
            path,
            here,
            there,
            version,
        },
    })
}

/// All steps, in the order of the paths. A note deleted in one place that appears in another one is moved.
pub fn plan(here: &Index, there: &Index) -> Vec<Step> {
    let paths: BTreeSet<&String> = here.keys().chain(there.keys()).collect();
    let mut steps: Vec<Step> = paths
        .into_iter()
        .filter_map(|path| step(path, here, there))
        .collect();
    for side in [Side::Here, Side::There] {
        join_moves(&mut steps, side);
    }
    steps
}

fn join_moves(steps: &mut Vec<Step>, side: Side) {
    let mut gone: HashMap<Print, Vec<(String, Version)>> = HashMap::new();
    for step in &*steps {
        if let Step::Delete {
            path,
            on,
            old,
            version,
        } = step
        {
            if *on == side {
                let place = (path.clone(), version.clone());
                gone.entry(old.clone()).or_default().push(place);
            }
        }
    }
    let mut moved = BTreeSet::new();
    for step in &mut *steps {
        let Step::Copy {
            path,
            to,
            old: None,
            new,
            version,
        } = step
        else {
            continue;
        };
        let from = gone.get_mut(new).filter(|_| *to == side);
        let Some((from, old_version)) = from.and_then(Vec::pop) else {
            continue;
        };
        moved.insert(from.clone());
        *step = Step::Move {
            from,
            to: path.clone(),
            on: side,
            print: new.clone(),
            versions: [old_version, version.clone()],
        };
    }
    steps.retain(|step| {
        !matches!(step, Step::Delete { path, on, .. } if *on == side && moved.contains(path))
    });
}
