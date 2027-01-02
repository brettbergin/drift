# Ask Drift

Open a Git checkout with at least one commit, then choose **Flow > Ask
Drift...** or click the chat button. If you just made the first commit,
choose **Refresh Git**. The sidebar has four modes on Mac and Linux.

| I want to | Choose | What changes |
| --- | --- | --- |
| Discuss code or policy | [Ask](#asking-a-question) | A saved conversation |
| Prepare a checklist offline | [Plan](#planning-locally) | A draft you can hand to Ask or Agent |
| Review replacements by hunk | [Edit](#editing-buffers) | Open buffers, after approval |
| Plan a fix and try one repair | [Agent with files](#agent-with-explicit-file-attachments) | The same buffer edits |
| Discover files or propose file operations | [Agent without attachments](#agent-in-a-workspace) | Approved changes on disk, with a local undo checkpoint |

Except for Plan, [choose a model](#choosing-a-model) first. Each **Send**
authorizes one request. Drift verifies the reviewed bytes, commit and
[access restrictions](agent.md#team-permissions-and-personal-profiles)
before dispatch. Providers cannot execute commands or waive a refusal.
Provider errors use fixed messages. Editing and the gate work without chat.

## Asking a question

On macOS the message box wraps text to the sidebar width and grows from
three lines to as many as ten, depending on the window height. Longer
drafts scroll inside the box so the send controls stay in view.

Press Return to send or Shift-Return for another line. Choose **Preview**
to pause before sending. Hosted requests with new
[project excerpts](#project-context) or inferred [project rules](#project-rules),
Plan handoffs, Edit and Agent always pause for approval.

Expand the model settings to see the source summary. On Windows,
look beneath the model controls or choose **Context** in a narrow dock.
Committed excerpts come from Git. Snapshots capture text from the
editor and may include unsaved work. A previous request describes
what was prepared at that time. Preview again to inspect a new draft.

Drift prepares the prompt in the background. Follow progress in
**Activity**. When approval is needed, check the destination and the
short summary of what will be shared. Choose **Send** to proceed or
**Stop** to revise the draft. **View request** opens the full prompt
locally, including instructions and context. Opening it shares nothing.
On macOS, choose **Hide request** to return to the conversation. Each
new request starts with the inspector closed.

Scroll up to read earlier messages and choose **Latest** to resume
following the reply. **Hide** or Escape in the composer returns focus
to the editor. Reopen the sidebar to continue. **Stop** interrupts the
reply and restores the draft. **Retry** reopens your last completed
question for editing. Neither can recall data already sent.

The request times out after two minutes without data or 30 minutes total.
Streamed reasoning resets the idle timer. Interrupted replies stay visible
but cannot be applied or used as follow-up context. Completed replies
render Markdown with inactive links. Drift highlights up to 24 blocks or
32 KiB per reply, inferring a missing language from the first excerpt,
attachment or active file. **Copy reply** copies the original Markdown.

### Project context

Ask "What does this repo do?" with no files attached. **Project context**
is on by default. Drift looks in the open folder at the latest commit for
a README, package manifests, entry points and paths related to your
question. For a longer file it can show an excerpt near a matching term.
The model gets up to six read-only excerpts (24 KiB total). Large requests
leave less room for automatic context. Use **+ Files** to include a
particular file in full.

In Ask, choose **View request** to review the excerpts before sharing
them with a hosted provider. Follow-ups can send directly while the
reviewed excerpts, commit, model and provider stay the same in this chat.
Local sends directly. Switch off **Project context** to leave out
automatic excerpts and reset follow-up memory.
This keeps explicit attachments and the project agent's normal discovery
workflow available.

Discovery skips ignored paths, symbolic links, hidden directories, common
build and dependency folders, credential filenames and binary files.
Always check the preview for sensitive content in ordinary files.
Selections, rules questions, history searches, approved plan handoffs and
file requests with committed source unchecked keep their narrower context.
Uncommitted edits require an explicit editor attachment.

In Edit and Agent, background excerpts never authorize a write. Only
selected targets or files the workspace agent explicitly reads and
reviews can be edited. Workspace discovery stays within **Scope**.

### Referencing code

| Control | What the provider receives | Limits |
| --- | --- | --- |
| **+ Selection** | Highlighted text, including unsaved edits. Each nonempty cursor selection becomes a separate snapshot. | Eight ranges, 64 KiB total |
| **+ Files** | Regular UTF-8 files from HEAD when **Include committed source** is checked (default in an empty picker). Uncheck to share only rules, example references and findings for those paths. | Eight files, 64 KiB each |

Use **+ Selection** across tabs to compare excerpts. Click a reference
to remove it. Reselect after edits or a completed reply. The source
checkbox never excludes selected text.

Use **Current file**, enter comma-separated project paths or pick from
**Suggest** matches against committed names. **View file** shows the local
snapshot regardless of sharing. Each follow-up resends the file list
with the same checkbox setting until you choose **Remove files** or
**New Chat**. If HEAD changes, send again. The whole request including
history and JSON must fit in 256 KiB.

If a file is missing from HEAD, Ask names it and keeps your draft.
On Mac, open that file, check **Include committed source** and choose
**Attach editor text**. This replaces the path with a snapshot of the
whole tab, including unsaved edits. It counts as one selection and
leaves other attachments in place. Preview the snapshot before sending.
To share only part of the file, remove the path and use **+ Selection**.

### Credential files

Drift filters attachment, selection and suggestion paths by name,
ignoring case. Excluded path components include the following.

- `.git`, `.drift`, `.ssh`, `.aws`, `.gnupg`, `.kube`, `kubeconfig`
- `.env`, `.envrc`, `.env.*`, `.env-*`, `*.env`, `.npmrc`, `.netrc`,
  `.pypirc`, `.git-credentials`, `auth.json` and `credentials`
- `id_rsa`, `id_dsa`, `id_ed25519`, `id_ecdsa` and files ending in
  `.pem`, `.key`, `.pfx`, `.p12`, `.jks`, `.keystore` or `.kdbx`
- `credentials`, `secrets`, `secret`, `service-account` or `service_account`
  with a JSON, YAML, YML, TOML, XML, INI or properties extension

Names cannot identify every secret. Check the content before sharing.

### Project Rules

Ask "Can you see my Drift rules?" or "What rules does Drift enforce?"
to include a read-only summary from the project root at the latest
commit. The **Project rules** label shows the number of rules. Local
sends directly. If Drift inferred the request from your wording and
you use a hosted provider, review the summary before sending it.

Start any Ask message with **@rules** to explicitly include that summary
and send in one step. For example, try "@rules Where can I open a
database?" Use **Preview**, then **View request** to check the text first.

Rule names, scopes, paths and restrictions can be sensitive. The summary
omits comments, custom messages, owner identities and exception records.
It excludes uncommitted changes and nested projects. It does not verify
signatures or whether commit checks are enabled. Ask reads a regular
policy file up to 256 KiB and allows up to 32 KiB of rule data.
Use **Manage Rules** to check the working folder. Rule questions and
answers stay out of automatic follow-ups. Include @rules again when
you want to continue discussing them.

Choose **Rules** to [scan and propose standards](rule-assistant.md)
without losing a chat draft. The local scan works offline. The model
can only recommend a numbered candidate after a separate preview.

## Chat history

**New Chat** cancels pending work and creates a local session. Once
creation succeeds it clears the draft, context, attachments and source
sharing, keeping the provider and model. Closing the window or switching
folders drops unsent drafts and approvals.

Open **History** to browse this checkout's sessions on this computer.
On Mac, switching chats with a draft prompts you to keep editing or
discard the unsent message and attachments.
Type part of a question or reply, or a session number like `#12`, and
press Return. Select a title to read the transcript. To continue with
recent context, choose the original provider, port and model before
opening the session. Attach files again if needed.

**Archive** moves a session to **Archived**. Archived chats are readable.
Use **Restore** to continue one. **Delete** appears only after seven full
days since archiving or last use, whichever is later. Opening the chat
or sending a search excerpt from it restarts the clock. Browsing the
list and previewing a request do not. Deletion requires confirmation.
Nothing expires automatically.

For a question about other chats, select **Share matching chats with next
Ask** in History. Ask a question with distinctive words or a session
number. Drift locally finds up to four matching turns from active and
archived chats in this checkout. Each excerpt contains up to 650
characters from each side. **View request** shows the exact matches. Send
shares them with the selected provider for that question. The model
cannot browse the database. Without that option, Ask only uses recent
context from the current session.

Completed Ask messages, model and provider identifiers and attachment
labels are saved in a local SQLite file under
`~/Library/Application Support/drift/chats` on Mac or
`$XDG_DATA_HOME/drift/chats` (default `~/.local/share/drift/chats`) on
Linux. The database has no application-level encryption. Session scope
uses the canonical checkout path. Moving the checkout starts a separate
history. The log omits credentials, raw attachments, request previews
and drafts. Anything included in the question or quoted in a reply
remains in the saved text. Deleting a session cannot remove quotations
from other chats, backups or copies retained by a provider.

### Conversation memory

Automatic follow-up context includes up to six completed plain Ask turns
(24 KiB combined) with the same project, provider, port and model.
New Chat starts with empty context. Changing provider, model, port or
project resets it. Project rules, file and history search turns,
selected code, plans,
edited proposals and incomplete replies never enter automatic context.
An otherwise plain Ask turn with automatic project excerpts can inform
follow-ups in the current chat. Saved project references are labels.
Reopening the conversation does not restore these turns into memory.
Choose **Preview**, then **View request** to see which turns are included.

## Planning locally

Select Plan and enter a goal. With Project context on, leave the paths
blank to have Drift suggest starting files. To set the scope yourself,
enter one to eight distinct tracked paths separated by commas.
Choose Plan to build a local checklist in path
order with verification commands. With committed source included, a goal
that says "from A to B" gets the lines that hold A. Otherwise the step
says that no lines were found. The effective committed rules and their
example paths are listed apart, as constraints that apply only if the
change touches what they name. Check the assumptions, add missing callers and
edit the steps in the transcript. Stop rejects the plan. Approve carries
the edited text into Ask with source sharing off. Review and Send still
require separate decisions. New Chat removes the plan.

Planning uses no provider, runs no proposed commands and cannot modify
the files. A changed HEAD, path list or policy ID requires a new review.
Working changes and unsaved buffers are outside this committed snapshot.

## Watching an edit take shape

On macOS, open **Activity** above the message box to follow the current
request. It opens automatically as Edit or Agent works. Scroll back to
inspect earlier steps, or collapse the list to keep just the current
step visible. The timer pauses for approvals. The list stays available
until you start another request or switch chats. It is kept in memory
and left out of saved chat history.

- Click **Read**, **Context** or **Selection** to see the file, excerpt
  or selection Drift used at that step. The preview stays the same if
  the file changes on disk. For a rules-only attachment it shows the
  rule evidence. **Search** reports files scanned and matches.
- Click a draft to inspect the current excerpt. During review, clicking
  a proposed file takes you to its diff without changing your decisions.
  After **Check**, the diff shows just the hunks you kept. A file you
  excluded entirely keeps its original proposal marked **Excluded**.
  Earlier proposals open read-only.
- Expand **Drift rules** to see the checked paths, findings and any
  approved alternatives. For a project command, expand its row to see
  the approval and run status. After it finishes, you can inspect the
  captured output (up to the last 8 KiB each of stdout and stderr),
  **Copy Output** or use the diagonal arrows to read it in the editor.
  You can revisit an earlier failure while reviewing a revision.

With the activity list focused, use Up and Down to select a step.
Return or Space opens a file or toggles a check. Right enters expanded
output. Escape closes a snapshot or returns from the output to the list.
Inspecting a step never approves or reruns it.

In Edit and Agent the center editor follows the file and lines being
worked on. A minus marks old lines, a plus marks incoming lines and
the highlight follows the current line. These are provisional excerpts
from the provider's response. A model that returns a single batch can
show a whole change at once. Read the complete proposal before applying.
Scroll to inspect a region. Hide returns to the underlying document
without cancelling the task. Stop discards a pending proposal.

## Fixing a failed check on macOS

1. In **Activity**, click an underlined location such as `src/cart.py:42`.
   The editor highlights the line in a read-only excerpt from the checked
   proposal or commit. This works even for a new file you have yet to apply.
   Escape returns to the list. Unrecognized locations, paths outside the
   task and unavailable lines stay plain text.
2. To retry the same accepted changes, click **Rerun**. This repeats the
   checks locally without contacting the model. Drift rules run first.
   Each project command needs a fresh approval, such as **Run make test**.
3. To change the proposal, choose **Fix with Agent** instead. For workspace
   tasks, **View request** shows the pending revision. Fix sends it,
   including the accepted proposal, findings and command output, to the
   selected provider. In Edit and Agent with attachments, Fix prepares a
   preview. Review it and choose **Send** to share it.
4. Review the new diff. Accept the files or hunks you want, then click
   **Rerun** in Activity. You still decide whether to **Apply** to tabs or
   **Apply to Disk** after all checks pass.

Only the current attempt offers actions. Previous failures remain available
for inspection. Collapse Activity to use the chat controls instead. **Stop**
discards the pending proposal.

## Reviewing changes on macOS

When Edit or Agent finishes a proposal, the chat sidebar lists the files
and the editor shows the selected diff. Green lines are additions and red
lines are removals. Nothing starts accepted.

* Click a change (a hunk) and choose **Accept** or **Reject**. Use the
  arrows above the diff to move between changes.
* Use **Accept File** or **Reject File** to decide on the entire file.
  For multiple files, **Accept All** and **Reject All** set every choice.
  You can change individual decisions before checking.
* With the file list focused, use Up and Down to select a file and Right
  to enter its diff. Up and Down then select a hunk. Space toggles the
  selected file or hunk. Escape in the diff returns to the list.

Choose **Check** to lock in the accepted changes. Pending and rejected
changes drop out of the preview and the check. **Stop** discards the
proposal. A revised proposal starts with fresh decisions. After checks
pass, **Apply** changes open tabs and **Apply to Disk** writes a workspace
task. Neither stages anything.

## Editing buffers

Open the files in the editor first. Choose Edit, select up to eight
tracked paths and enable Include committed source. Edits require
clean UTF-8 files with LF endings that match HEAD. Save or set aside
unrelated work yourself. Links, ambiguous matches, overlapping changes,
missing files and stale documents stop the batch. Unsupported encodings
stay untouched. Drift never converts a file for chat.

Review and Send request exact text replacements. Only a completed
response can reach review. On macOS, use the [visual review](#reviewing-changes-on-macos).
In the text interface, enter the IDs shown in the transcript. For example,
`1 3 F2` includes hunks 1 and 3 and every hunk of file F2. An empty
selection accepts nothing. Check runs the local gate on the selected
changes together over HEAD.
Review remaining findings before choosing Apply. The helper rechecks
the edit permission and disk contents. The editor independently checks
all document IDs, revisions, file identities and contents before any
mutation. A failure leaves every buffer alone.

The result lists the changed buffers. Use Undo once in each edited
tab to revert. Disk writes remain ordinary manual saves. Check your
whole working diff and run the staged check before committing. Other
working changes were outside the simulated gate run.

## Agent with explicit file attachments

Start Agent with explicit files or approve a Plan and switch from Ask
to Agent. Review the plan and follow the [Edit workflow](#editing-buffers).
These tasks cannot run commands, stage files, save or grant exceptions.

An unsuccessful gate run with blocking findings can prepare one repair
preview. On macOS, [Activity](#fixing-a-failed-check-on-macos) offers
this option in Edit as well. Inspect the proposed context carefully.
It includes the selected edits and diagnostic references, which can
name other paths. Send requires a new decision. If the revision fails,
you can still retry the checks on macOS. Repeated output, stale data or
an interrupted reply ends the task unresolved.
Review the partial transcript before closing. Stop discards pending
approval and cancels provider streaming. An already running check can
finish in private storage. A fresh Preview starts a separate task.

## Agent in a workspace

Choose **Agent** without attachments or a Plan handoff. Describe the
task and select **Review request** to prepare it locally. [Attached
files and plans](#agent-with-explicit-file-attachments) use open buffers.

Expand **File changes** or **Checks** to review the options. Only one
section opens at a time. Escape closes it first. Collapsed rows summarize
the choices. Options lock during a task. **New Chat** resets them.

A blank scope limits discovery and file operations to the open folder.
Enter a file or directory relative to the open folder to narrow it, or
enter `/` to include the entire checkout. The review shows checkout-relative
paths. Current File and Matches use the open folder as their starting point.
Undo Task and History belong to the checkout, even in a subfolder. The project
rule summary, verification and diagnostic references can span the project.

When the task starts, the goal stays in the conversation. Stopping
or failing can restore the draft. On macOS, Activity shows the current
step and pauses its timer while waiting for your decision.

The first request can include read-only project excerpts when Project
context is on. The model must still request a full read before editing
an existing file. Agent can look for literal text before requesting source. Search reads
up to the first 64 listed committed files locally, each up to 64 KiB.
Choose **View request** at the next approval to check coverage and up to
eight matching paths with the first matching line number in each. Narrow Scope if the search is partial.
Sharing the source of a match requires a separate approval.

The live preview numbers operations in response order and follows their
source lines. Each says it is a proposal: the open tabs and the project
tree stay as they are until it is applied. On macOS, use the
[visual review](#reviewing-changes-on-macos) to choose edits by hunk.
Decide on creations, deletions and moves as whole files. A move includes
both paths. Counts include changes to a final newline.
Only **Apply to Disk** writes the checked changes. The saved
summary keeps the file list and counts. If a revision repeats failed
file contents, Drift stops and shows the earlier findings.

### File changes

* **Read only** lets the model request committed files and explain a
  plan. There are no changes to check, so project commands and revisions
  are unavailable. Switching back to editing restores those choices.
* **Create & edit** (default) also permits proposals for new files, the
  folders they need and exact text replacements in existing files.
* **Create, edit, move & delete** also permits moves, renames and
  deletions within scope. Review shows both paths of each proposed move.

Review the file list, rule sharing and any requested contents before
each **Send**. **View request** shows the full request. Drift uses regular
UTF-8 files from the latest commit. It skips hidden paths, links,
ignored files and common credential names. Other files or command
output can still contain sensitive data. Team and personal restrictions
apply even when the task allows more.

### Checks

The **Drift rules** check must pass before applying changes. It tests
the changes you accepted against the latest commit, excluding other local edits
and unsaved buffers. Policy may require approval for **Check**.

**After Drift passes** defaults to **No command**. Choose build, test or
lint from the root Makefile to require an additional check. Approve each
run separately. For example, **Run make test** runs `make -f Makefile test`
in a temporary copy of the commit with the checked changes.

This runs project code with your permissions, including access to your
computer and network.
Only run trusted projects and review changes to scripts and Makefiles.
The copy excludes links and submodules. Recipes have a clean environment
and a two-minute limit. Drift retains up to 8 KiB each of stdout and
stderr for review.

**Offer revisions if checks fail** is on by default. If Drift or the
selected command reports a failure, review the findings, previous
proposal and any command output in **View request**. **Send for revision**
shares that request with the model. Each replacement must pass the
checks again, including a fresh approval for any project command.
Drift allows up to two revised proposals within the six-request task
limit. Turn the option off to disable model revisions. On macOS, you
can still **Rerun** the accepted changes or choose **Stop**. Permission
denials, stale files and command timeouts stop the task.

### Applying and undoing a workspace task

After all selected checks pass, review the results and complete diff.
Choose **Apply to Disk** to write the proposal or **Stop** to discard it.
Existing targets must match what Drift read. Save or set aside local
edits first. The changes stay unstaged. Check your full working tree
separately, including unrelated local changes.

**Undo Task** shows the last workspace change for this checkout.
Confirm **Restore** to reverse it. Drift refuses if the commit or
affected files changed. The next successful workspace write replaces
the checkpoint, kept locally under `~/.config/drift/task-undo` or the
corresponding XDG config folder. It contains the original and proposed
file contents. Undo covers the approved file operations only. It cannot
reverse side effects of a Makefile recipe.

A task allows six provider requests, up to eight source files of
64 KiB each, a 256 KiB request and eight operations, one per path.
Discovery lists up to 1,000 names within 32 KiB. Narrow the scope for
large repositories. The checker accepts a snapshot up to 50,000 entries
and 128 MiB. Use ordinary editor tools for nested policy roots.

## Choosing a model

Open **Settings > AI** (Command-comma on Mac or Ctrl-comma on Linux).
Choose GitHub Copilot, Anthropic, OpenAI or Local. For Local, set the
server port. Click **Apply**. Drift remembers these preferences across
windows and restarts. Keep API keys in the system credential store.

In Ask Drift, click **Load Models** and choose a model from the list.
**Refresh** repeats the lookup and keeps your choice if still available.
If a refresh fails, you keep your model and conversation context.
A successful refresh removes models the provider no longer offers.
Each window has its own model list. Click the compact chat header to
show the model and mode pickers again. Click the provider name to open
**Settings > AI** directly. Plan works without loading models.

Applying a new provider or changing the active Local port cancels
pending requests and clears drafts, attachments, approvals and model
selections in every open chat. Saved conversations remain in History.
Changing the port while using a hosted provider leaves its chats alone.

Load Models authorizes a single lookup under the same project and
personal access rules as chat. Opening the sidebar and switching
providers do not contact a service. The lookup sends no prompt,
paths, source or transcript. It cannot authorize a chat request.

See [Local](#local-models), [Copilot](#github-copilot) or
[Anthropic and OpenAI](#personal-api-credentials) for setup. A sandboxed
installation may lack access to the credential store, SDK or curl.
Drift never falls back to another provider.

If the list is empty, check sign-in, key permissions or the local server
and try again. Catalogs may include models for other tasks. Drift filters
known incompatible IDs, but a listed model can still reject a chat
request. Select another model and preview again.

## Local models

Start a trusted server with a downloaded chat model, bound only to
`127.0.0.1`. Use port 1234 for
[LM Studio](https://lmstudio.ai/docs/developer/openai-compat/chat-completions)
or 11434 for [Ollama](https://docs.ollama.com/api/openai-compatibility).
Set that port in **Settings > AI**. To compare the model list, substitute
your port below.

```sh
curl -q --noproxy '*' http://127.0.0.1:1234/v1/models
```

Drift uses `http://127.0.0.1:<port>/v1/models` for the list and
`/v1/chat/completions` for approved chat requests on the same server.
It ignores proxy settings, refuses redirects, sends no
credentials and never falls back to a hosted provider. Switching providers
preserves the local port. Local still requires permission to share context with
another process. Plan works without a server.

Use a trusted server and a model you know runs locally. The server can
log or forward requests. For example, [Ollama cloud models](https://docs.ollama.com/cloud)
can use a remote service. Drift rejects explicit `:cloud` and `-cloud`
model markers but cannot verify what a server does with an alias.

Compatible servers must accept unauthenticated streaming Chat
Completions and end the answer with a normal stop and `[DONE]`. Only answer text reaches
the edit parser. Separate reasoning fields are ignored.
Edit and Agent require a model that follows the
requested JSON format. Partial responses cannot produce applicable edits.

## GitHub Copilot

Drift includes the [native Copilot SDK runtime](https://github.com/microsoft/copilot-sdk/blob/main/docs/setup/bundled-cli.md).
No separate Node.js, SDK or CLI installation is needed.

1. On macOS, open **Settings > AI > GitHub Copilot**. On Linux or
   Windows, choose GitHub Copilot in the assistant and open its model
   controls. If you are already signed in, try **Load Models** first.
2. Choose **Sign in with GitHub**. Approve access in your default
   browser using a GitHub.com account with Copilot access. Return to
   Drift and leave the pane open until it finishes. To stop, use
   **Cancel** on macOS or **Stop** in the assistant.
3. Select GitHub Copilot as your provider and apply any settings changes.
   Choose **Load Models** if needed, then pick an available model.

On macOS, **Check Setup** checks the saved identity. **Set Up Copilot**
after a failed model lookup keeps the draft and retries loading models
after sign-in. If GitHub denies access, check your organization's Copilot
policy. If the browser cannot return to Drift, allow the local callback
on 127.0.0.1. If credential storage is locked, unlock your system keychain
or keyring and try again.

The [SDK](https://github.com/microsoft/copilot-sdk/blob/main/docs/auth/authenticate.md)
opens a temporary loopback listener and handles the authorization code
and credential storage. Drift refuses plaintext fallback. The only account
selection Drift saves is the SDK's opaque account ID in
`~/.local/share/drift/copilot-account`. Signing in again switches the
selection for future requests. Existing Copilot credentials can still
work before you select a different account. You can revoke access in
[GitHub settings](https://github.com/settings/applications).

The helper runs the bundled SDK over private pipes in a fresh directory
outside the project. It disables configuration discovery, repository
hooks, extensions and tools. Model lookup uses the selected account and
skips disabled models. Only a separately approved request sends a prompt.
Stopping a stream cannot retract text already delivered.

## Personal API credentials

Anthropic and OpenAI require developer API keys. Direct Claude or
ChatGPT subscription sign-in is unsupported. Keep keys out of prompts,
repositories and command arguments.

- **Mac** - In **Settings > AI**, enter the key and choose **Save to
  Keychain**. The signed helper uses the Security framework and service
  `io.github.brettbergin.drift.chat.api` with account `anthropic` or
  `openai`. If no new item exists, it can still read the legacy service
  `io.github.brettbergin.drift.chat`. Remove that item after migration,
  especially if you previously granted permanent command-line access.
- **Linux** - Unlock the Secret Service keyring and run the matching
  command. Enter the key at the prompt.

```sh
secret-tool store --label="Drift Anthropic" application drift provider anthropic
secret-tool store --label="Drift OpenAI" application drift provider openai
```

To remove access, delete the item in Keychain Access or run
`secret-tool clear application drift provider anthropic` (substitute
`openai` for OpenAI). Revoke the key at the provider to invalidate
other copies. Each send retrieves credentials anew. The system curl
receives the headers and body through a pipe, ignores local curl
configuration and refuses redirects. There is no plaintext fallback.

### Anthropic

The Anthropic adapter sends user-confirmed context to
[Messages](https://platform.claude.com/docs/en/api/messages/create)
using a personal developer API key and an account model ID.
[Streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
provides text and token counts. Only normal end-of-turn and stop
sequences complete an answer. When Anthropic reaches its output limit,
Ask labels partial text in the conversation and leaves it out of
automatic follow-up context, including after reopening a chat. To
continue, paste the last few lines into the next message and choose
**Preview**, then **View request** to see exactly what will be sent.
A refusal is reported separately.

### OpenAI

The OpenAI client uses the [Responses API](https://developers.openai.com/api/reference/resources/responses/methods/create)
with a personal API key and an account model ID. It sends the approved
prompt with `store` set to false and an empty tool list. Streamed text
is provisional until [response completion](https://developers.openai.com/api/docs/guides/streaming-responses).
The adapter reports token counts when provided. It stops on an incomplete
response or a tool request. A failed stream does not retry automatically.

## Compatibility and verification

### Offline coverage

Run from the checkout after building the grammars. The shared matrix
uses scripted providers to test consent for each mode and service.
The transport tests replay synthetic SDK and HTTP stream events.
On Unix, the two-file helper test uses a temporary Python SDK fixture.
It exercises rejection, a gate refusal, repair, cancellation, a
permission failure, interruption and a file conflict.

```sh
make grammars
cargo test --manifest-path engine/Cargo.toml -p drift-chat
cargo test --manifest-path engine/Cargo.toml -p drift-kernel --test engine reviewed_batch
```

On macOS run make check for the AppKit suite. In a disposable Linux
development container with a fresh home and no user settings, run

```sh
dbus-run-session -- xvfb-run -a cargo test --manifest-path linux/Cargo.toml -p drift-gtk chat_provider_matrix -- --ignored
```

Both UI matrices exercise the actual controls and scripted messages
for provider changes across four modes. They do not authenticate.

The workspace tests cover the option summaries, read-only behavior,
reset and approval labels. The helper tests use a local fixture to
check the revision limit, repeated approvals, apply and undo.

To check keyboard and screen reader access, open Agent with no files
attached at the narrowest pane width. Tab to each row and check that
its name, value and expanded state are announced. Open it with Space.
Choose a command, then select **Read only**. Check that the disabled
**Checks** row explains why. Switch back to editing and confirm the
command is still selected. Escape should return focus to the row.

### Optional live verification

On each platform, use a disposable Git repository with two small
committed Python files and a logging rule as in the [MCP example](agent.md#reading-the-same-evidence-over-mcp). Open
both files. Use only artificial examples. Repeat with each provider
after the account owner opts into possible usage charges.

1. Select the service and an available model. Check the exact Ask
   preview, send one question and interrupt a second. Change providers
   and confirm that no paths or prompt remain.
2. Disconnect the network. Prepare and amend a two-file Plan. Approve
   and verify that another preview is required. Cancel it.
3. Reconnect. Request distinct simple assignments in Edit. Check one
   hunk, apply and undo in the tab. Confirm the disk is unchanged.
4. Request an unauthorized print call in Agent. Check the proposed
   change. If it violates the rule, decline the repair and check that
   no buffers changed. Record refusals or invalid responses as such.
5. Remove access as described above. Confirm Send fails, New Chat resets
   the panel and ordinary editing and local checks still work.

Record platform, version, service, model, mode and outcome separately.
Do not include account details, keys or transcripts.
