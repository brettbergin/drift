import AppKit
import DriftCore

extension Notification.Name {
    static let copilotSignedIn = Notification.Name("DriftCopilotSignedIn")
}

extension SettingsWindowController {
    /// Merely opening Settings never launches the SDK or contacts GitHub.
    func copilotSetup() -> NSView {
        let status = note("Sign in through your browser with a GitHub account that has Copilot access. Your credentials stay in Keychain.")
        status.isSelectable = true
        register(status, as: "ai.copilot.status")

        let login = button("Sign in with GitHub", named: "ai.copilot.login") { [weak self] in
            self?.runCopilot(status, login: true)
        }
        login.toolTip = "Open GitHub in your default browser to sign in or switch accounts."
        let check = button("Check Setup", named: "ai.copilot.check") { [weak self] in
            self?.runCopilot(status, login: false)
        }
        check.toolTip = "Check your saved sign-in. This may contact GitHub. No files or prompts are sent."

        let stack = NSStackView(views: [heading("GitHub Copilot"), status, row([login, check])])
        register(stack, as: "ai.copilot")
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        status.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        return stack
    }

    private func runCopilot(_ status: NSTextField, login: Bool) {
        if copilotCheck != nil {
            cancelCopilotCheck()
            status.stringValue = "Copilot setup cancelled."
            return
        }
        let run = ChatExchange()
        setCopilotCheck(run)
        status.stringValue = login ? "Opening GitHub…" : "Checking your GitHub sign-in…"
        let request = [login ? "copilot_login" : "copilot_setup": true]
        var opened = false
        do {
            try run.start(helper: copilotHelper, root: "/", draft: request) { [weak self, weak run] reply in
                guard let self, let run, self.copilotCheck === run else { return }
                if let text = reply["copilot_url"] as? String {
                    guard login, !opened, text.hasPrefix("https://github.com/login/oauth/authorize?"),
                          let url = URL(string: text), self.openCopilotURL(url) else {
                        self.cancelCopilotCheck()
                        status.stringValue = "Couldn’t open GitHub. Check your default browser and try again."
                        return
                    }
                    opened = true
                    status.stringValue = "Finish signing in on GitHub. Drift will update automatically when you approve access."
                    return
                }
                self.setCopilotCheck(nil)
                guard reply["signed_in"] as? Bool == true else {
                    status.stringValue = reply["error"] as? String ?? "Couldn’t verify your sign-in. Try again."
                    return
                }
                let name = reply["login"] as? String ?? ""
                let identity = name.isEmpty ? "Signed in." : "Signed in as \(name)."
                status.stringValue = "\(identity) Choose GitHub Copilot as your provider and use Load Models in Ask Drift."
                if login { NotificationCenter.default.post(name: .copilotSignedIn, object: nil) }
            }
        } catch {
            setCopilotCheck(nil)
            status.stringValue = "Couldn’t start Drift’s chat helper. Reinstall Drift and try again."
        }
    }

    func cancelCopilotCheck() {
        guard let run = copilotCheck else { return }
        run.stop()
        setCopilotCheck(nil)
    }

    private func setCopilotCheck(_ run: ChatExchange?) {
        copilotCheck = run
        (control("ai.copilot.check") as? NSButton)?.title = run == nil ? "Check Setup" : "Cancel"
        (control("ai.copilot.login") as? NSButton)?.isEnabled = run == nil
    }
}
