//! What a call of a family is shown as: with what it is sent to, where
//! the language writes a call as that and a name (Ruby's
//! `OpenSSL::Cipher.new`). What a break is known by does not change
//! with it: an accepted break stays accepted.

mod common;

use common::{installed, real};
use drift_flow::{Bounds, Breaks, Requirement, census, check};

const RUBY: &str = "class Vault
  def seal(data)
    cipher = OpenSSL::Cipher.new('aes-256-gcm').encrypt
    cipher.update(data) + cipher.final
  end

  def box(key)
    Lockbox.new(key: key)
  end
end
";

/// `RUBY` in a folder with Lockbox installed, which makes an OpenSSL
/// cipher, as the real gem does.
fn vault() -> Vec<drift_flow::File> {
    installed(
        "shown-vault",
        &[
            ("app/lib/vault.rb", RUBY),
            (
                "app/Gemfile.lock",
                "GEM\n  remote: https://rubygems.org/\n  specs:\n    lockbox (1.3.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  lockbox\n\nBUNDLED WITH\n   2.5.0\n",
            ),
            (
                "app/vendor/bundle/ruby/3.3.0/gems/lockbox-1.3.0/lib/lockbox.rb",
                "require \"openssl\"\n\nclass Lockbox\n  def self.new(key:)\n    OpenSSL::Cipher.new(\"aes-256-gcm\")\n  end\nend\n",
            ),
        ],
    )
}

fn only() -> Requirement {
    Requirement {
        name: "One way to encrypt".to_string(),
        calls: Some("cipher".to_string()),
        only_in: vec!["lib/other.rb".to_string()],
        ..Requirement::default()
    }
}

#[test]
fn a_ruby_call_is_shown_with_what_it_is_sent_to() {
    let files = vault();
    let found = census(&files, &Bounds::default(), &[], None);
    let family = found
        .families
        .iter()
        .find(|family| family.kind == "cipher")
        .expect("the cipher family");
    let shown: Vec<(&str, &str, usize)> = family
        .callees
        .iter()
        .map(|callee| (callee.callee.as_str(), callee.shown.as_str(), callee.calls))
        .collect();
    assert_eq!(
        shown,
        [("new", "Lockbox.new", 1), ("new", "OpenSSL::Cipher.new", 1)]
    );
    let direct: Vec<(&str, &str)> = family
        .ways
        .iter()
        .flat_map(|way| &way.direct)
        .map(|direct| (direct.callee.as_str(), direct.shown.as_str()))
        .collect();
    assert!(
        direct.contains(&("new", "OpenSSL::Cipher.new")),
        "{direct:?}"
    );
    assert!(direct.contains(&("new", "Lockbox.new")), "{direct:?}");
}

#[test]
fn a_break_says_what_is_called_in_full_and_is_known_as_it_was() {
    let files = vault();
    let checked = check(&files, &[only()], &Bounds::default(), &[]);
    let broken: Vec<(String, String, String, String)> = checked
        .broken
        .iter()
        .map(|broken| {
            let (callee, shown) = match &broken.breaks {
                Breaks::Call { callee, shown, .. } => (callee.clone(), shown.clone()),
                Breaks::Path(_)
                | Breaks::Capability(_)
                | Breaks::Package(_)
                | Breaks::Import(_)
                | Breaks::Way(_) => {
                    panic!("not a call")
                }
            };
            (callee, shown, broken.fingerprint.clone(), broken.said())
        })
        .collect();
    assert_eq!(broken.len(), 2, "{broken:?}");
    // The fingerprints 0.1.51 gave these two calls: what is accepted
    // in a folder's `.drift/accepted.toml` is still accepted.
    assert_eq!(broken[0].2, "74c3f6ee31449fe7");
    assert_eq!(broken[1].2, "2c8b6ec7cdf8e3a7");
    assert_eq!(broken[0].0, "new");
    assert_eq!(broken[0].1, "OpenSSL::Cipher.new");
    assert_eq!(
        broken[0].3,
        "One way to encrypt: OpenSSL::Cipher.new is called here, outside lib/other.rb"
    );
    assert_eq!(broken[1].1, "Lockbox.new");
}

#[test]
fn a_call_written_whole_is_shown_as_it_was() {
    // Python's callee is what is written already, and a call on what
    // another call gave is not said with all of that.
    let files = real(&[(
        "app/crypto.py",
        "from Crypto.Cipher import AES\n\ndef seal(key, data):\n    return AES.new(key, AES.MODE_GCM).encrypt(data)\n",
    )]);
    let found = census(&files, &Bounds::default(), &[], None);
    let family = found
        .families
        .iter()
        .find(|family| family.kind == "cipher")
        .expect("the cipher family");
    assert_eq!(family.callees[0].callee, "AES.new");
    assert_eq!(family.callees[0].shown, "AES.new");
}
