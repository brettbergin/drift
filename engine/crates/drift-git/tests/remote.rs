//! Fetching, pulling, and pushing, against a remote that is a folder
//! beside the repository. Each is done by drift in one repository and
//! by git itself in its twin, which must end up the same; and a push
//! never overwrites what it has not seen.
// What only its Unix tests use.
#![cfg_attr(windows, allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{Fixture, twins};
use drift_git::{Error, Git, Progress, Push, Repo, Watch};

/// A repository with one commit that follows `origin`, a bare
/// repository beside it.
fn with_a_remote(fixture: &Fixture) {
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    let origin = fixture.top().join("origin.git");
    fixture.git(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        origin.to_str().unwrap(),
    ]);
    fixture.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    fixture.git(&["push", "-q", "-u", "origin", "main"]);
}

/// Someone else pushes a commit that changes `file` to `text`.
fn someone_else_pushes(fixture: &Fixture, file: &str, text: &str) {
    let other = fixture.top().join("other");
    if !other.exists() {
        let origin = fixture.top().join("origin.git");
        fixture.git_in(
            &fixture.top(),
            &[
                "clone",
                "-q",
                origin.to_str().unwrap(),
                other.to_str().unwrap(),
            ],
        );
    }
    fixture.git_in(&other, &["pull", "-q"]);
    fs::write(other.join(file), text).unwrap();
    fixture.git_in(&other, &["add", "-A"]);
    fixture.git_in(&other, &["commit", "-q", "-m", "theirs"]);
    fixture.git_in(&other, &["push", "-q"]);
}

/// What the remote's `main` is at.
fn remote_main(fixture: &Fixture) -> String {
    fixture
        .git_in(&fixture.top().join("origin.git"), &["rev-parse", "main"])
        .trim()
        .to_string()
}

#[test]
fn fetching_is_git_fetch() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
    });
    ours.repo().fetch().unwrap();
    gits.git(&["fetch", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        ours.git(&["rev-parse", "origin/main"]).trim(),
        remote_main(&ours)
    );
    assert_eq!(ours.repo().status().unwrap().head.behind, 1);
    assert!(
        !ours.root().join("b.txt").exists(),
        "fetched, not yet in the folder"
    );
}

#[test]
fn pulling_is_git_pull() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
    });
    ours.repo().pull().unwrap();
    gits.git(&["pull", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(ours.read("b.txt"), "theirs\n");
    assert_eq!(ours.head(), remote_main(&ours));
}

#[test]
fn pushing_is_git_push() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        fixture.write("a.txt", "two\n");
        fixture.commit("second");
    });
    ours.repo().push(Push::Plain).unwrap();
    gits.git(&["push", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(remote_main(&ours), ours.head());
    assert_eq!(remote_main(&gits), gits.head());
}

#[test]
fn a_branch_that_follows_nothing_is_pushed_to_one_of_its_name_and_follows_it() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        fixture.git(&["switch", "-q", "-c", "topic"]);
        fixture.write("a.txt", "topic\n");
        fixture.commit("on topic");
    });
    ours.repo().push(Push::SetUpstream).unwrap();
    gits.git(&["push", "-q", "-u", "origin", "topic"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        ours.repo().status().unwrap().head.upstream.as_deref(),
        Some("origin/topic")
    );
}

/// The last commit here has been replaced, and meanwhile someone else
/// has pushed: the remote has a commit this repository has never seen.
fn rewritten_while_someone_else_pushed(fixture: &Fixture) {
    with_a_remote(fixture);
    fixture.write("a.txt", "two\n");
    fixture.commit("second");
    fixture.git(&["push", "-q"]);
    someone_else_pushes(fixture, "b.txt", "theirs\n");
    fixture.write("a.txt", "two, said better\n");
    fixture.git(&["add", "-A"]);
    fixture.git(&["commit", "-q", "--amend", "-m", "second, said better"]);
}

#[test]
fn a_push_that_would_overwrite_is_refused() {
    let (ours, gits) = twins(rewritten_while_someone_else_pushed);
    let theirs = remote_main(&ours);
    let refused = ours.repo().push(Push::Plain);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(remote_main(&ours), theirs);
    assert_eq!(ours.state(), gits.state());
}

