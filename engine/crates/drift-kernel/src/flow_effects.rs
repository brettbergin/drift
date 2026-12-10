//! `flow.effects`: the effect sites of one file, by the boundary table
//! of its language's pack (`drift_flow::Effects`).
//!
//! One file is read, so it answers at once: of an open document as it
//! stands, of a path with its text, or of a file as it is on disk.
//! Nothing here is kept between commands, and a folder's own rules
//! have no part in it: a door is the runtime's, and a pack's to name.

use std::fs;
use std::path::Path;

use drift_flow::{Catalogs, EffectSite, Readers};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commands::{io_error, parse};
use crate::{CommandError, CommandSpec, Engine};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectsArgs {
    /// An open document, by its number.
    doc: Option<u64>,
    /// Or a file, by its path.
    path: Option<String>,
    /// With a path: its text. Left out, the file is read.
    text: Option<String>,
}

/// A site as it is answered.
fn site_json(site: &EffectSite) -> Value {
    let mut answer = json!({
        "effect": site.effect,
        "module": site.module,
        "name": site.name,
        "bytes": [site.bytes.start, site.bytes.end],
        "at": site.at,
        "text": site.text,
        "indent": site.indent,
        "sure": site.sure,
        "how": site.how.word(),
        "call": site.call,
        "native": site.native,
        "origin": site.origin.word(),
        "certain": site.certain,
    });
    // What a package reads only for itself, and does not hand out.
    if site.inside {
        answer["inside"] = json!(true);
    }
    answer
}

/// The effect sites of one file.
fn flow_effects(engine: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let EffectsArgs { doc, path, text } = parse(args)?;
    // The file's name, its text, and its language if that is known
    // already.
    let (path, text, known) = match (doc, path) {
        (Some(doc), None) if text.is_none() => {
            let document = engine.document_mut(doc)?;
            let rope = document.buffer.text();
            let path = document
                .path()
                .or(document.like.as_deref())
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            let known = document.language.as_ref().map(|(pack, _)| pack.clone());
            (path, rope.slice_to_string(0..rope.len_bytes()), known)
        }
        (None, Some(path)) => {
            let text = match text {
                Some(text) => text,
                None => fs::read_to_string(&path).map_err(|error| io_error(&error))?,
            };
            (path, text, None)
        }
        _ => {
            return Err(CommandError::new(
                "bad_arguments",
                "the effects of a file are asked for by doc, or by path and its text: one of the \
                 two",
            ));
        }
    };
    let mut languages = engine.languages.borrow_mut();
    let (catalogs, mut problems) = Catalogs::load(languages.packs());
    let mut readers = Readers::new(catalogs);
    let pack = known
        .filter(|pack| readers.reads_as(pack))
        .or_else(|| readers.language(&languages, &path, &text));
    let file = pack
        .as_deref()
        .and_then(|pack| readers.read_as(&mut languages, pack, &path, &text));
    problems.extend(readers.take_problems());
    drop(languages);
    // The sites of a package's name, where the file is a folder's
    // whose read of its packages is done and the file is as it was
    // read: that read is used, and nothing more is read.
    let from_packages = file.as_ref().and_then(|_| {
        crate::flow_packages::package_sites(engine, Path::new(&path), &text, site_json)
    });
    let table_only = from_packages.is_none();
    let mut sites: Vec<(usize, usize, Value)> = file
        .iter()
        .flat_map(|file| &file.facts.effects)
        .map(|site| (site.bytes.start, site.bytes.end, site_json(site)))
        .collect();
    for site in from_packages.into_iter().flatten() {
        let bytes = |at: usize| {
            site["bytes"][at]
                .as_u64()
                .and_then(|byte| usize::try_from(byte).ok())
                .unwrap_or_default()
        };
        sites.push((bytes(0), bytes(1), site));
    }
    sites.sort_by_key(|(start, end, _)| (*start, std::cmp::Reverse(*end)));
    let effects: Vec<Value> = sites.into_iter().map(|(_, _, site)| site).collect();
    Ok(json!({
        "language": file.as_ref().and(pack),
        "effects": effects,
        "table_only": table_only,
        "problems": problems,
    }))
}

pub(crate) const COMMANDS: &[CommandSpec] = &[CommandSpec {
    name: "flow.effects",
    title: "A File's Effects",
    run: flow_effects,
}];
