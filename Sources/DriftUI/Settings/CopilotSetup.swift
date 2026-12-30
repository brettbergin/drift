import AppKit
import DriftCore

extension SettingsWindowController {
    /// Installation and login stay with npm and GitHub's interactive CLI.
    /// Opening Settings never starts either one or contacts a provider.
    func copilotSetup() -> NSView {
        let status = note("Check Setup may contact GitHub to verify sign-in. No code or prompts are sent.")
        status.isSelectable = true
        register(status, as: "ai.copilot.status")

        let node = button("Get Node.js", named: "ai.copilot.node") {
            NSWorkspace.shared.open(URL(string: "https://nodejs.org/en/download")!)
        }
        let cli = button("Get CLI", named: "ai.copilot.cli") {
            NSWorkspace.shared.open(URL(string: "https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli")!)
        }
        cli.setAccessibilityLabel("Get GitHub Copilot CLI")
        let command = #"npm install --prefix "$HOME/.local/share/drift/copilot" --save-exact @github/copilot-sdk@1.0.34"#
        let copy = button("Copy SDK Command", named: "ai.copilot.sdk") {
            NSPasteboard.general.clearContents()
            status.stringValue = NSPasteboard.general.setString(command, forType: .string)
                ? "Command copied. Paste it in Terminal and press Return to install the SDK."
                : "Couldn’t copy. Run the following command in Terminal.\n" + command
        }
        copy.toolTip = command
        let login = button("Sign In via Terminal…", named: "ai.copilot.login") {
            Self.openCopilotLogin(status)
        }
        login.toolTip = "Run copilot login in Terminal and follow GitHub’s prompts."
        let check = button("Check Setup", named: "ai.copilot.check") { [weak self] in
            self?.checkCopilot(status)
        }
        check.toolTip = "Verify Node.js, Drift’s SDK and your sign-in. This may contact GitHub. No prompts or files are sent."

        let steps = NSGridView(views: [
            [note("1. Install Node.js 22.12+ and GitHub Copilot CLI."), row([node, cli])],
            [note("2. Run the SDK 1.0.34 install command in Terminal."), copy],
            [note("3. Sign in with GitHub, then choose Check Setup."), login],
        ])
        steps.column(at: 1).xPlacement = .trailing
        steps.columnSpacing = 12
        steps.rowSpacing = 6
        steps.yPlacement = .center
        let title = row([heading("GitHub Copilot"), NSView(), check])
        let stack = NSStackView(views: [title, status, steps])
        register(stack, as: "ai.copilot")
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        for child in stack.arrangedSubviews {
            child.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        return stack
    }

    private static func openCopilotLogin(_ status: NSTextField) {
        let fallback = "Couldn’t open Terminal. Run copilot login in Terminal, then choose Check Setup."
        guard let script = Bundle.main.url(forResource: "copilot-login", withExtension: "command") else {
            status.stringValue = fallback
            return
        }
        status.stringValue = "Finish signing in through Terminal, then return here and choose Check Setup."
        let terminal = URL(fileURLWithPath: "/System/Applications/Utilities/Terminal.app")
        NSWorkspace.shared.open([script], withApplicationAt: terminal, configuration: .init()) { _, error in
            if error != nil {
                Task { @MainActor in status.stringValue = fallback }
            }
        }
    }

    private func checkCopilot(_ status: NSTextField) {
        if copilotCheck != nil {
            cancelCopilotCheck()
            status.stringValue = "Setup check cancelled."
            return
        }
        let run = ChatExchange()
        setCopilotCheck(run)
        status.stringValue = "Checking Node.js, the Copilot SDK and your GitHub sign-in…"
        do {
            try run.start(helper: copilotHelper, root: "/", draft: ["copilot_setup": true]) { [weak self, weak run] reply in
                guard let self, let run, self.copilotCheck === run else { return }
                self.setCopilotCheck(nil)
                status.stringValue = reply["signed_in"] as? Bool == true
                    ? "Signed in. Choose GitHub Copilot as your provider, apply any changes, then click Load Models in Ask Drift."
                    : reply["error"] as? String ?? "Couldn’t verify your sign-in. Try again."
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
        for name in ["ai.copilot.sdk", "ai.copilot.login"] {
            (control(name) as? NSButton)?.isEnabled = run == nil
        }
    }
}