#[test]
fn even_when_told_to_overwrite_a_push_does_not_overwrite_what_it_has_not_seen() {
    let (ours, gits) = twins(rewritten_while_someone_else_pushed);
    let theirs = remote_main(&ours);
    // The remote is not where this repository last saw it: someone's
    // commit would be lost unseen.
    let refused = ours.repo().push(Push::ForceWithLease);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
    assert_eq!(remote_main(&ours), theirs, "their commit is still there");
    assert!(gits.try_git(&["push", "-q", "--force-with-lease"]).is_err());
    assert_eq!(ours.state(), gits.state());

    // Seen (fetched), it can be overwritten, on purpose.
    ours.repo().fetch().unwrap();
    gits.git(&["fetch", "-q"]);
    ours.repo().push(Push::ForceWithLease).unwrap();
    gits.git(&["push", "-q", "--force-with-lease"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(remote_main(&ours), ours.head());
}

/// A git that writes down what it is told, a line to a run, and then
/// does it.
#[cfg(unix)]
fn recording_git(fixture: &Fixture, log: &Path) -> Git {
    use std::os::unix::fs::PermissionsExt;
    let real = Git::find(&[]).unwrap().program().to_path_buf();
    let wrapper = fixture.top().join("recording-git");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let mut git = Git::at(wrapper);
    for (key, value) in common::environment(&fixture.top().join("home")) {
        git = git.with_env(&key, &value);
    }
    git
}

#[cfg(unix)]
#[test]
fn git_is_never_told_to_force_a_push_without_a_lease() {
    let fixture = Fixture::new();
    rewritten_while_someone_else_pushed(&fixture);
    let log = fixture.top().join("told.log");
    let repo = Repo::discover(&recording_git(&fixture, &log), &fixture.root()).unwrap();
    let _ = repo.push(Push::Plain);
    let _ = repo.push(Push::ForceWithLease);
    repo.fetch().unwrap();
    repo.push(Push::ForceWithLease).unwrap();
    let _ = repo.push(Push::SetUpstream);

    let told = fs::read_to_string(&log).unwrap();
    let pushes: Vec<&str> = told
        .lines()
        .filter(|line| line.split(' ').any(|word| word == "push"))
        .collect();
    assert_eq!(pushes.len(), 4, "{told}");
    for push in &pushes {
        for word in push.split(' ') {
            assert!(
                word != "--force" && word != "-f" && !word.starts_with("+"),
                "a push was forced: {push}"
            );
        }
    }
    assert_eq!(
        pushes
            .iter()
            .filter(|push| push.contains("--force-with-lease"))
            .count(),
        2,
        "{told}"
    );
}

#[test]
fn with_no_remote_there_is_nowhere_to_push_and_git_says_so() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "one\n");
    fixture.commit("first");
    let refused = fixture.repo().push(Push::Plain);
    assert!(matches!(refused, Err(Error::Failed(_))), "{refused:?}");
}

// Calling off, and hearing how far it has got.

/// Everything a watch has heard, kept for a test to look at.
fn heard_by(watch: Watch) -> (Watch, Arc<Mutex<Vec<Progress>>>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&heard);
    let watch = watch.hearing(move |progress| keep.lock().unwrap().push(progress));
    (watch, heard)
}

#[test]
fn a_fetch_that_is_heard_says_how_far_it_has_got_and_ends_as_git_fetch_does() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
        // And then a great many files more.
        let other = fixture.top().join("other");
        for n in 0..30 {
            fs::write(other.join(format!("{n}.txt")), format!("{n}\n")).unwrap();
        }
        fixture.git_in(&other, &["add", "-A"]);
        fixture.git_in(&other, &["commit", "-q", "-m", "many"]);
        fixture.git_in(&other, &["push", "-q"]);
    });
    let (watch, heard) = heard_by(Watch::new());
    ours.repo().fetch_with(&watch).unwrap();
    gits.git(&["fetch", "-q"]);
    assert_eq!(ours.state(), gits.state());
    let heard = heard.lock().unwrap();
    assert!(!heard.is_empty(), "git said how far it had got");
    for progress in heard.iter() {
        assert!(!progress.phase.is_empty(), "{progress:?}");
        assert!(!progress.phase.starts_with("remote"), "{progress:?}");
        assert_eq!(progress.phase.trim(), progress.phase, "{progress:?}");
        if let Some(total) = progress.total {
            assert!(progress.done <= total, "{progress:?}");
            assert!(progress.percent().unwrap() <= 100, "{progress:?}");
        }
    }
    assert!(
        heard
            .iter()
            .any(|progress| progress.total.is_some() && Some(progress.done) == progress.total),
        "some phase was heard to its end: {heard:?}"
    );
}

