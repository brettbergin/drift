# Read, never run. Calls sent to nothing, which are Kernel's: this
# file and its class define none of these names.
class Deploy
  def run(host)
    puts "deploying to #{host}"
    system("ssh", host, "uptime")
    listing = `ls -la`
    revision = %x(git rev-parse HEAD)
    pid = spawn("sleep 1")
    sleep 0.5
    jitter = rand(10)
    warn "slow host"
    notes = open("notes.txt") { |file| file.read }
    [listing, revision, pid, jitter, notes]
  end
end

def report(message)
  $stderr.puts message
  STDOUT.write("ok\n")
  ran = Kernel.system("true")
  output, status = Open3.capture2("date")
  pipe = IO.popen(["ls"])
  child = Process.spawn("uptime")
  started = Time.now
  ticks = Process.clock_gettime(Process::CLOCK_MONOTONIC)
  p message
  exit 1 unless ran
  [output, status, pipe, child, started, ticks]
end
