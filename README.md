# Drift

Drift is a native code editor with Git review, call tracing, and optional
[AI assistance](docs/chat.md). Its architecture checker flags changes that
bypass project rules, whether you work in the editor, a terminal, or CI.

**[Download the latest release](https://github.com/brettbergin/drift/releases/latest)** &middot; [All releases and notes](https://github.com/brettbergin/drift/releases) &middot; [Documentation](docs/README.md)

## Install

Pick your platform under **Assets** on the release page.

| Platform | Get started |
| --- | --- |
| macOS 14+, Apple silicon | Open the `.dmg` and drag Drift to Applications, or use [Homebrew](docs/editor.md#homebrew). |
| Linux, x86-64 or ARM64 | [Install with apt](docs/linux.md#install-with-apt) on Ubuntu 24.04+ or Debian 13+, or extract the Linux tarball. |
| Windows x64 preview | [Verify the checksum](docs/windows.md), then run the installer or extract the portable ZIP. Both are unsigned. |

Open a project folder. Find files with **Cmd+P** on Mac or **Ctrl+P** on
Linux and Windows. Add **Shift** to open the command palette.

## Ask about your code and review an edit

Open **Flow > Ask Drift** in a Git project and [choose a model](docs/chat.md#choosing-a-model).
Use **Ask** to trace a setting across files. Attach the file you want to
change with **+ Files**, switch to **Agent**, and describe the edit.
On macOS, click a file in [Activity](docs/chat.md#watching-an-edit-take-shape)
to see what the agent read or changed. If a check fails, click the error
location, [ask Agent for a fix](docs/chat.md#fixing-a-failed-check-on-macos) or rerun the check.
[Review the diff](docs/chat.md#reviewing-changes-on-macos) by file or hunk,
accept the edits you want, then click **Check** and **Apply**.

![Ask Drift finds the 20-product limit. The user inspects app.py, accepts the change to 50, rejects an unrelated edit and expands the check before applying.](docs/images/ask-drift.gif)

*The demo uses scripted replies in a sample project.*

## Review and commit changes

On macOS, open [Changes](docs/editor.md#review-and-commit-changes) with **Ctrl+Shift+G**.
Select a file to preview its diff. Press **Space** to stage it, **Tab** to
write a message, and **Return** to commit. Click the arrow beside the
confirmation to open [History](docs/editor.md#browse-git-history-on-macos).

![Drift previews a diff, stages one file, commits it and opens the commit in History](docs/images/git-changes.gif)

## Browse Git history

On macOS, choose **Git > Show History**. Use **Up** and **Down** to browse
commits. Press **Return** to move to the file list, then use the same
arrows to preview each diff. Press **Space** to expand a diff or click
the clock beside a file to follow its history.

![Drift steps through commits, shows the price sorting diff in app.py and shop/catalog.py, then traces the catalog back to its first commit](docs/images/git-history.gif)

## Explore a call path

Choose **Flow > Find Flows**, expand a result, and press **F9** to follow
each call. [Review the code](docs/flow.md) to see whether a request
parameter can reach the database query.

![Following a search parameter from a Flask request through the catalog to a SQL query](docs/images/demo.gif)

## Try the checker

The sample app must read configuration through `settings.read`. On macOS,
hover over the flagged `os.getenv` call to see the suggested fix. Save the
edit and choose **Check Again** from the header.

![Drift flags os.getenv in feature.py, suggests settings.read, and shows a passing check after the edit](docs/images/checker.gif)

Run `drift check --demo` with the desktop launcher or `drift-check --demo`
with the [standalone checker](docs/standalone.md). Both use a temporary project.
[Walk through the example](docs/demo/README.md#run-the-trial-by-hand) or [set up a project rule](docs/capabilities.md).

<a name="check-pull-requests"></a>
<details>
<summary>Check pull requests with GitHub Actions</summary>

Save this as `.github/workflows/architecture.yml`. Keep the full history
and [review permissions](docs/gate.md#in-ci) before requiring the check.

```yaml
name: Architecture
on: pull_request
permissions:
  contents: read
jobs:
  architecture:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0
      - uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
```

</details>

## License

Drift is [source-available](LICENSE) and free for personal and internal business use.

[Contribute](CONTRIBUTING.md) &middot; [Dependency notices](THIRD_PARTY_NOTICES.txt) &middot; [Language credits](packs/NOTICE.md) &middot; [Icon credits](icons/NOTICE.md)