#[test]
fn a_pull_and_a_push_that_are_heard_end_as_gits_own_do() {
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
    });
    ours.repo()
        .pull_with(&Watch::new().hearing(|_| {}))
        .unwrap();
    gits.git(&["pull", "-q"]);
    assert_eq!(ours.state(), gits.state());
    for fixture in [&ours, &gits] {
        fixture.write("a.txt", "two\n");
        fixture.commit("second");
    }
    ours.repo()
        .push_with(Push::Plain, &Watch::new().hearing(|_| {}))
        .unwrap();
    gits.git(&["push", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(remote_main(&ours), ours.head());
}

/// A git that, asked to fetch, says it is part way and then takes its
/// time: half a minute, with what it is in `pid` so that a test can
/// see it gone. Anything else it is asked, the real git does.
#[cfg(unix)]
fn slow_git(fixture: &Fixture, pid: &Path) -> Git {
    use std::os::unix::fs::PermissionsExt;
    let real = Git::find(&[]).unwrap().program().to_path_buf();
    let wrapper = fixture.top().join("slow-git");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\n\
             case \" $* \" in\n\
             *' fetch '*)\n\
               printf 'remote: Counting objects:  50%% (1/2)   \\rremote: Counting objects: 100%% (2/2), done.\\n' >&2\n\
               printf 'Receiving objects:  45%% (9/20), 1.00 KiB | 1.00 MiB/s\\r' >&2\n\
               echo $$ > '{0}.part' && mv '{0}.part' '{0}'\n\
               exec sleep 30 ;;\n\
             *) exec '{1}' \"$@\" ;;\n\
             esac\n",
            pid.display(),
            real.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let mut git = Git::at(wrapper);
    for (key, value) in common::environment(&fixture.top().join("home")) {
        git = git.with_env(&key, &value);
    }
    git
}

/// Whether there is a process `pid`.
#[cfg(unix)]
fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(unix)]
#[test]
fn a_fetch_that_is_called_off_stops_at_once_and_says_so() {
    let fixture = Fixture::new();
    with_a_remote(&fixture);
    let pid = fixture.top().join("git.pid");
    let repo = Repo::discover(&slow_git(&fixture, &pid), &fixture.root()).unwrap();
    let (watch, heard) = heard_by(Watch::new());
    let fetching = {
        let watch = watch.clone();
        thread::spawn(move || repo.fetch_with(&watch))
    };
    let until = Instant::now() + Duration::from_secs(20);
    while heard.lock().unwrap().len() < 3 || !pid.exists() {
        assert!(Instant::now() < until, "nothing was heard");
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        *heard.lock().unwrap(),
        vec![
            Progress {
                phase: "Counting objects".to_string(),
                done: 1,
                total: Some(2)
            },
            Progress {
                phase: "Counting objects".to_string(),
                done: 2,
                total: Some(2)
            },
            Progress {
                phase: "Receiving objects".to_string(),
                done: 9,
                total: Some(20)
            },
        ]
    );
    assert_eq!(heard.lock().unwrap()[2].percent(), Some(45));
    let pid = fs::read_to_string(&pid).unwrap().trim().to_string();
    assert!(alive(&pid));

    let asked = Instant::now();
    watch.call_off();
    let ended = fetching.join().unwrap();
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "it stopped at once, not when git was done: {:?}",
        asked.elapsed()
    );
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert_eq!(Error::Cancelled.to_string(), "called off");
    assert!(!alive(&pid), "git is gone");
}

#[test]
fn what_is_called_off_before_it_starts_is_never_run() {
    let fixture = Fixture::new();
    with_a_remote(&fixture);
    someone_else_pushes(&fixture, "b.txt", "theirs\n");
    let watch = Watch::new();
    watch.call_off();
    assert!(watch.called_off());
    let ended = fixture.repo().fetch_with(&watch);
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert_ne!(
        fixture.git(&["rev-parse", "origin/main"]).trim(),
        remote_main(&fixture),
        "nothing was fetched"
    );
}

/// Every lock file under `folder`.
fn locks(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(locks(&path));
        } else if path
            .extension()
            .is_some_and(|extension| extension == "lock")
        {
            found.push(path.display().to_string());
        }
    }
    found
}

#[cfg(unix)]
#[test]
fn a_real_fetch_called_off_part_way_leaves_nothing_locked_and_the_next_fetch_is_git_fetch() {
    use std::os::unix::fs::PermissionsExt;
    let (ours, gits) = twins(|fixture| {
        with_a_remote(fixture);
        someone_else_pushes(fixture, "b.txt", "theirs\n");
    });
    // The remote's end of the fetch takes its time, so that the fetch
    // is called off while git is talking to it.
    let slow = ours.top().join("slow-upload-pack");
    let started = ours.top().join("upload-pack.started");
    fs::write(
        &slow,
        format!(
            "#!/bin/sh\ntouch '{}'\nsleep 30\nexec git-upload-pack \"$@\"\n",
            started.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
    ours.git(&["config", "remote.origin.uploadpack", slow.to_str().unwrap()]);

    let repo = ours.repo();
    let (watch, _) = heard_by(Watch::new());
    let fetching = {
        let watch = watch.clone();
        thread::spawn(move || repo.fetch_with(&watch))
    };
    let until = Instant::now() + Duration::from_secs(20);
    while !started.exists() {
        assert!(Instant::now() < until, "the fetch never reached the remote");
        thread::sleep(Duration::from_millis(10));
    }
    let asked = Instant::now();
    watch.call_off();
    let ended = fetching.join().unwrap();
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "{:?}",
        asked.elapsed()
    );
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert_eq!(locks(&ours.root().join(".git")), Vec::<String>::new());

    ours.git(&["config", "--unset", "remote.origin.uploadpack"]);
    ours.repo().fetch().unwrap();
    gits.git(&["fetch", "-q"]);
    assert_eq!(ours.state(), gits.state());
    assert_eq!(
        ours.git(&["rev-parse", "origin/main"]).trim(),
        remote_main(&ours)
    );
}
