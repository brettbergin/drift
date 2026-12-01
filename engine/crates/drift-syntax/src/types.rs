//! What macOS calls each language's files, as the lists the app's
//! bundle is built with.
//!
//! The packs say (`[types]` in a `language.toml`); `Scripts/bundle.sh`
//! asks for each list as JSON (`drift-types`) and puts it in the
//! bundle's property lists with `plutil`. So a language's files are
//! previewed and offered in Open With because its pack names their
//! type, and for no other reason.

use serde_json::{Value, json};

use crate::Packs;

/// Types that can be opened in an editor though no pack names them: any
/// text, and a file with no type at all. Opening is not previewing:
/// these are not in the list Quick Look goes by.
const OPENABLE: [&str; 5] = [
    "public.plain-text",
    "public.text",
    "public.source-code",
    "public.script",
    "public.data",
];

/// One of the lists, as JSON. None for a name that is not one of them.
///
/// - `quicklook`: the types the preview extension is offered files of
///   (`QLSupportedContentTypes`): every type a pack names.
/// - `declarations`: the types macOS lacks, as the app declares them
///   (`UTImportedTypeDeclarations`).
/// - `documents`: what the app can open (`CFBundleDocumentTypes`): as
///   an editor, and as an alternate, so that it is offered in Open With
///   and is nobody's default until they choose it.
#[must_use]
pub fn plist_json(packs: &Packs, kind: &str) -> Option<String> {
    let list = match kind {
        "quicklook" => json!(packs.type_identifiers()),
        "declarations" => Value::Array(
            packs
                .type_declarations()
                .into_iter()
                .map(|declared| {
                    json!({
                        "UTTypeIdentifier": declared.identifier,
                        "UTTypeDescription": declared.description,
                        "UTTypeConformsTo": declared.conforms,
                        "UTTypeTagSpecification": {
                            "public.filename-extension": declared.extensions,
                        },
                    })
                })
                .collect(),
        ),
        "documents" => {
            let mut types = packs.type_identifiers();
            for wide in OPENABLE {
                if !types.iter().any(|identifier| identifier == wide) {
                    types.push(wide.to_string());
                }
            }
            json!([{
                "CFBundleTypeName": "Text and source",
                "CFBundleTypeRole": "Editor",
                "LSHandlerRank": "Alternate",
                "LSItemContentTypes": types,
            }])
        }
        _ => return None,
    };
    Some(list.to_string())
}
