import AppKit
import DriftUI

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(TestWindows.prepareLaunch())
app.run()
