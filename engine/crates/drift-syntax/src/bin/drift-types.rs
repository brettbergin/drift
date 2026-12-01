//! Prints what the language packs say macOS calls their files, as one
//! of the lists the app's bundle is built with.
//!
//! ```text
//! drift-types <packs> quicklook|declarations|documents
//! ```
//!
//! The list goes to standard output as JSON, which is what `plutil
//! -replace KEY -json` takes. `Scripts/bundle.sh` runs it.

use std::path::Path;
use std::process::ExitCode;

use drift_syntax::{Packs, types};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [packs, kind] = args.as_slice() else {
        eprintln!("usage: drift-types <packs> quicklook|declarations|documents");
        return ExitCode::from(64);
    };
    let folder = Path::new(packs);
    let (packs, problems) = Packs::load(folder, &folder.join("grammars"));
    // A pack that cannot be read would silently drop its files from the
    // bundle's lists: say so and build nothing.
    if !problems.is_empty() {
        for problem in problems {
            eprintln!("drift-types: {problem}");
        }
        return ExitCode::FAILURE;
    }
    match types::plist_json(&packs, kind) {
        Some(list) => {
            println!("{list}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("drift-types: there is no list called {kind}");
            ExitCode::from(64)
        }
    }
}
