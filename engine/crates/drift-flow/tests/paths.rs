//! The ways from a source to a sink: by calls, by what a function
//! hands back, and by one function being written inside another.

mod common;

use common::{files, found, told};
use drift_flow::{Bounds, paths};

/// The paths through `sources` within `bounds`, each as its lines.
fn within(sources: &[(&str, &str)], bounds: Bounds) -> Vec<Vec<String>> {
    paths(&files(sources), &bounds)
        .paths
        .iter()
        .map(common::lines)
        .collect()
}

const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

#[test]
fn a_source_and_a_sink_in_one_function_are_a_path_with_no_hops() {
    let app = "\
def search():
    q = request.args.get('q')
    cursor.execute(q)
";
    assert_eq!(
        told(&[("app.py", app)]),
        [[
            "source app.py:2 Request in search",
            "sink app.py:3 SQL in search"
        ]]
    );
}

#[test]
fn a_sink_written_before_the_source_is_not_reached() {
    let app = "\
def search():
    cursor.execute('select 1')
    q = request.args.get('q')
    return q
";
    assert!(told(&[("app.py", app)]).is_empty());
}

#[test]
fn a_source_written_inside_the_sinks_own_call_reaches_it() {
    let app = "def search():\n    cursor.execute('select ' + request.args['q'])\n";
    assert_eq!(
        told(&[("app.py", app)]),
        [[
            "source app.py:2 Request in search",
            "sink app.py:2 SQL in search"
        ]]
    );
}

#[test]
fn a_sink_written_inside_the_sources_own_expression_is_not_reached_by_it() {
    // What is read comes out of the whole of `input(...)`: what is
    // written inside it ran before there was anything to reach it.
    let inside = "def ask():\n    return input(eval('1 + 1'))\n";
    assert!(told(&[("app.py", inside)]).is_empty());
    // The other way round is the usual way.
    let around = "def ask():\n    return eval(input('? '))\n";
    assert_eq!(
        told(&[("app.py", around)]),
        [["source app.py:2 Typed in ask", "sink app.py:2 Eval in ask"]]
    );
}

#[test]
fn a_source_and_a_sink_in_different_functions_with_no_call_between_are_no_path() {
    let app = "\
def read():
    return request.args.get('q')

def write(q):
    cursor.execute(q)
";
    assert!(told(&[("app.py", app)]).is_empty());
}

const SEARCH: &str = "\
def search():
    q = request.args.get('q')
    return run_query(q)
";

#[test]
fn a_call_hands_what_a_function_has_to_the_function_called() {
    assert_eq!(
        told(&[("app.py", SEARCH), ("db.py", DB)]),
        [[
            "source app.py:2 Request in search",
            "calls run_query at app.py:3 (the only one)",
            "sink db.py:2 SQL in run_query",
        ]]
    );
}

#[test]
fn with_the_call_taken_out_there_is_no_path() {
    let fixed = "\
def search():
    q = request.args.get('q')
    return render(q)
";
    assert!(told(&[("app.py", fixed), ("db.py", DB)]).is_empty());
}

#[test]
fn a_call_made_before_the_data_is_there_hands_nothing_on() {
    let app = "\
def search():
    run_query('select 1')
    q = request.args.get('q')
    return q
";
    assert!(told(&[("app.py", app), ("db.py", DB)]).is_empty());
}

const THROUGH: &str = "\
def search():
    q = request.args.get('q')
    return find(q)

def find(q):
    return run_query(clean(q))
";

#[test]
fn calls_are_followed_through_functions_that_only_pass_things_on() {
    let sources = [("app.py", THROUGH), ("db.py", DB)];
    let whole = [[
        "source app.py:2 Request in search",
        "calls find at app.py:3 (in this file)",
        "calls run_query at app.py:6 (the only one)",
        "sink db.py:2 SQL in run_query",
    ]];
    assert_eq!(told(&sources), whole);
    // No further than it is told to look.
    assert!(
        within(
            &sources,
            Bounds {
                depth: 1,
                ..Bounds::default()
            }
        )
        .is_empty()
    );
    assert_eq!(
        within(
            &sources,
            Bounds {
                depth: 2,
                ..Bounds::default()
            }
        ),
        whole
    );
    assert!(
        within(
            &sources,
            Bounds {
                depth: 0,
                ..Bounds::default()
            }
        )
        .is_empty()
    );
}

const HANDS_BACK: &str = "\
def param():
    return request.args.get('q')

