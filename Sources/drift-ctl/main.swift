// drift-ctl: runs one command in a running drift and prints its
// answer. `drift ctl <command>` runs this; it sits in the app at
// Contents/Helpers. What it does, and its exit statuses, are
// ControlCommandLine's, in DriftCore, where they are tested.

import DriftCore
import Foundation

let outcome = ControlCommandLine.run(Array(CommandLine.arguments.dropFirst()))
FileHandle.standardOutput.write(Data(outcome.output.utf8))
FileHandle.standardError.write(Data(outcome.complaint.utf8))
exit(outcome.status)
