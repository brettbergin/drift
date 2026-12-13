//! Effects in Ruby: a call is an effect site by what it is sent to as
//! it is written (`Net::HTTP.get`, `$stderr.puts`), or, sent to
//! nothing, as one of Kernel's (`system`, backticks); a mention of
//! `ENV` is one. The fixture is `tests/apps/effects/ruby`, whose
//! `expected.txt` lists every sure site.

mod common;
mod fixture_sites;

use common::{real, root, under};
use drift_flow::{EffectHow, File};

/// The fixture's files, read by the packs' own catalogs.
fn app() -> Vec<File> {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects/ruby");
    let files = under(&folder);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".rb"))
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    real(&sources)
}

/// The effect sites of `source`, a file of Ruby, each as its line
/// (from 1), its effect, its door, whether it is a call or a mention,
/// and whether it is not sure.
fn found(source: &str) -> Vec<String> {
    let files = real(&[("lib/app.rb", source)]);
    files[0]
        .facts
        .effects
        .iter()
        .map(|site| {
            assert_eq!(site.how, EffectHow::Global, "{site:?}");
            format!(
                "{} {} {}:{} {}{}",
                site.at.line + 1,
                site.effect,
                site.module,
                site.name,
                if site.call { "call" } else { "use" },
                if site.sure { "" } else { " unsure" },
            )
        })
        .collect()
}

/// What a method is handed is its parameters' names: a default that
/// calls a door names no parameter.
#[test]
fn a_default_in_a_methods_header_is_not_a_name_it_is_handed() {
    let source = "\
def run(cmd = system('true'), *rest, key: 1, &done)
  system('ls')
end
";
    let lines = found(source);
    let at: Vec<&str> = lines
        .iter()
        .map(|line| line.split(' ').next().unwrap_or(""))
        .collect();
    assert_eq!(at, ["1", "2"], "{lines:?}");
}

#[test]
fn the_fixture_has_the_sure_sites_it_lists_and_no_others() {
    let folder = root().join("engine/crates/drift-flow/tests/apps/effects/ruby");
    let listed = fixture_sites::held(&folder, &app());
    assert!(listed > 50, "{listed}");
}

#[test]
fn a_call_is_a_door_by_what_it_is_sent_to_as_written() {
    let source = "\
body = Net::HTTP.get(uri)
text = ::File.read(path)
later = File
  .read(path)
safe = File&.read(path)
scoped = File::read(path)
request = Net::HTTP::Get.new(uri)
";
    assert_eq!(
        found(source),
        [
            "1 net.http Net::HTTP:get call",
            "2 fs.read File:read call",
            "4 fs.read File:read call",
            "5 fs.read File:read call",
            "6 fs.read File:read call",
        ]
    );
}

