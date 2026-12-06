//! Which paths a change touches: a path with a step on a line that
//! changed, and a path that was not there before the change.

mod common;

use std::collections::HashSet;

use common::found;
use drift_flow::Changed;

const APP: &str = "\
def search():
    q = request.args.get('q')
    return run_query(q)

def ping():
    return eval(request.args['x'])
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

#[test]
fn a_path_is_touched_if_any_step_of_it_is_on_a_line_that_changed() {
    let mut found = found(&[("app.py", APP), ("db.py", DB)]);
    assert_eq!(found.paths.len(), 2);
    assert!(found.paths.iter().all(|path| path.changed.is_none()));
    let before: HashSet<String> = found.paths.iter().map(|p| p.fingerprint.clone()).collect();

    // Only the sink's line in db.py changed.
    found.compared(
        |file, first, last| file == "db.py" && first <= 1 && 1 <= last,
        &before,
    );
    let to_sql = found.paths.iter().find(|p| p.sink.rule == "SQL").unwrap();
    let to_eval = found.paths.iter().find(|p| p.sink.rule == "Eval").unwrap();
    assert_eq!(
        to_sql.changed,
        Some(Changed {
            touched: true,
            new: false
        })
    );
    assert_eq!(
        to_eval.changed,
        Some(Changed {
            touched: false,
            new: false
        })
    );

    // The call's line in app.py: a hop is a step too.
    found.compared(
        |file, first, last| file == "app.py" && first <= 2 && 2 <= last,
        &before,
    );
    let to_sql = found.paths.iter().find(|p| p.sink.rule == "SQL").unwrap();
    assert_eq!(to_sql.changed.map(|c| c.touched), Some(true));
}

#[test]
fn a_path_whose_fingerprint_was_not_there_before_is_new() {
    let before: HashSet<String> = found(&[("app.py", APP)])
        .paths
        .iter()
        .map(|p| p.fingerprint.clone())
        .collect();
    assert_eq!(before.len(), 1, "without db.py only the eval");
    let mut found = found(&[("app.py", APP), ("db.py", DB)]);
    found.compared(|_, _, _| false, &before);
    let said: Vec<(String, Option<Changed>)> = found
        .paths
        .iter()
        .map(|p| (p.sink.rule.clone(), p.changed))
        .collect();
    assert!(
        said.contains(&(
            "SQL".into(),
            Some(Changed {
                touched: false,
                new: true
            })
        )),
        "{said:?}"
    );
    assert!(
        said.contains(&(
            "Eval".into(),
            Some(Changed {
                touched: false,
                new: false
            })
        )),
        "{said:?}"
    );
    let json = serde_json::to_value(&found.paths[0]).unwrap();
    assert!(json["changed"]["touched"].is_boolean(), "{json}");
}
