//! What may carry a capability though no table says it does
//! (docs/capabilities.md, "What may carry another").
//!
//! A requirement over a capability holds the doors the runtime's
//! table gives the capability's effects. Two kinds of door are of
//! another effect and can do the same work: a socket may speak HTTP,
//! written by hand; and a program that is run may do anything, `curl`
//! among it. What goes over a socket, and what a program does, is not
//! read. So the table says which effects of other capabilities may be
//! which capability (`may_be` in `capabilities.toml`: `net.raw` and
//! `proc` may be `http`), and a call of such a door outside the
//! places a requirement lists is said under it as not sure. A socket
//! whose door says its protocol (`net.smtp`) is that, and is not said.
//!
//! It never blocks: that a socket is opened is a lookup, that HTTP is
//! spoken over it is not. Only a door of the runtime's own table that
//! the call is sure to be of is said (a package's name that reaches a
//! socket somewhere inside is what `crate::held` weighs), and only in
//! what the folder holds as its own ([`crate::Left`]).

use std::collections::BTreeMap;

use crate::check::Broken;
use crate::graph::File;
use crate::held::{Carrying, Holding, broken, end, sanctioned_ways};
use crate::only::{callee, inside, shown};
use crate::{Origin, Requirement, Site};

/// What the reason of such a call says, and no other's: it is told by
/// it ([`Carrying::may`]).
const MAY: &str = " and may carry ";

impl Carrying {
    /// Whether this is a call of a door of another capability that
    /// may carry this one ([`may_carry`]), and not one that carries
    /// it: told by its reason, so that what a call carrying a
    /// capability is made of stays as it was.
    #[must_use]
    pub fn may(&self) -> bool {
        !self.holds && self.mention.is_none() && self.why.contains(MAY)
    }
}

/// The calls of `files` that may carry the capability of one of
/// `requirements` outside every place it lists, each as a break drift
/// is not sure of.
#[must_use]
pub fn may_carry(
    files: &[File],
    requirements: &[Requirement],
    holding: &Holding<'_>,
) -> Vec<Broken> {
    let all = holding.capabilities.all();
    let mut found_all = Vec::new();
    let mut carried: BTreeMap<usize, crate::CarriedBy> = BTreeMap::new();
    for requirement in requirements {
        let Some(wanted) = requirement
            .capability
            .as_ref()
            .and_then(|name| all.iter().position(|capability| capability.name == *name))
        else {
            continue;
        };
        let capability = &all[wanted];
        if capability.may_be.is_empty() {
            continue;
        }
        let may_be = |effect: &str| {
            capability
                .may_be
                .iter()
                .any(|wanted| crate::capability::under(wanted, effect))
        };
        let ways = if requirement.scope.is_some() || capability.sanctioned.is_empty() {
            sanctioned_ways(files, &requirement.only_in)
        } else {
            sanctioned_ways(files, &capability.sanctioned)
        };
        for (index, file) in files.iter().enumerate() {
            if !crate::policy::applies(requirement, requirements, &file.path) {
                continue;
            }
            let effects = &file.facts.effects;
            if effects.is_empty() {
                continue;
            }
            let left_in = holding.left.in_file(&file.path, &file.facts.text);
            if left_in.all() {
                continue;
            }
            let of_file = carried
                .entry(index)
                .or_insert_with(|| holding.capabilities.carried(effects));
            let mut found: Vec<(usize, Broken)> = Vec::new();
            let mut seen_calls: Vec<std::ops::Range<usize>> = Vec::new();
            for (at, effect) in effects.iter().enumerate() {
                // A door of the runtime's table, surely called.
                if effect.origin != Origin::Table || !effect.sure || !effect.call {
                    continue;
                }
                // What carries the capability itself is held, or said,
                // as that (`crate::held`).
                if effects.iter().enumerate().any(|(other, site)| {
                    site.bytes == effect.bytes && of_file.by[other].contains(&wanted)
                }) {
                    continue;
                }
                if !may_be(&effect.effect) {
                    continue;
                }
                // What a person calls the door's own kind of work.
                let kind = of_file.by[at]
                    .first()
                    .map_or_else(|| effect.effect.clone(), |by| all[*by].title.clone());
                if seen_calls.contains(&effect.bytes) || left_in.at(effect.bytes.start) {
                    continue;
                }
                let site = Site {
                    bytes: effect.bytes.clone(),
                    at: effect.at,
                    text: effect.text.clone(),
                    indent: effect.indent,
                    ..Site::default()
                };
                if requirement
                    .only_in
                    .iter()
                    .any(|place| inside(file, &site, place))
                {
                    continue;
                }
                seen_calls.push(effect.bytes.clone());
                let door = if effect.module.is_empty() {
                    effect.name.clone()
                } else if effect.name.is_empty() {
                    effect.module.clone()
                } else {
                    format!("{}.{}", effect.module, effect.name)
                };
                let why = format!(
                    "{door} reaches {} (a door of the runtime), which is {}{MAY}{}: \
                     what goes through it is not read, so drift cannot tell whether this is \
                     another way to {}",
                    effect.effect, kind, capability.title, capability.does
                );
                let carrying = Carrying {
                    site: end(file, &site, &capability.name),
                    capability: capability.name.clone(),
                    title: capability.title.clone(),
                    callee: callee(file, &site),
                    shown: shown(file, &site),
                    only_in: requirement.only_in.clone(),
                    effects: vec![effect.effect.clone()],
                    door,
                    origin: Origin::Table,
                    package: None,
                    via: Vec::new(),
                    sure: true,
                    certain: true,
                    holds: false,
                    why,
                    sanctioned: ways.clone(),
                    unrecorded_package: None,
                    unconfirmed: None,
                    mention: None,
                };
                let mut one = broken(requirement, file, &site, carrying);
                // Known apart from a call that carries the capability
                // itself.
                one.fingerprint.push_str("\nmay carry");
                found.push((effect.bytes.start, one));
            }
            found.sort_by_key(|(start, _)| *start);
            let mut seen: Vec<String> = Vec::new();
            for (_, mut one) in found {
                let said = one.fingerprint.clone();
                let turn = seen.iter().filter(|had| **had == said).count();
                seen.push(said.clone());
                let said = if turn == 0 {
                    said
                } else {
                    format!("{said}\n#{turn}")
                };
                one.fingerprint = format!("{:016x}", crate::review::fnv(&said));
                found_all.push(one);
            }
        }
    }
    found_all
}
