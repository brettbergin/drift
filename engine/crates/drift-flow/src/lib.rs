//! Flow: the ways, by calls, from where a stranger's data comes into a
//! program to where it must not reach unchecked.
//!
//! - A [`Catalog`] is what a language pack's `flow.toml` says: what a
//!   function and a call are in the language, and which places are
//!   sources and which are sinks. A [`Project`] is a folder's own
//!   `.drift/flow.toml`, which adds rules and switches rules off.
//!   [`Catalogs`] is every pack's, each with what it inherits.
//! - A [`Reader`] is a catalog made ready for one language. It reads a
//!   parsed file into [`Facts`]: its functions, its calls, and the
//!   places that are sources and sinks. [`Readers`] reads a file of
//!   any language by that language's catalog.
//! - [`paths`] takes the files that were read and finds the ways from
//!   a source to a sink: a [`Path`] is a source, the hops from it, and
//!   a sink.
//! - [`markdown`] and [`sarif`] write the paths out.
//! - [`check`] holds paths to what a folder requires of them
//!   ([`Requirement`]): that every path from some sources to some sinks
//!   passes a place marked as being for something (a check, a
//!   sanitizer), or that there is none. A path that does not is
//!   [`Broken`]. A mark is passed by call or by value ([`By`]); a
//!   requirement with no sources is about every call of its sinks. A
//!   requirement can say instead where the calls of a mark may be made
//!   (Only Here): each call made anywhere else is broken.
//! - [`accepted`] is the breaks a person has accepted
//!   (`.drift/accepted.toml`): its reader, and the one writer of it.
//! - [`census`] says how a folder does each thing today: for each
//!   family of marks (`cipher`), every function that calls it, with
//!   how many calls there are of that function. [`propose`] says what
//!   choosing one as the sanctioned way would write and would break.
//!
//! - [`Capabilities`] are the kinds of work a codebase wants done one
//!   way, each told by effects (`packs/capabilities.toml`, and a
//!   folder's own `[[capability]]`). [`capability_census`] says every
//!   way a folder does each: the functions that cross the folder's
//!   edge themselves, grouped by what they go through, ranked by
//!   spread.
//!
//! - [`Effects`] is a pack's `effects.toml`: the runtime's doors
//!   ([`Door`]), each with the effect it has. A call a file's imports
//!   say is a call of one, or a mention of one that says a mention is
//!   enough, is an [`EffectSite`] among the file's [`Facts`].
//!
//! This is reachability, not proof. A source's data is followed by
//! name, roughly: in one function, so that a sink there is reached
//! only if it is handed something of it, and from one function to
//! another, so that a call is a step only if it is handed something
//! of it too. A sink handed only what is written out in
//! full (`execute("PRAGMA user_version = 1;")`) is no sink at all,
//! and one that is a query is judged by its query alone. A path says that calls lead from a function
//! that reads a stranger's data to one that does something dangerous with what it is handed,
//! and how each step of it was worked out.

pub mod accepted;
pub mod agent;
mod ask;
mod bindings;
mod capability;
mod carry;
mod catalog;
mod catalogs;
mod census;
mod check;
mod config;
mod constants;
mod effects;
mod every;
mod evidence;
mod export;
mod facts;
pub mod families;
mod graph;
mod held;
pub mod imports;
pub mod lasting;
mod layout;
mod left;
pub mod legacy;
mod link;
mod lock;
mod lookalike;
mod manifests;
mod only;
mod own;
mod packages;
pub mod policy;
mod python_output;
mod reach;
mod readers;
mod resolve;
mod review;
mod rust_names;
mod sealed;
mod secure;
mod shape;
mod summary;
mod swift;
mod unclaimed;
mod unconfirmed;
mod unread;
mod value;
mod ways;