def search():
    q = param()
    cursor.execute(q)
";

#[test]
fn what_a_function_hands_back_goes_to_its_caller() {
    assert_eq!(
        told(&[("app.py", HANDS_BACK)]),
        [[
            "source app.py:2 Request in param",
            "returns to search at app.py:5 (in this file)",
            "sink app.py:6 SQL in search",
        ]]
    );
    assert!(
        within(
            &[("app.py", HANDS_BACK)],
            Bounds {
                returns: 0,
                ..Bounds::default()
            }
        )
        .is_empty()
    );
}

#[test]
fn what_a_caller_did_before_it_was_handed_anything_is_not_reached() {
    let app = "\
def param():
    return request.args.get('q')

def search():
    cursor.execute('select 1')
    run_query('select 2')
    q = param()
    return q
";
    assert!(told(&[("app.py", app), ("db.py", DB)]).is_empty());
}

#[test]
fn what_is_handed_back_can_then_be_handed_on() {
    let app = "\
def param():
    return request.args.get('q')

def search():
    return run_query(param())
";
    assert_eq!(
        told(&[("app.py", app), ("db.py", DB)]),
        [[
            "source app.py:2 Request in param",
            "returns to search at app.py:5 (in this file)",
            "calls run_query at app.py:5 (the only one)",
            "sink db.py:2 SQL in run_query",
        ]]
    );
}

#[test]
fn handing_back_is_followed_once_unless_told_to_go_further() {
    let app = "\
def inner():
    return request.args.get('q')

def outer():
    return inner()

def search():
    cursor.execute(outer())
";
    assert!(
        told(&[("app.py", app)]).is_empty(),
        "twice is further than once"
    );
    assert_eq!(
        within(
            &[("app.py", app)],
            Bounds {
                returns: 2,
                ..Bounds::default()
            }
        ),
        [[
            "source app.py:2 Request in inner",
            "returns to outer at app.py:5 (in this file)",
            "returns to search at app.py:8 (in this file)",
            "sink app.py:8 SQL in search",
        ]]
    );
}

#[test]
fn once_handed_on_nothing_is_handed_back() {
    // What `store` is handed, it does not hand back to `other`, which
    // also calls it.
    let app = "\
def search():
    store(request.args.get('q'))

def store(q):
    return q

def other():
    cursor.execute(store('fixed'))
";
    assert!(told(&[("app.py", app)]).is_empty());
}

const CALLS_RUN: &str = "\
def search():
    q = request.args.get('q')
    return run(q)
";
const RUNS: &str = "\
def run(q):
    cursor.execute(q)
";

#[test]
fn a_call_by_a_name_several_functions_have_goes_to_each_and_says_so() {
    let sources = [("app.py", CALLS_RUN), ("a.py", RUNS), ("b.py", RUNS)];
    assert_eq!(
        told(&sources),
        [
            [
                "source app.py:2 Request in search",
                "calls run at app.py:3 (one of 2)",
                "sink a.py:2 SQL in run",
            ],
            [
                "source app.py:2 Request in search",
                "calls run at app.py:3 (one of 2)",
                "sink b.py:2 SQL in run",
            ],
        ]
    );
    // A name too many functions have says too little, and is not followed.
    assert!(
        within(
            &sources,
            Bounds {
                ambiguity: 1,
                ..Bounds::default()
            }
        )
        .is_empty()
    );
    assert_eq!(
        within(
            &sources,
            Bounds {
                ambiguity: 2,
                ..Bounds::default()
            }
        )
        .len(),
        2
    );
}

#[test]
fn a_function_of_the_name_in_the_calling_file_is_the_one_meant() {
    let app = format!("{CALLS_RUN}\n{RUNS}");
    assert_eq!(
        told(&[("app.py", &app), ("a.py", RUNS), ("b.py", RUNS)]),
        [[
            "source app.py:2 Request in search",
            "calls run at app.py:3 (in this file)",
            "sink app.py:6 SQL in run",
        ]]
    );
}

#[test]
fn a_method_is_found_by_its_name_whatever_it_is_called_on() {
    let app = "\
class Search:
    def get(self):
        q = request.args.get('q')
        return self.store.run_query(q)
";
    let db = "\
class Store:
    def run_query(self, q):
        self.cursor.execute(q)
";
    assert_eq!(
        told(&[("app.py", app), ("db.py", db)]),
        [[
            "source app.py:3 Request in get",
            "calls run_query at app.py:4 (the only one)",
            "sink db.py:3 SQL in run_query",
        ]]
    );
}

