# Read, never run. Files and folders, read and written.
require "fileutils"
require "tempfile"
require "pathname"
require "logger"
require "pstore"

text = File.read("notes.txt")
File.write("copy.txt", text)
File.open("notes.txt") { |file| file.gets }
there = File.exist?("copy.txt")
File.delete("copy.txt")
sources = Dir.glob("*.rb")
Dir.mkdir("out")
FileUtils.mkdir_p("out/deep")
FileUtils.rm_rf("out")
Tempfile.create("scratch") { |file| file.path }
again = IO.read("notes.txt")
joined = File.join("out", "deep")
name = File.basename(joined)
body = Pathname.new("notes.txt").read
logger = Logger.new($stdout)
store = PStore.new("state.pstore")
File.open("out.log", "w") { |file| file.write("x") }
File.open("notes.txt", "rb") { |file| file.read }
mode = ARGV[0]
File.open("out.log", mode) { |file| file.read }
log = File.new("out.log", mode: "a")