pub use ask::{Asked, AskedOf, ask, function_at, function_named};
pub use capability::{
    CAPABILITIES_FILE, Capabilities, Capability, CapabilityEntry, CarriedBy, USUAL_WEIGHT,
};
pub use carry::may_carry;
pub use catalog::{
    By, Catalog, Defined, Holds, Literals, Project, Requirement, Rule, names, names_rule,
};
pub use catalogs::Catalogs;
pub use census::{
    Callee, Caller, Census, Direct, Family, Proposal, SANCTIONED, Way, WayKind, census,
    family_title, propose,
};
pub use check::{Breaks, Broken, Checked, check};
pub use config::{As, Bound, Edit, Look, RequirementEntry, RuleEntry, edit};
pub use constants::{
    CONSTANTS_FILE, Constants, Evidence, Group, Hit, Literal, Set as ConstantSet, inner, integer_of,
};
pub use effects::{
    Door, EFFECTS, EffectHow, EffectSite, Effects, Loaded, Loader, Marked, Mention, MentionKind,
    Origin, Use, UseAs,
};
pub use export::{folder_uri, markdown, sarif};
pub use facts::{
    Call, Derived, Facts, Function, Import, Place, Reader, Scanned, Site, indent, shown,
};
pub use graph::{
    Bounds, Changed, End, File, Found, Hop, HopKind, Known, MANIFEST, Path, Resolved, Spot,
    manifest_of, paths, paths_with,
};
pub use held::{Carrying, Holding, SanctionedWay, Unconfirmed, check_capabilities};
pub use imports::{ImportBreak, ImportKind, Imports, PACKAGE_IMPORTS, check_imports};
pub use lasting::Lasting;
pub use layout::{Layout, Said, Space, SpaceKind};
pub use left::{KEPT_FOR_OTHERS, LISTED_LAST, Left, LeftBy, LeftIn, TOOLING};
pub use lock::{
    LOCK, LOCK_LAYOUT, LOCK_LAYOUT_BEFORE_CONFIRMED, Lock, LockChanges, Locked, LockedEffect,
    LockedHow, LockedName, MOST_PLACES,
};
pub use lookalike::{
    BANDS, BODY_WEIGHT, CALLEES_WEIGHT, CapabilityLookalikes, EFFECTS_WEIGHT, HASHES,
    Index as LookalikeIndex, LEAST_BODY, LEAST_BODY_OF_CONSTRUCTORS, LEAST_BODY_WITHOUT_CALLS,
    Lookalike, MOST_TRIVIAL, ROWS, SHAPE_WEIGHT, THRESHOLD, capability_lookalikes, score,
};
pub use manifests::{
    Dependency, NEW_PACKAGES, Named, NewPackage, added_packages, dependencies,
    dependencies_on_disk, is_manifest, named, new_package_breaks, unrecorded_dependencies,
};
pub use packages::{
    Asked as PackagesAsked, Binding, ClassOutline, ClassRead, Environment, Got, Held, Located,
    Locator, ModuleRead, NameEffect, Outline, PackageBounds, PackageCall, PackageRead, Packages,
    PlaceRead, Source, Sources, Stale, Step, StepHow, Typed, UnrecordedCall, Used, UsedName,
    ValueOutline, locators, read as read_packages, read_recording as read_packages_recording,
};
pub use reach::left_reach;
pub use readers::{Kept, Read, Readers};
pub use review::{Review, Reviews, Verdict, shape};
pub use sealed::{
    SEAL_THE_WAY, SealedAt, SealedWay, WAY_RECIPE, sealed_entry, sealed_ways, way_fingerprint,
};
pub use shape::{
    Callee as FingerprintCallee, Fingerprint, K, RECIPE, Shape, fingerprint, fingerprints, grams,
    words,
};
pub use summary::{
    Arrival, Carried, Count, Crossing, Link, Reach, Reached, Scope, Summaries, Summary, Users,
    summaries,
};
pub use unclaimed::{Claimable, FirstCall, Reaches, Unclaimed, unclaimed_packages};
pub use unconfirmed::{
    ToConfirm, ToConfirmEffect, confirm_command, unconfirmed_in_lock, unconfirmed_packages,
};
pub use unread::{Looked, NotRead, SNIFFED, not_read};
pub use ways::{
    CapabilityCensus, CapabilityWay, CapabilityWays, MentionSeen, ViaFrom, ViaGroup, WayPackage,
    WaySite, WaysPage, capability_census, capability_census_of,
};