#[test]
fn what_is_called_but_is_not_a_name_is_not_followed() {
    let app = "\
def search():
    q = request.args.get('q')
    handlers['run_query'](q)
    make()(q)
";
    assert!(told(&[("app.py", app), ("db.py", DB)]).is_empty());
}

#[test]
fn a_function_written_inside_another_sees_what_the_outer_one_has() {
    let app = "\
def search():
    q = request.args.get('q')
    def later():
        cursor.execute(q)
    return later
";
    assert_eq!(
        told(&[("app.py", app)]),
        [[
            "source app.py:2 Request in search",
            "encloses later at app.py:3 (written inside)",
            "sink app.py:4 SQL in later",
        ]]
    );
    // One with no name is the same.
    let nameless = "\
def search():
    q = request.args.get('q')
    return lambda: cursor.execute(q)
";
    assert_eq!(
        told(&[("app.py", nameless)]),
        [[
            "source app.py:2 Request in search",
            "encloses a function at app.py:3 (written inside)",
            "sink app.py:3 SQL in a function",
        ]]
    );
    // One written before the data is there is not reached.
    let earlier = "\
def search():
    def earlier():
        cursor.execute('fixed')
    q = request.args.get('q')
    return q
";
    assert!(told(&[("app.py", earlier)]).is_empty());
}

#[test]
fn a_file_is_not_a_function_its_functions_are_written_inside() {
    // What is read at the top of a file is not, for that, in reach of
    // every function written under it.
    let app = "\
name = input('? ')

def unrelated():
    cursor.execute('fixed')
";
    assert!(told(&[("app.py", app)]).is_empty());
}

#[test]
fn what_is_at_the_top_of_a_file_is_a_place_like_any_other() {
    let app = "q = input('? ')\nrun_query(q)\n";
    assert_eq!(
        told(&[("app.py", app), ("db.py", DB)]),
        [[
            "source app.py:1 Typed in the file",
            "calls run_query at app.py:2 (the only one)",
            "sink db.py:2 SQL in run_query",
        ]]
    );
}

#[test]
fn a_function_that_calls_itself_does_not_go_round_for_ever() {
    let app = "\
def walk(q):
    walk(q)
    cursor.execute(q)

def search():
    walk(request.args['q'])
";
    assert_eq!(
        told(&[("app.py", app)]),
        [[
            "source app.py:6 Request in search",
            "calls walk at app.py:6 (in this file)",
            "sink app.py:3 SQL in walk",
        ]]
    );
    // Nor two that call each other.
    let ring = "\
def ping(q):
    pong(q)

def pong(q):
    ping(q)
    cursor.execute(q)

def search():
    ping(request.args['q'])
";
    assert_eq!(told(&[("app.py", ring)]).len(), 1);
}

const MANY_WAYS: &str = "\
def search():
    q = request.args.get('q')
    a(q)
    b(q)
    c(q)
    d(q)
    run_query(q)

def a(q):
    run_query(q)

def b(q):
    run_query(q)

def c(q):
    run_query(q)

def d(q):
    run_query(q)
";

#[test]
fn of_many_ways_between_one_source_and_one_sink_the_shortest_few_are_kept() {
    let sources = [("app.py", MANY_WAYS), ("db.py", DB)];
    let kept = told(&sources);
    assert_eq!(kept.len(), 3, "{kept:#?}");
    assert_eq!(kept[0].len(), 3, "the shortest first: straight there");
    assert_eq!(kept[0][1], "calls run_query at app.py:7 (the only one)");
    assert_eq!(kept[1][1], "calls a at app.py:3 (in this file)");
    assert_eq!(kept[2][1], "calls b at app.py:4 (in this file)");
    assert_eq!(
        within(
            &sources,
            Bounds {
                each: 10,
                ..Bounds::default()
            }
        )
        .len(),
        5
    );
    assert_eq!(
        within(
            &sources,
            Bounds {
                each: 1,
                ..Bounds::default()
            }
        )
        .len(),
        1
    );
}

