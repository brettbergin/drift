//! Effect summaries: what each function of a folder reaches through
//! the functions it calls, with the chain of calls that reaches it and
//! whether every link of it is sure. The app is
//! `tests/apps/effects_graph`, read by the catalogs and the boundary
//! table the Python pack really has.

mod common;

use common::{real, root, under};
use drift_flow::{Bounds, File, Known, Reached, Resolved, Scope, Spot, Summaries, summaries};

fn app() -> Vec<File> {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects_graph");
    let files = under(&folder);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".py"))
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    real(&sources)
}

/// Every effect of every function, one a line: the place, the effect,
/// whether it is sure, how many calls away its door is, and whether
/// it was cut off by a bound.
fn told(files: &[File], all: &Summaries) -> Vec<String> {
    let mut lines = Vec::new();
    for scope in all.scopes() {
        let summary = all.summary(files, scope);
        for reached in &summary.effects {
            lines.push(format!(
                "{} {} {} {}{}",
                summary.place,
                reached.effect,
                if reached.sure { "sure" } else { "unsure" },
                reached.depth,
                if reached.cut { " cut" } else { "" },
            ));
        }
    }
    lines
}

/// The function at `place` (`file::function`, the function's name
/// with what it is written in), or the top of the file `place`.
fn scope(files: &[File], all: &Summaries, place: &str) -> Scope {
    all.scopes()
        .find(|scope| all.summary(files, *scope).place == place)
        .unwrap_or_else(|| panic!("no {place}"))
}

fn reached(files: &[File], all: &Summaries, place: &str, effect: &str) -> Reached {
    all.chain(files, scope(files, all, place), effect)
        .unwrap_or_else(|| panic!("{place} does not reach {effect}"))
}

fn how(resolved: Resolved) -> &'static str {
    match resolved {
        Resolved::Import { .. } => "import",
        Resolved::Server { .. } => "server",
        Resolved::Name {
            same_file: true, ..
        } => "this file",
        Resolved::Name { .. } => "name",
        Resolved::Written => "written",
    }
}

/// A chain as lines, counted from 1 as a person reads them.
fn chain(reached: &Reached) -> Vec<String> {
    let mut lines: Vec<String> = reached
        .chain
        .iter()
        .map(|link| {
            format!(
                "{}:{} {} -> {} ({}{})",
                link.file,
                link.at.line + 1,
                link.function.as_deref().unwrap_or("the file"),
                link.callee,
                how(link.resolved),
                if link.sure { "" } else { ", unsure" },
            )
        })
        .collect();
    if let Some(door) = &reached.door {
        lines.push(format!(
            "{}:{} {}: {}:{} {}{}",
            door.file,
            door.at.line + 1,
            door.function.as_deref().unwrap_or("the file"),
            door.module,
            door.name,
            door.effect,
            if door.sure { "" } else { " unsure" },
        ));
    }
    lines
}

#[test]
fn every_function_has_what_it_reaches_and_how_far_and_whether_it_is_sure() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    assert_eq!(
        told(&files, &all),
        [
            "app/api.py::profile net.http sure 2",
            "app/client.py::get net.http sure 1",
            "app/client.py::report net.http sure 2",
            "app/client.py::report stream sure 1",
            "app/conf.py::settings fs.read unsure 1",
            "app/doors.py::fetch net.http sure 0",
            "app/doors.py::setting env sure 0",
            "app/doors.py::read_file fs.read sure 0",
            "app/doors.py::log stream sure 0",
            "app/doors.py::stamp clock sure 0",
            "app/doors.py::outer proc sure 1",
            "app/doors.py::outer.inner proc sure 0",
            "app/doors.py::apply net.http unsure 1",
            "app/jobs.py::nightly net.http unsure 1",
            "app/jobs.py::mixed net.http sure 2",
            "app/loops.py::tick clock.sleep sure 0",
            "app/loops.py::countdown clock.sleep sure 1",
            "app/loops.py::ping clock sure 1",
            "app/loops.py::pong clock sure 0",
            "app/main.py net.http sure 4",
            "app/main.py stream sure 0",
            "app/service.py::Service.run net.http sure 2",
            "app/service.py::Service.start net.http sure 3",
            "app/service.py::Box.open fs.write sure 0",
            "app/service.py::Box.sweep fs.write sure 0",
            "app/service.py::load fs.read sure 0",
            "app/service.py::tidy fs.write unsure 1",
            "app/stores.py::Disk.save fs.write sure 0",
            "app/stores.py::keep fs.write unsure 1",
            "app/views.py::show net.http sure 3",
            "app/views.py::both net.http sure 1",
            "tools/deep/yaml.py::parse fs.read sure 0",
            "tools/pick.py::pick random unsure 0",
            "tools/pick.py::pick random.secure sure 1",
            "tools/random.py::choice random.secure sure 0",
        ]
    );
    assert!(!all.truncated);
    assert!(all.unfinished.is_empty());
}

