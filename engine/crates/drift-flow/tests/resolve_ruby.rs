//! Calls between files in Ruby: a call sent to a constant
//! (`Billing::Invoice.create`) is worked out by where the folder
//! opens that class or module, to a method it has of its own. The
//! app is `tests/apps/resolve/ruby`, read and never run.

mod common;

use common::{app, called, folder, summed};

#[test]
fn a_call_sent_to_a_constant_in_ruby_is_to_that_classs_own_method() {
    let files = app("resolve/ruby");
    assert_eq!(
        summed(&files),
        [
            "app/models/billing/invoice.rb::Billing.Invoice.create fs.write sure 0",
            "app/models/billing/invoice.rb::Billing.Invoice.save fs.write sure 0",
            "app/models/billing/invoice.rb::Billing.Invoice.find fs.read sure 0",
            // Billing::Invoice, from inside Billing; and the one at
            // the top.
            "app/services/billing/sync.rb::Billing.Sync.run fs.write sure 1 by import",
            "app/services/billing/sync.rb::Billing.Sync.top fs.write sure 1 by import",
            "lib/app.rb::start fs.write sure 1 by import",
            "lib/app.rb::found fs.read sure 1 by import",
            "lib/app.rb::top fs.write sure 1 by import",
            "lib/app.rb::tools fs.write sure 1 by import",
            "lib/app.rb::util fs.read sure 1 by import",
            // A method of a value is by its name.
            "lib/app.rb::instance fs.write unsure 1 by name",
            // `missing` sends what the class does not write itself.
            // A constant the folder does not open: by name.
            "lib/app.rb::library fs.write unsure 1 by name, one of 2",
            // Opened in two files, the method in both.
            "lib/app.rb::report fs.read unsure 1 by import, one of 2",
            "lib/invoice.rb::Invoice.create fs.write sure 0",
            "lib/reopened.rb::Report.build fs.read sure 0",
            "lib/reopened_again.rb::Report.build fs.read sure 0",
            "lib/tools.rb::Tools.wipe fs.write sure 0",
            "lib/tools.rb::Util.read fs.read sure 0",
        ]
    );
}

#[test]
fn calls_in_ruby_are_counted_for_the_method_they_are_to() {
    let files = app("resolve/ruby");
    assert_eq!(
        called(&files),
        [
            // run and start; and library, which is not sure.
            "app/models/billing/invoice.rb::Billing.Invoice.create 3 unsure 1",
            "app/models/billing/invoice.rb::Billing.Invoice.save 1 unsure 1",
            "app/models/billing/invoice.rb::Billing.Invoice.find 1 unsure 0",
            // The two tops; and library.
            "lib/invoice.rb::Invoice.create 3 unsure 1",
            "lib/reopened.rb::Report.build 1 unsure 1",
            "lib/reopened_again.rb::Report.build 1 unsure 1",
            "lib/tools.rb::Tools.wipe 1 unsure 0",
            "lib/tools.rb::Util.read 1 unsure 0",
        ]
    );
}

#[test]
fn a_constant_is_the_nearest_of_its_name_from_where_the_call_is_written() {
    let files = folder(&[
        (
            "lib/a.rb",
            "module Shop\n  module Store\n    def self.load(path)\n      File.read(path)\n    end\n  end\n\n  class Till\n    def open\n      Store.load(\"till\")\n    end\n  end\nend\n",
        ),
        (
            "lib/b.rb",
            "module Store\n  def self.load(path)\n    File.delete(path)\n  end\nend\n\nclass Shop::Back\n  def open\n    Store.load(\"back\")\n  end\nend\n",
        ),
    ]);
    assert_eq!(
        summed(&files),
        [
            "lib/a.rb::Shop.Store.load fs.read sure 0",
            "lib/a.rb::Shop.Till.open fs.read sure 1 in this file",
            "lib/b.rb::Store.load fs.write sure 0",
            // What is written in `class Shop::Back` is in Shop::Back
            // and not in Shop, as Ruby has it: the Store at the top
            // is the nearest.
            "lib/b.rb::Shop.open fs.write sure 1 in this file",
        ]
    );
}

#[test]
fn a_census_counts_a_call_sent_to_a_constant_in_ruby_as_sure() {
    let mut files = folder(&[
        (
            "lib/vault.rb",
            "require \"openssl\"\n\nclass Vault\n  def self.seal(key)\n    OpenSSL::Cipher.new(\"aes-256-gcm\")\n  end\nend\n",
        ),
        (
            "lib/app.rb",
            "def start(key)\n  Vault.seal(key)\nend\n\ndef other(vault, key)\n  vault.seal(key)\nend\n",
        ),
    ]);
    common::families(&mut files);
    let taken = drift_flow::census(&files, &drift_flow::Bounds::default(), &[], None);
    let family = taken
        .families
        .iter()
        .find(|family| family.kind == "cipher")
        .expect("a family of ciphers");
    let ways: Vec<String> = family
        .ways
        .iter()
        .map(|way| {
            format!(
                "{} callers={} unsure={}",
                way.place, way.callers, way.unsure
            )
        })
        .collect();
    // start's call is sure; other's is sent to a value.
    assert_eq!(ways, ["lib/vault.rb::Vault.seal callers=2 unsure=1"]);
}