#[test]
fn a_place_reached_by_handing_on_and_by_handing_back_is_two_ways_and_the_few_kept_count_both() {
    // `give` hands what it read on to `take`, and `take` also calls
    // `give` and is handed it back: what it runs has both in it.
    let app = "\
def give():
    q = request.args.get('q')
    return take(q)

def take(q):
    again = give()
    cursor.execute(again + q)
";
    let sources = [("app.py", app)];
    assert_eq!(
        told(&sources),
        [
            [
                "source app.py:2 Request in give",
                "calls take at app.py:3 (in this file)",
                "sink app.py:7 SQL in take",
            ],
            [
                "source app.py:2 Request in give",
                "returns to take at app.py:6 (in this file)",
                "sink app.py:7 SQL in take",
            ],
        ]
    );
    assert_eq!(
        within(
            &sources,
            Bounds {
                each: 1,
                ..Bounds::default()
            }
        )
        .len(),
        1,
        "one path to a sink is one, whichever way it came"
    );
}

#[test]
fn a_call_is_not_followed_into_another_languages_function_of_the_same_name() {
    let script = "function run_query(q) {\n  db.query(q);\n}\n";
    assert!(told(&[("app.py", SEARCH), ("db.js", script)]).is_empty());
    assert_eq!(
        told(&[("app.py", SEARCH), ("db.js", script), ("db.py", DB)]).len(),
        1
    );
}

const TWO_BY_TWO: &str = "\
def search():
    a = request.args.get('a')
    b = request.form.get('b')
    cursor.execute(a + b)
    eval(b + a)
";

#[test]
fn each_source_and_each_sink_makes_a_path_of_its_own_in_the_order_of_the_file() {
    let ends: Vec<(String, String)> = told(&[("app.py", TWO_BY_TWO)])
        .into_iter()
        .map(|lines| (lines[0].clone(), lines[lines.len() - 1].clone()))
        .collect();
    let pair = |source: &str, sink: &str| (source.to_string(), sink.to_string());
    assert_eq!(
        ends,
        [
            pair(
                "source app.py:2 Request in search",
                "sink app.py:4 SQL in search"
            ),
            pair(
                "source app.py:2 Request in search",
                "sink app.py:5 Eval in search"
            ),
            pair(
                "source app.py:3 Request in search",
                "sink app.py:4 SQL in search"
            ),
            pair(
                "source app.py:3 Request in search",
                "sink app.py:5 Eval in search"
            ),
        ]
    );
}

#[test]
fn shorter_paths_come_before_longer_ones_whatever_file_they_are_in() {
    // The file that sorts first holds the longer path.
    let all = told(&[("a.py", SEARCH), ("db.py", DB), ("z.py", TWO_BY_TWO)]);
    let hops: Vec<usize> = all.iter().map(|lines| lines.len() - 2).collect();
    assert_eq!(hops, [0, 0, 0, 0, 1]);
}

#[test]
fn no_more_paths_are_kept_than_the_limit_and_it_is_said_when_there_were_more() {
    let sources = [("app.py", TWO_BY_TWO)];
    let all = found(&sources);
    assert_eq!(all.paths.len(), 4);
    assert!(!all.truncated);
    let some = paths(
        &files(&sources),
        &Bounds {
            limit: 2,
            ..Bounds::default()
        },
    );
    assert_eq!(some.paths.len(), 2);
    assert!(some.truncated);
    let exactly = paths(
        &files(&sources),
        &Bounds {
            limit: 4,
            ..Bounds::default()
        },
    );
    assert_eq!(exactly.paths.len(), 4);
    assert!(!exactly.truncated, "all of them is not too many");
    // Looking stops when it has taken the steps it was allowed.
    let tired = paths(
        &files(&[("app.py", THROUGH), ("db.py", DB)]),
        &Bounds {
            steps: 1,
            ..Bounds::default()
        },
    );
    assert!(tired.paths.is_empty());
    assert!(tired.truncated);
}