#[test]
fn a_chain_is_each_call_to_the_door_across_files_by_imports() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let show = reached(&files, &all, "app/views.py::show", "net.http");
    assert!(show.sure);
    assert_eq!(
        chain(&show),
        [
            "app/views.py:7 show -> profile (import)",
            "app/api.py:6 profile -> client.get (import)",
            "app/client.py:6 get -> fetch (import)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
    // Each link has its line, to show.
    assert_eq!(show.chain[1].text, "return client.get(\"/users/\" + user)");
    assert_eq!(show.chain[1].indent, 4);
    assert_eq!(show.chain[1].to.as_deref(), Some("get"));
    assert_eq!(show.chain[1].to_file, "app/client.py");
    let door = show.door.as_ref().expect("a door");
    assert_eq!(door.text, "return urllib.request.urlopen(url)");
    assert!(door.call);
}

#[test]
fn the_top_of_a_file_is_a_place_too() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let top = reached(&files, &all, "app/main.py", "net.http");
    assert_eq!(
        chain(&top),
        [
            "app/main.py:5 the file -> show (import)",
            "app/views.py:7 show -> profile (import)",
            "app/api.py:6 profile -> client.get (import)",
            "app/client.py:6 get -> fetch (import)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
    let printed = reached(&files, &all, "app/main.py", "stream");
    assert_eq!(chain(&printed), ["app/main.py:4 the file: :print stream"]);
}

#[test]
fn a_call_matched_by_its_name_alone_is_not_sure() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let nightly = reached(&files, &all, "app/jobs.py::nightly", "net.http");
    assert!(!nightly.sure);
    assert_eq!(
        chain(&nightly),
        [
            "app/jobs.py:6 nightly -> worker.fetch (name, unsure)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
    // A name the function is handed is not the function of that name
    // in its file.
    let apply = reached(&files, &all, "app/doors.py::apply", "net.http");
    assert_eq!(
        chain(&apply),
        [
            "app/doors.py:38 apply -> fetch (this file, unsure)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
    // A bare name is never a call of a method.
    let tidy = reached(&files, &all, "app/service.py::tidy", "fs.write");
    assert_eq!(
        chain(&tidy),
        [
            "app/service.py:31 tidy -> sweep (this file, unsure)",
            "app/service.py:23 sweep: os:rmdir fs.write",
        ]
    );
}

#[test]
fn a_name_two_functions_have_is_not_sure() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let keep = reached(&files, &all, "app/stores.py::keep", "fs.write");
    assert!(!keep.sure);
    assert_eq!(
        chain(&keep),
        [
            "app/stores.py:16 keep -> store.save (this file, unsure)",
            "app/stores.py:7 save: os:rename fs.write",
        ]
    );
}

#[test]
fn a_sure_chain_is_kept_before_a_shorter_one_that_is_not() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let mixed = reached(&files, &all, "app/jobs.py::mixed", "net.http");
    assert!(mixed.sure);
    assert_eq!(
        chain(&mixed),
        [
            "app/jobs.py:11 mixed -> get (import)",
            "app/client.py:6 get -> fetch (import)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
}

#[test]
fn the_chain_kept_is_the_shortest() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    // `both` calls `show` first, four calls from the door, and then
    // `fetch`, which is at it.
    let both = reached(&files, &all, "app/views.py::both", "net.http");
    assert_eq!(
        chain(&both),
        [
            "app/views.py:12 both -> fetch (import)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
}

#[test]
fn functions_that_call_themselves_and_each_other_come_to_an_end() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let countdown = reached(&files, &all, "app/loops.py::countdown", "clock.sleep");
    assert_eq!(
        chain(&countdown),
        [
            "app/loops.py:11 countdown -> tick (this file)",
            "app/loops.py:6 tick: time:sleep clock.sleep",
        ]
    );
    let ping = reached(&files, &all, "app/loops.py::ping", "clock");
    assert_eq!(
        chain(&ping),
        [
            "app/loops.py:17 ping -> pong (this file)",
            "app/loops.py:21 pong: time:time clock",
        ]
    );
    // Two that only call each other reach nothing.
    for place in ["app/loops.py::even", "app/loops.py::odd"] {
        let scope = scope(&files, &all, place);
        assert!(all.summary(&files, scope).effects.is_empty(), "{place}");
        assert!(all.reached(scope).is_empty(), "{place}");
    }
}

#[test]
fn a_function_written_inside_another_is_its_own_and_a_lambda_is_not() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let outer = reached(&files, &all, "app/doors.py::outer", "proc");
    assert_eq!(
        chain(&outer),
        [
            "app/doors.py:34 outer -> inner (this file)",
            "app/doors.py:32 inner: subprocess:run proc",
        ]
    );
    // What a lambda does, the function it is written in does.
    let stamp = reached(&files, &all, "app/doors.py::stamp", "clock");
    assert_eq!(chain(&stamp), ["app/doors.py:26 stamp: time:time clock"]);
}

#[test]
fn a_method_reaches_what_the_functions_it_calls_do() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let start = reached(&files, &all, "app/service.py::Service.start", "net.http");
    assert!(start.sure);
    assert_eq!(
        chain(&start),
        [
            "app/service.py:15 start -> self.run (this file)",
            "app/service.py:12 run -> get (import)",
            "app/client.py:6 get -> fetch (import)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
}

#[test]
fn a_door_whose_module_a_file_of_the_folder_is_named_as_is_not_sure() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    // The file's own site is sure by what the file says: it is the
    // folder that makes it less.
    let pick = files
        .iter()
        .find(|file| file.path == "tools/pick.py")
        .unwrap();
    assert!(pick.facts.effects.iter().all(|site| site.sure));
    let random = reached(&files, &all, "tools/pick.py::pick", "random");
    assert!(!random.sure);
    assert_eq!(
        chain(&random),
        ["tools/pick.py:6 pick: random:choice random unsure"]
    );
    // And what the folder's file of that name does is reached by the
    // import.
    let secure = reached(&files, &all, "tools/pick.py::pick", "random.secure");
    assert!(secure.sure);
    assert_eq!(
        chain(&secure),
        [
            "tools/pick.py:6 pick -> random.choice (import)",
            "tools/random.py:6 choice: os:urandom random.secure",
        ]
    );
}

#[test]
fn an_import_that_names_a_file_only_by_its_last_name_is_not_sure() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    // `import yaml`, with a `yaml.py` two folders away: the folder's
    // file, or a library the folder does not hold.
    let settings = reached(&files, &all, "app/conf.py::settings", "fs.read");
    assert!(!settings.sure);
    assert_eq!(
        chain(&settings),
        [
            "app/conf.py:6 settings -> yaml.parse (import, unsure)",
            "tools/deep/yaml.py:5 parse: :open fs.read",
        ]
    );
    assert_eq!(
        settings.lines(),
        [
            "app/conf.py:6  settings calls yaml.parse (by import, not sure)",
            "tools/deep/yaml.py:5  parse reaches open: fs.read",
        ]
    );
}

#[test]
fn one_function_has_two_effects_by_two_chains() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let scope = scope(&files, &all, "app/client.py::report");
    let summary = all.summary(&files, scope);
    let chains: Vec<Vec<String>> = summary.effects.iter().map(chain).collect();
    assert_eq!(
        chains,
        [
            vec![
                "app/client.py:10 report -> get (this file)".to_string(),
                "app/client.py:6 get -> fetch (import)".to_string(),
                "app/doors.py:9 fetch: urllib.request:urlopen net.http".to_string(),
            ],
            vec![
                "app/client.py:11 report -> log (import)".to_string(),
                "app/doors.py:22 log: :print stream".to_string(),
            ],
        ]
    );
    // The same, without the chains: what a list of a whole folder
    // asks for.
    let cheap: Vec<(String, bool, usize)> = all
        .reached(scope)
        .into_iter()
        .map(|reach| (reach.effect, reach.sure, reach.depth))
        .collect();
    assert_eq!(
        cheap,
        [
            ("net.http".to_string(), true, 2),
            ("stream".to_string(), true, 1)
        ]
    );
}

#[test]
fn what_a_language_server_says_a_call_reaches_is_sure() {
    let files = app();
    let known = [Known {
        at: Spot {
            file: "app/jobs.py".to_string(),
            line: 5,
            column: 20,
        },
        to: Some(Spot {
            file: "app/doors.py".to_string(),
            line: 7,
            column: 5,
        }),
    }];
    let all = summaries(&files, &known, &Bounds::default());
    let nightly = reached(&files, &all, "app/jobs.py::nightly", "net.http");
    assert!(nightly.sure);
    assert_eq!(
        chain(&nightly),
        [
            "app/jobs.py:6 nightly -> worker.fetch (server)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
}

#[test]
fn an_effect_past_the_depth_kept_is_said_and_is_not_sure() {
    let files = app();
    let bounds = Bounds {
        depth: 2,
        ..Bounds::default()
    };
    let all = summaries(&files, &[], &bounds);
    assert!(all.truncated);
    // Two calls away is within it.
    assert!(reached(&files, &all, "app/api.py::profile", "net.http").sure);
    // Three is not: the effect is there, not sure, with as much of
    // the chain as is kept and no door.
    let show = reached(&files, &all, "app/views.py::show", "net.http");
    assert!(!show.sure);
    assert!(show.cut);
    assert_eq!(show.depth, 3);
    assert_eq!(
        chain(&show),
        [
            "app/views.py:7 show -> profile (import)",
            "app/api.py:6 profile -> client.get (import)",
        ]
    );
    let lines = told(&files, &all);
    assert!(
        lines.contains(&"app/main.py net.http unsure 4 cut".to_string()),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"app/service.py::Service.start net.http unsure 3 cut".to_string()),
        "{lines:#?}"
    );
}

#[test]
fn work_that_runs_out_says_which_effects_were_not_followed() {
    let files = app();
    let bounds = Bounds {
        steps: 0,
        ..Bounds::default()
    };
    let all = summaries(&files, &[], &bounds);
    assert!(all.truncated);
    assert_eq!(
        all.unfinished,
        [
            "clock",
            "clock.sleep",
            "env",
            "fs.read",
            "fs.write",
            "net.http",
            "proc",
            "random",
            "random.secure",
            "stream"
        ]
    );
    // What a function does itself is never lost.
    let lines = told(&files, &all);
    assert!(
        lines.contains(&"app/doors.py::fetch net.http sure 0".to_string()),
        "{lines:#?}"
    );
    assert!(lines.iter().all(|line| line.ends_with(" 0")), "{lines:#?}");
}

#[test]
fn a_function_crosses_the_edge_where_it_reaches_a_door_itself() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let fetch = scope(&files, &all, "app/doors.py::fetch");
    let summary = all.summary(&files, fetch);
    let crossings: Vec<(String, String, usize, usize)> = summary
        .crossings
        .iter()
        .map(|crossing| {
            (
                crossing.via.clone(),
                crossing.effect.clone(),
                crossing.sites.len(),
                crossing.sure,
            )
        })
        .collect();
    assert_eq!(
        crossings,
        [("urllib".to_string(), "net.http".to_string(), 1, 1)]
    );
    // The site is the file's own.
    let doors = &files[fetch.file];
    assert_eq!(
        doors.facts.effects[summary.crossings[0].sites[0]].name,
        "urlopen"
    );
    // Others call it: `get` and `both` by import, `nightly` and
    // `mixed` by name, and `apply` what it is handed.
    assert!(summary.wrapper);
    assert_eq!((summary.callers, summary.unsure_callers), (5, 3));

    // One of the language's own names has no package.
    let log = all.summary(&files, scope(&files, &all, "app/doors.py::log"));
    assert_eq!(log.crossings[0].via, "");
    assert_eq!(log.crossings[0].effect, "stream");

    // A door that is not sure is counted as not.
    let pick = all.summary(&files, scope(&files, &all, "tools/pick.py::pick"));
    assert_eq!(
        (pick.crossings[0].via.as_str(), pick.crossings[0].sure),
        ("random", 0)
    );

    // What reaches a door only through others crosses nowhere, and
    // nothing calls the top of a file.
    let show = all.summary(&files, scope(&files, &all, "app/views.py::show"));
    assert!(show.crossings.is_empty());
    let top = all.summary(&files, scope(&files, &all, "app/main.py"));
    assert!(!top.wrapper);
    assert_eq!(top.callers, 0);
    assert_eq!(top.function, None);
}

#[test]
fn a_call_says_what_it_reaches() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let (file, views) = files
        .iter()
        .enumerate()
        .find(|(_, file)| file.path == "app/views.py")
        .unwrap();
    // `profile(user)`, in `show`.
    let call = all.call_at(&files, file, 6, 12).expect("a call");
    assert_eq!(views.facts.calls[call].callee, "profile");
    let carried = all.call(&files, file, call);
    assert_eq!(carried.function.as_deref(), Some("show"));
    assert!(carried.door.is_none());
    assert_eq!(carried.effects.len(), 1);
    assert!(carried.effects[0].sure);
    assert_eq!(carried.effects[0].depth, 3);
    assert_eq!(
        chain(&carried.effects[0]),
        [
            "app/views.py:7 show -> profile (import)",
            "app/api.py:6 profile -> client.get (import)",
            "app/client.py:6 get -> fetch (import)",
            "app/doors.py:9 fetch: urllib.request:urlopen net.http",
        ]
    );
    // A call of a door is the effect itself.
    let (file, doors) = files
        .iter()
        .enumerate()
        .find(|(_, file)| file.path == "app/doors.py")
        .unwrap();
    let call = all.call_at(&files, file, 8, 30).expect("a call");
    assert_eq!(doors.facts.calls[call].callee, "urllib.request.urlopen");
    let carried = all.call(&files, file, call);
    assert_eq!(
        carried.door.as_ref().map(|door| door.name.as_str()),
        Some("urlopen")
    );
    assert_eq!(carried.effects.len(), 1);
    assert_eq!(carried.effects[0].depth, 0);
    assert!(carried.effects[0].sure);
    // No call there.
    assert_eq!(all.call_at(&files, file, 0, 0), None);
}

#[test]
fn counts_say_how_many_functions_have_each_effect() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let counts: Vec<String> = all
        .counts()
        .iter()
        .map(|count| format!("{} {} {}", count.effect, count.sure, count.unsure))
        .collect();
    assert_eq!(
        counts,
        [
            "clock 3 0",
            "clock.sleep 2 0",
            "env 1 0",
            "fs.read 3 1",
            "fs.write 3 2",
            "net.http 10 2",
            "proc 2 0",
            "random 0 1",
            "random.secure 2 0",
            "stream 3 0",
        ]
    );
}

#[test]
fn the_same_files_give_the_same_summaries() {
    let files = app();
    let first = summaries(&files, &[], &Bounds::default());
    for _ in 0..5 {
        let again = summaries(&files, &[], &Bounds::default());
        assert_eq!(told(&files, &first), told(&files, &again));
        for scope in first.scopes() {
            assert_eq!(first.summary(&files, scope), again.summary(&files, scope));
        }
    }
}

#[test]
fn the_lines_of_a_chain_are_ready_to_show() {
    let files = app();
    let all = summaries(&files, &[], &Bounds::default());
    let profile = reached(&files, &all, "app/api.py::profile", "net.http");
    assert_eq!(
        profile.lines(),
        [
            "app/api.py:6  profile calls client.get",
            "app/client.py:6  get calls fetch",
            "app/doors.py:9  fetch reaches urllib.request.urlopen: net.http",
        ]
    );
    let nightly = reached(&files, &all, "app/jobs.py::nightly", "net.http");
    assert_eq!(
        nightly.lines(),
        [
            "app/jobs.py:6  nightly calls worker.fetch (by name, not sure)",
            "app/doors.py:9  fetch reaches urllib.request.urlopen: net.http",
        ]
    );
}