#[test]
fn a_call_sent_to_a_value_is_no_door() {
    let source = "\
file = File
file.read(path)
config.file.read(path)
File.new(path).read(1)
Net.HTTP.get(uri)
self.system(\"ls\")
shell.system(\"ls\")
@out.puts(\"a\")
stdout.puts(\"a\")
";
    assert_eq!(found(source), ["4 fs.read File:new call"]);
}

#[test]
fn a_call_sent_to_nothing_is_kernels() {
    let source = "\
def run(host)
  puts \"deploying\"
  system(\"ssh\", host)
  sleep 1
  listing = `ls -la`
  revision = %x(git rev-parse HEAD)
  render \"page\"
end
";
    assert_eq!(
        found(source),
        [
            "2 stream :puts call",
            "3 proc :system call",
            "4 clock.sleep :sleep call",
            "5 proc :` call",
            "6 proc :` call",
        ]
    );
}

#[test]
fn a_method_the_file_defines_is_not_kernels() {
    let source = "\
class Shell
  def system(command)
    @ran << command
  end

  def self.open(path)
    new
  end

  def build
    system(\"make\")
    open(\"build.log\")
    Kernel.system(\"make\")
    puts \"built\"
  end
end
";
    assert_eq!(
        found(source),
        ["13 proc Kernel:system call", "14 stream :puts call"]
    );
}

#[test]
fn the_streams_are_doors_by_their_names() {
    let source = "\
$stderr.puts \"a\"
$stdout.write(\"a\")
STDERR.print \"a\"
STDOUT.puts \"a\"
$stdin.gets
$stdout.sync = true
";
    assert_eq!(
        found(source),
        [
            "1 stream $stderr:puts call",
            "2 stream $stdout:write call",
            "3 stream STDERR:print call",
            "4 stream STDOUT:puts call",
        ]
    );
}

#[test]
fn a_mention_of_the_environment_is_a_site() {
    let source = "\
port = ENV[\"PORT\"]
key = ENV.fetch(\"KEY\")
all = ::ENV.to_h
ENV.delete(\"KEY\")
run(ENV)
mine = Config::ENV
name = \"ENV\"
sym = :ENV
";
    assert_eq!(
        found(source),
        [
            "1 env :ENV use",
            "2 env :ENV use",
            "3 env :ENV use",
            "4 env.write ENV:delete call",
            "5 env :ENV use",
        ]
    );
}

#[test]
fn a_constant_the_file_defines_is_its_own() {
    let source = "\
module Billing
  class Random
    def self.rand(limit)
      limit - 1
    end
  end

  Logger = Struct.new(:out)

  def self.pick
    Random.rand(6)
  end

  def self.really
    ::Random.rand(6)
  end

  def self.log
    Logger.new($stdout)
  end

  def self.now
    Time.now
  end
end

class Outer::File
  def self.copy
    File.read(\"a\")
  end
end
";
    assert_eq!(
        found(source),
        ["15 random Random:rand call", "23 clock Time:now call"]
    );
}

#[test]
fn every_name_of_a_class_given_whole_is_a_door_and_nothing_under_it() {
    let source = "\
out, status = Open3.capture2(\"date\")
token = SecureRandom.hex(16)
other = SecureRandom::Extra.hex(16)
";
    assert_eq!(
        found(source),
        [
            "1 proc Open3:capture2 call",
            "2 random.secure SecureRandom:hex call",
        ]
    );
}

#[test]
fn a_compiled_gem_that_is_the_door_is_native() {
    let files = real(&[(
        "lib/app.rb",
        "a = PG.connect(dbname: \"app\")\nb = OpenSSL::Cipher.new(\"aes-256-gcm\")\n",
    )]);
    let sites = &files[0].facts.effects;
    assert_eq!(sites.len(), 2, "{sites:?}");
    assert!(sites[0].native && !sites[1].native);
}

#[test]
fn what_is_run_in_backticks_is_a_call_and_no_family_takes_it_for_a_name() {
    // The family of subprocesses finds it by its own query, once, and
    // no family finds it by the names written inside it.
    let files = real(&[("lib/app.rb", "def f\n  `system rand`\nend\n")]);
    let kinds: Vec<&str> = files[0]
        .facts
        .marks
        .iter()
        .map(|mark| mark.kind.as_str())
        .collect();
    assert_eq!(kinds, ["subprocess"]);
    assert_eq!(files[0].facts.calls.len(), 1);
}

#[test]
fn the_mode_a_file_is_opened_with_says_whether_it_is_written() {
    let source = "\
File.open(path) { |file| file.read }
File.open(path, \"w\") { |file| file.write(text) }
File.open(path, \"rb\")
File.new(path, mode: \"a\")
File.open(path, mode)
open(path, \"r+\")
File.open path, \"w\"
";
    assert_eq!(
        found(source),
        [
            "1 fs.read File:open call",
            "2 fs.write File:open call",
            "3 fs.read File:open call",
            "4 fs.write File:new call",
            "5 fs.read File:open call unsure",
            "6 fs.write :open call",
            "7 fs.read File:open call unsure",
        ]
    );
}

#[test]
fn a_value_put_in_the_environment_writes_it() {
    let source = "\
ENV[\"MODE\"] = \"test\"
ENV[\"PATH\"] += extra
same = ENV[\"MODE\"] == \"test\"
ENV.store(\"MODE\", \"test\")
";
    assert_eq!(
        found(source),
        [
            "1 env.write :ENV use",
            "2 env.write :ENV use",
            "3 env :ENV use",
            "4 env.write ENV:store call",
        ]
    );
}

#[test]
fn a_class_one_name_under_a_module_given_so_is_a_door_and_says_which() {
    let source = "\
a = Digest::SHA3.hexdigest(data)
b = OpenSSL::Cipher::AES256.new(:CBC)
c = Digest.hexdigest(data)
d = Digest::SHA256::Inner.hexdigest(data)
e = Digest::SHA2.new(256)
";
    assert_eq!(
        found(source),
        [
            "1 crypto.digest Digest::SHA3:hexdigest call",
            "2 crypto.cipher OpenSSL::Cipher::AES256:new call",
            "5 crypto.digest Digest::SHA2:new call",
        ]
    );
}

#[test]
fn a_local_environment_constant_is_local_only_in_its_lexical_body() {
    let source = "module Local\n  ENV = {}\n  def self.local\n    ENV['KEY']\n  end\n  ::ENV['REAL']\nend\nENV['OUTSIDE']\n";
    assert_eq!(found(source), ["6 env :ENV use", "8 env :ENV use"]);
    assert_eq!(
        found("class Worker\n  ENV = {}\n  def read\n    ENV.fetch('KEY')\n  end\nend\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        found("module Text\n  EXAMPLE = 'ENV = {}'\n  ENV['MODE']\nend\n"),
        ["3 env :ENV use"]
    );
}

#[test]
fn local_helpers_do_not_hide_explicit_runtime_calls() {
    assert_eq!(
        found("def puts(msg)\n  msg\nend\nputs('text')\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        found("module Settings\n  ENV = {}\n  def self.read\n    ::ENV.fetch('KEY')\n  end\nend\n"),
        ["4 env :ENV use"]
    );
}

#[test]
fn an_alias_of_the_global_environment_is_still_an_environment_read() {
    assert_eq!(
        found("module Example\n  SETTINGS = ::ENV\n  SETTINGS['PORT']\nend\n"),
        ["2 env :ENV use"]
    );
    assert_eq!(
        found("module Example\n  ENV = ::ENV\n  ENV['PORT']\nend\n"),
        ["2 env :ENV use", "3 env :ENV use"]
    );
    assert_eq!(
        found("module Example\n  ENV = choose_source()\n  ENV['PORT']\nend\n"),
        ["3 env :ENV use unsure"]
    );
}