#[test]
fn how_far_a_path_is_trusted_falls_with_each_hop_and_each_other_function_of_the_name() {
    let trust = |sources: &[(&str, &str)]| -> Vec<f32> {
        found(sources)
            .paths
            .iter()
            .map(|path| path.confidence)
            .collect()
    };
    let near = |trust: &[f32], wanted: &[f32]| {
        assert_eq!(trust.len(), wanted.len(), "{trust:?}");
        for (had, wanted) in trust.iter().zip(wanted) {
            assert!((had - wanted).abs() < 0.001, "{trust:?} is not {wanted:?}");
        }
    };
    // Nothing worked out: as sure as the catalog.
    near(&trust(&[("app.py", TWO_BY_TWO)]), &[1.0, 1.0, 1.0, 1.0]);
    // The only function of the name, in another file.
    near(&trust(&[("app.py", SEARCH), ("db.py", DB)]), &[0.6]);
    // One in the calling file, then the only one elsewhere.
    near(&trust(&[("app.py", THROUGH), ("db.py", DB)]), &[0.8 * 0.6]);
    // One of two.
    near(
        &trust(&[("app.py", CALLS_RUN), ("a.py", RUNS), ("b.py", RUNS)]),
        &[0.3, 0.3],
    );
    // Handed back is less sure than handed on.
    near(&trust(&[("app.py", HANDS_BACK)]), &[0.8 * 0.7]);
    // Each hop says its own.
    let through = found(&[("app.py", THROUGH), ("db.py", DB)]);
    near(
        &through.paths[0]
            .hops
            .iter()
            .map(|hop| hop.confidence)
            .collect::<Vec<f32>>(),
        &[0.8, 0.6],
    );
}

#[test]
fn a_hop_says_where_it_is_from_and_where_it_goes() {
    let through = found(&[("app.py", THROUGH), ("db.py", DB)]);
    let hops = &through.paths[0].hops;
    assert_eq!(hops[0].from.as_deref(), Some("search"));
    assert_eq!(hops[0].to.as_deref(), Some("find"));
    assert_eq!(
        (hops[0].file.as_str(), hops[0].to_file.as_str()),
        ("app.py", "app.py")
    );
    assert_eq!(
        (hops[0].at.line, hops[0].at.column),
        (2, 11),
        "where what is called is written"
    );
    assert_eq!(
        (hops[0].to_at.line, hops[0].to_at.column),
        (4, 4),
        "where the function called is"
    );
    assert_eq!(hops[1].from.as_deref(), Some("find"));
    assert_eq!(hops[1].to.as_deref(), Some("run_query"));
    assert_eq!(
        (hops[1].file.as_str(), hops[1].to_file.as_str()),
        ("app.py", "db.py")
    );
    assert_eq!(through.paths[0].source.text, "q = request.args.get('q')");
    assert_eq!(through.paths[0].sink.text, "cursor.execute(q)");
    assert_eq!(through.paths[0].sink.kind, "sql");
    // An end says where the function it is in is, so that a function
    // can be told from another of the same name, or of none.
    let at = |end: &drift_flow::End| end.function_at.map(|at| (at.line, at.column));
    assert_eq!(at(&through.paths[0].source), Some((0, 4)), "search");
    assert_eq!(
        at(&through.paths[0].sink),
        Some((0, 4)),
        "run_query, in the other file"
    );
    let nameless = found(&[("app.py", "x = 1\nhandler = lambda: eval(input('? '))\n")]);
    assert_eq!(nameless.paths[0].source.function.as_deref(), Some(""));
    assert_eq!(
        at(&nameless.paths[0].source),
        Some((1, 10)),
        "where the function with no name starts"
    );
    let top = found(&[("app.py", "eval(input('? '))\n")]);
    assert_eq!(top.paths[0].source.function, None);
    assert_eq!(
        top.paths[0].source.function_at, None,
        "the top of a file is nowhere in particular"
    );
    // What is handed back goes from the function called to its caller,
    // and is written where the caller calls it.
    let back = found(&[("app.py", HANDS_BACK)]);
    let hop = &back.paths[0].hops[0];
    assert_eq!(
        (hop.from.as_deref(), hop.to.as_deref()),
        (Some("param"), Some("search"))
    );
    assert_eq!((hop.at.line, hop.at.column), (4, 8));
    assert_eq!((hop.to_at.line, hop.to_at.column), (3, 4));
}

#[test]
fn express_handlers_are_followed_the_same_way() {
    let server = "\
function lookup(name) {
  return db.query('select ' + name);
}

app.get('/find', (req, res) => {
  res.send(lookup(req.query.name));
});

app.get('/safe', (req, res) => {
  res.send(render(req.query.name));
});
";
    assert_eq!(
        told(&[("server.js", server)]),
        [[
            "source server.js:6 Request in a function",
            "calls lookup at server.js:6 (in this file)",
            "sink server.js:2 SQL in lookup",
        ]]
    );
}

#[test]
fn nothing_read_is_nothing_found() {
    let nothing = paths(&[], &Bounds::default());
    assert!(nothing.paths.is_empty() && !nothing.truncated);
    assert!(told(&[("app.py", "x = 1\n")]).is_empty());
}
