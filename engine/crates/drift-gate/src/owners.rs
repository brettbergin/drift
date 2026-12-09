//! `.drift/owners`: whose keys count for a seal, in git's
//! allowed-signers form, a line each:
//!
//! ```text
//! ada@example.com namespaces="drift-seal" ssh-ed25519 AAAAC3... a comment
//! ```
//!
//! A line without `namespaces=` counts too. `ssh-keygen` reads the file
//! itself when a seal is verified ([`crate::seal`]); this reads it only
//! to say who is in it, to say what changed between two of them, and to
//! write a line in or out.

/// The namespace a seal is signed in, so that a signature made for
/// anything else (a commit, a login) is not a seal.
pub const NAMESPACE: &str = "drift-seal";

/// Where the file is, in a folder.
pub const OWNERS: &str = ".drift/owners";

/// One line of the file: a key and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    /// Who, as the line names them (its principals, as written).
    pub identity: String,
    /// The key's type: `ssh-ed25519`.
    pub keytype: String,
    /// The key, in base64, as the line has it.
    pub key: String,
}

/// A public key as a `.pub` file or an agent writes it: its type and
/// the key, whatever comes after left out.
#[must_use]
pub fn public_key(text: &str) -> Option<(String, String)> {
    let mut words = text.split_whitespace();
    let keytype = words.next()?;
    let key = words.next()?;
    (is_keytype(keytype) && key.len() >= 16 && key.bytes().all(is_base64))
        .then(|| (keytype.to_string(), key.to_string()))
}

fn is_base64(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
}

fn is_keytype(word: &str) -> bool {
    (word.starts_with("ssh-") || word.starts_with("ecdsa-") || word.starts_with("sk-"))
        && !word.contains('=')
}

/// The words of a line, a part in double quotes kept in its word.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for letter in line.chars() {
        match letter {
            '"' => {
                quoted = !quoted;
                word.push(letter);
            }
            ' ' | '\t' if !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            _ => word.push(letter),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// The owner a line names, if it names one.
fn owner(line: &str) -> Option<Owner> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let words = words(line);
    let at = words.iter().skip(1).position(|word| is_keytype(word))? + 1;
    Some(Owner {
        identity: words[0].clone(),
        keytype: words[at].clone(),
        key: words.get(at + 1)?.clone(),
    })
}

/// Every owner `text` lists, in its order.
#[must_use]
pub fn parse(text: &str) -> Vec<Owner> {
    text.lines().filter_map(owner).collect()
}

/// The line that makes `identity` an owner by the key `keytype key`.
#[must_use]
pub fn line(identity: &str, keytype: &str, key: &str) -> String {
    format!("{identity} namespaces=\"{NAMESPACE}\" {keytype} {key}\n")
}

/// Whether `identity` can be a line's first word: one word, not a
/// comment, and nothing `ssh-keygen` reads as a pattern or a list.
#[must_use]
pub fn identity_is_right(identity: &str) -> bool {
    !identity.is_empty()
        && !identity.starts_with('#')
        && !identity.starts_with('-')
        && !identity
            .chars()
            .any(|letter| letter.is_whitespace() || matches!(letter, '"' | ',' | '*' | '?' | '!'))
        && !is_keytype(identity)
}

/// `text` with a line added for `identity`, at the end.
#[must_use]
pub fn with(text: &str, identity: &str, keytype: &str, key: &str) -> String {
    let mut text = text.to_string();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&line(identity, keytype, key));
    text
}

/// `text` without the lines of `identity`; every other line, comments
/// too, as it was.
#[must_use]
pub fn without(text: &str, identity: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| owner(line).is_none_or(|owner| owner.identity != identity))
        .collect()
}

/// Who in `owners` holds the key `key`.
#[must_use]
pub fn holder<'a>(owners: &'a [Owner], keytype: &str, key: &str) -> Option<&'a Owner> {
    owners
        .iter()
        .find(|owner| owner.keytype == keytype && owner.key == key)
}

/// What a file to start with says above its lines.
pub const HEAD: &str = "\
# Whose keys count for this folder's seal (drift gate seal; docs/gate.md,
# The seal). A line each, as git's allowed signers are written:
#   <who> namespaces=\"drift-seal\" <key type> <public key>
# A change here counts only once sealed by a key the commit before listed.
";

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIORfN30gfaGWCjQqvpBRIP0p+cl3vhDpNROJP8Xd7QIl";

    #[test]
    fn a_line_is_read_with_its_options_or_without() {
        let text = format!(
            "# ours\n\nada@example.com namespaces=\"drift-seal\" ssh-ed25519 {KEY} ada's\n\
             bo@example.com ssh-ed25519 {KEY}\n\
             cy@example.com valid-after=\"20260101\",namespaces=\"drift-seal,git\" cert-authority \
             sk-ssh-ed25519@openssh.com {KEY}\nnot a line\n"
        );
        let owners = parse(&text);
        let said: Vec<(&str, &str)> = owners
            .iter()
            .map(|owner| (owner.identity.as_str(), owner.keytype.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                ("ada@example.com", "ssh-ed25519"),
                ("bo@example.com", "ssh-ed25519"),
                ("cy@example.com", "sk-ssh-ed25519@openssh.com"),
            ]
        );
        assert!(owners.iter().all(|owner| owner.key == KEY));
        assert_eq!(
            holder(&owners, "ssh-ed25519", KEY).unwrap().identity,
            "ada@example.com"
        );
        assert!(holder(&owners, "ssh-rsa", KEY).is_none());
    }

    #[test]
    fn a_line_is_written_in_and_out_and_the_rest_is_let_be() {
        let first = with(HEAD, "ada@example.com", "ssh-ed25519", KEY);
        let both = with(&first, "bo@example.com", "ssh-ed25519", KEY);
        assert_eq!(parse(&both).len(), 2);
        assert_eq!(without(&both, "bo@example.com"), first);
        assert!(without(&both, "ada@example.com").starts_with(HEAD));
        assert_eq!(parse(&without(&both, "ada@example.com")).len(), 1);
        assert_eq!(
            with("a b ssh-x", "c", "ssh-ed25519", KEY).lines().count(),
            2
        );
    }

    #[test]
    fn a_public_key_is_its_type_and_its_key() {
        assert_eq!(
            public_key(&format!("ssh-ed25519 {KEY} ada@laptop\n")),
            Some(("ssh-ed25519".to_string(), KEY.to_string()))
        );
        assert_eq!(
            public_key("-----BEGIN OPENSSH PRIVATE KEY-----\nb3Bl\n"),
            None
        );
        assert_eq!(public_key(""), None);
    }

    #[test]
    fn a_name_that_would_be_read_as_something_else_is_refused() {
        assert!(identity_is_right("ada@example.com"));
        for wrong in ["", "a b", "#ada", "*", "a,b", "ssh-ed25519", "-x", "a\"b"] {
            assert!(!identity_is_right(wrong), "{wrong}");
        }
    }
}
