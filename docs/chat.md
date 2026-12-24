# Optional chat client

The desktop client uses the separate `drift-chat` crate. The editor
kernel and local gate do not depend on it. An unavailable provider
cannot prevent editing, policy lookup or a commit check.

Send authorizes a single request to the selected provider and model.
In Ask, click **Send** or press Return to send the question and any
attached files or selected text immediately. **Preview** is optional
except for inferred project rule requests to hosted models (see below).
It shows the exact payload and waits for Send. Plan handoffs, Edit
and Agent still require a separate review before Send. The helper
binds consent to the exact bytes, checks the current commit and
enforces team and personal access permissions before dispatch.

The transport advertises models and support for streaming, usage and
tool proposals. It emits text deltas, optional token counts and a
terminal event. The host reports success only on normal completion.
Drift waits up to two minutes for response data. Each streamed data event
renews that timer, including reasoning deltas. A single request can run for
up to 30 minutes. Stop cancels a pending reply. Incomplete replies cannot
be applied as edits.

Ask shows the question immediately and the Drift heading with the
first nonblank text. If the provider returns no answer, stops or
disconnects, the question returns to the composer. Partial replies
remain visible but are not added to conversation history. Scroll up to
read earlier messages while a reply arrives. Choose **Latest** or scroll
back to the end to follow the reply again. No transport
executes a tool. Only Agent mode can surface structured proposals to
the host for a new permission decision.

Provider credentials belong to the transport. No credential field is
accepted in the request. Provider errors use fixed messages. Completed Ask
messages are saved in [local history](#chat-history). Avoid putting
secrets in prompts and excerpts. File-name exclusions cannot detect
arbitrary secrets in source text.

## Project Rules

Ask "Can you see my Drift rules?" or "What rules does Drift enforce?"
to include a read-only summary from the project root at the latest
commit. The **Project rules** label shows the number of rules. Local
sends directly. If Drift inferred the request from your wording and
you use a hosted provider, review the summary before sending it.

Start any Ask message with **@rules** to explicitly include that summary
and send in one step. For example, try "@rules Where can I open a
database?" Use Preview to inspect the request first if you prefer.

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
providers do not contact a service. The lookup sends no prompt, file
paths, source or transcript. It cannot approve a chat request.

- GitHub Copilot uses the signed-in [SDK model list](https://docs.github.com/en/copilot/how-tos/copilot-sdk/troubleshooting/compatibility)
  and skips models disabled by policy.
- [Anthropic](https://platform.claude.com/docs/en/api/models/list)
  and [OpenAI](https://developers.openai.com/api/reference/resources/models/methods/list)
  use their model APIs and your existing key in the OS credential store.
- [LM Studio](https://lmstudio.ai/docs/developer/openai-compat/models)
  and [Ollama](https://docs.ollama.com/api/openai-compatibility)
  use the local server's model list on the selected port.

If the list is empty, check sign-in, key permissions or the local server
and try again. Catalogs may include models for other tasks. Drift filters
known incompatible IDs, but a listed model can still reject a chat
request. Select another model and preview again.

## Local models

Choose **Local** in Settings > AI on Mac or Linux to use a model running
on the same computer. A Mac Studio can run Qwen through
[LM Studio](https://lmstudio.ai/docs/developer/openai-compat/chat-completions).
Drift needs no account, API key or model download for this provider.

1. Load a downloaded chat model in LM Studio. Start its local server on
   127.0.0.1, port 1234. Leave network sharing off. With an existing
   [Ollama](https://docs.ollama.com/api/openai-compatibility) installation,
   use a locally installed model and port 11434 instead.
2. Choose Local in Settings > AI, enter the port and click Apply.
   Open a Git repository with a commit. In Ask Drift click Load Models
   and choose your model. To compare
   the server's list in a terminal, use the command below with your port.
3. For a first test, leave paths empty and source unchecked. Ask for
   the word "ready". Choose Preview, check the address, model and empty
   context, then Send. Stop cancels an active reply. If the model is
   slow to load, load it first and retry with a shorter prompt.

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

The optional adapter uses the [official Node SDK](https://www.npmjs.com/package/@github/copilot-sdk/v/1.0.34)
and [signed-in user authentication](https://docs.github.com/en/copilot/how-tos/copilot-sdk/auth/authenticate).
Check the [Copilot CLI prerequisites](https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli)
for macOS or Linux. The CLI needs an eligible Copilot account with
access enabled. Organization restrictions and model availability apply.
Drift doesn't exchange or extract a GitHub token.

Install Node 22.12+ in a system executable directory. Install this
specific SDK outside the checkout. Set up Copilot CLI using its own
sign-in flow and an OS credential store. Decline any plaintext fallback.

```sh
npm install --prefix "$HOME/.local/share/drift/copilot" --save-exact @github/copilot-sdk@1.0.34
copilot auth login
```

After confirmation the adapter checks the login and compares the
selected model ID with the account's model list before sending. It
requests [streamed text](https://docs.github.com/en/copilot/how-tos/copilot-sdk/features/streaming-events)
and optional usage. A private working directory, disabled configuration
discovery, an empty tool list and a rejecting permission handler keep
the SDK out of the checkout. No MCP tools or automatic edits are
offered. Stop terminates the local adapter. This cannot retract a
prompt already delivered. Use `copilot auth logout` to revoke local
access. Provider-side retention and billing follow GitHub's terms.

For an offline test run `node engine/crates/drift-chat/tests/copilot.mjs`.
It creates a fake SDK in a temporary home. A live smoke test is optional
and can count toward usage. With consent, choose an entitled model in
a disposable repository and ask for the word "ready" with no files
selected. Check stop and sign-out before attaching real work.

## Credential files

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

## Personal API credentials

The Anthropic adapter sends user-confirmed context to
[Messages](https://platform.claude.com/docs/en/api/messages/create)
using a personal developer API key and an account model ID.
[Streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
provides text and token counts. Only normal end-of-turn and stop
sequences complete an answer. When Anthropic reaches its output limit,
Ask labels partial text in the conversation and leaves it out of
automatic follow-up context, including after reopening a chat. To
continue, paste the last few lines into the next message and choose
Preview to see exactly what will be sent. A refusal is reported separately. Incomplete edits cannot be
applied. No provider tools are enabled.

On macOS enter a key in Settings > AI and choose Save to Keychain.
The signed chat helper uses the Security framework to read and write
`io.github.brettbergin.drift.chat.api` for `anthropic` or `openai`.
Remove the old item after migrating, especially if you previously
allowed the security command permanent access. Drift can still read
a legacy key when no new item exists, using the original service
`io.github.brettbergin.drift.chat` and the corresponding provider account. macOS may prompt for access
to a legacy item. On Linux,
use the unlocked Secret Service keyring. The command prompts for the
key. Do not put it on the command line.

```sh
secret-tool store --label="Drift Anthropic" application drift provider anthropic
```

Delete that item in Keychain Access or use
`secret-tool clear application drift provider anthropic` on Linux.
Revoke the key at the provider to invalidate other copies. The adapter
looks up credentials anew for every send. It requires the system curl
and, on Linux, secret-tool. Missing access is reported without a
plaintext fallback. Curl receives headers and the body through a pipe,
ignores local curl configuration and does not follow redirects.

For an optional billable check, first review a prompt with no attached
files in a throwaway repository. Only after opting in, ask for a short
reply. Stop a second reply and verify that removing the test key
prevents another send. Do not use private repository data for this test.

## OpenAI

The OpenAI client uses the [Responses API](https://developers.openai.com/api/reference/resources/responses/methods/create)
with a personal API key and an account model ID. It sends the approved
prompt with `store` set to false and an empty tool list. Streamed text
is provisional until [response completion](https://developers.openai.com/api/docs/guides/streaming-responses).
The adapter reports token counts when provided. It stops on an incomplete
response or a tool request. A failed stream does not retry automatically.

Use the same macOS keychain service with account `openai`. On Linux
use `secret-tool store --label="Drift OpenAI" application drift provider openai`.
Remove the keychain item or run
`secret-tool clear application drift provider openai` and revoke the API
key at the provider. The optional smoke procedure above applies here too.

## Asking a question

Open a Git repository and click the chat button at the top right of
the editor. **Flow > Ask Drift...**, the command palette and the
keyboard shortcut toggle the same right sidebar. Use Command-Option-Shift-A
on Mac or Ctrl-Alt-Shift-A on Linux.

If the folder has no repository, initialize one with `git init` in
that folder if you want to use Git. Choose the files to track, review
them and make a first commit. Choose **Refresh Git** in the sidebar
to pick up the repository without reopening the folder. Drift leaves
initialization and the first commit to you.

When Agent starts a workspace task, the prompt stays in the conversation
and the input clears. Stopping or failing the task can restore the draft.
The status shows elapsed time while waiting and bytes as the reply arrives.
Those bytes measure received text. They cannot predict time remaining.

Drag the divider to resize the pane. You can keep editing while a
reply streams. **Hide** or Escape in the question field collapses the
pane and returns focus to the editor. Reopen it to resume the same
draft, reply or pending review. If a workspace option is expanded, Escape
closes that section first. **New Chat** stops the exchange, cancels
pending approvals and creates a new entry in **History** before the first
question. Once the new session exists, Drift clears the conversation,
draft and attachments but keeps the provider and model. If creation
fails, the conversation and draft stay in place. Changing folders or
closing the window clears the draft and pending review. Saved chats
remain available when you reopen the same checkout.

Set the provider in **Settings > AI**. In chat, click **Load Models**
and [choose a model](#choosing-a-model).
Ask general questions without attaching any files. Press Return to send
or Shift-Return for another line. Preview lets you review first. Stop
interrupts the reply and restores the question. Retry puts your last
completed question back in the composer for editing. Replies use the
editor's Markdown preview formatting, including headings, emphasis,
lists, inline code and fenced blocks. Completed replies use the editor's
syntax colors for recognized code fences. If the language is omitted,
Drift tries the extension of the first selected excerpt, attached file
or active file. Unknown languages and examples beyond the highlighting
budget (24 blocks or 32 KiB per reply) stay monospaced. Long lines wrap
with an indent. Links in answers are inactive.
Copy reply copies the original Markdown of the last completed answer.
Details shows the latest request locally.

### Referencing code

1. Highlight code in the editor. Select as many lines as you need.
   With multiple cursors, each nonempty selection becomes a separate
   reference. You can also select one range at a time across tabs.
2. In Ask, click **+ Selection** after each selection or group. Each
   reference shows its file and one-based line numbers. Click it to
   remove it. Only the characters you highlighted are included. This
   is a snapshot and can include unsaved text. Reselect after edits.
3. Ask a question, for example "Compare these two error handlers."
   Press Return or click Send. To check the exact excerpts and recipient
   first, click Preview. Stop returns to your draft. The selected
   snapshots clear after a completed reply. Attach again to discuss them
   further.

Use up to eight ranges totaling 64 KiB per question. Only attach text
you intend to share. A selected excerpt is shared even when Include
committed source is off. That checkbox applies to whole files.

In Ask, open **+ Files** to attach committed contents. Use Current
file, type project-relative paths separated by commas, or click Suggest
and pick from Matches. Suggestions search committed filenames locally.
Choose up to eight regular UTF-8 text files of at most 64 KiB each.
The entire request, including history and JSON, must fit within 256 KiB.

**Include committed source** starts checked when you open an empty
file picker in Ask. Preview shows exactly what Send will share, using
the last commit (HEAD). Use **+ Selection** for newer or unsaved code.
Uncheck the box to share rules, example references and findings for
the files instead. **View file** always shows a local snapshot, even
when the provider receives only rules. Selected excerpts are separate.

If a file is missing from the last commit, Ask names it and keeps the
draft. On Mac, with **Include committed source** checked, open that file
and click **Attach editor text** to replace its path with a snapshot of
the open tab, including unsaved changes. This counts as one selection
and leaves other attachments in place. Click **Preview** to check the
text or **Send** to share it. To share only part of the file, remove
its path and use **+ Selection**.

File paths and the checkbox choice stay for follow-up questions.
Each Send includes those files again. Use **Remove files** to clear
the list, or **New Chat** to clear the conversation and its attachments.
If the commit changes during a request, send again with the new context.

### Chat history

Open **History** to browse this checkout's sessions on this computer.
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
characters from each side. **Preview** shows the exact matches. Send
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
project resets it. Project rules, file and history search turns, selected code, plans,
edited proposals and incomplete replies never enter automatic context.
Preview lets you check what will be sent.
Ask has no tools, editor commands or policy writes.

Provider access is optional. The editable checkout, saved settings and
gate work without the helper, an account or a network connection.
Sandboxed distributions may lack access to the system credential
store, SDK or curl. An unavailable transport stops the exchange.

## Planning locally

Select Plan and enter a goal and one to eight distinct tracked paths
separated by commas. Choose Plan to build a local checklist in path
order using the effective committed rules, available example paths and
verification commands. Check the assumptions, add missing callers and
edit the steps in the transcript. Stop rejects the plan. Approve carries
the edited text into Ask with source sharing off. Review and Send still
require separate decisions. New Chat removes the plan.

Planning uses no provider, runs no proposed commands and cannot modify
the files. A changed HEAD, path list or policy ID requires a new review.
Working changes and unsaved buffers are outside this committed snapshot.

## Watching an edit take shape

In Edit and Agent the center editor follows the file and lines being
worked on. A minus marks old lines, a plus marks incoming lines and
the highlight follows the current line. These are provisional excerpts
from the provider's response. A model that returns a single batch can
show a whole change at once. Read the complete proposal before applying.
Scroll to inspect a region. Hide returns to the underlying document
without cancelling the task. Stop discards a pending proposal.

## Agent in a workspace

Choose **Agent** without attachments or a Plan handoff. Describe the
task and choose **Review request**. For example, limit **Scope** to
`src` and ask Drift to extract a helper into a new file. Review prepares
the request locally. You decide what to send, run and apply separately.
[Attached files and approved plans](#agent-with-explicit-file-attachments)
use a different workflow that edits open buffers.

Expand **File changes** or **Checks** to see the choices and their
effects. Only one section opens at a time. Press Escape to close it.
The rows summarize your choices when closed. They lock during the task.
New Chat resets the scope and options to the defaults below.

A blank scope limits discovery and file operations to the open folder.
Enter a file or directory relative to the open folder to narrow it, or
enter `/` to include the entire checkout. The review shows checkout-relative
paths. Current File and Matches use the open folder as their starting point.
Undo Task and History belong to the checkout, even in a subfolder. The project
rule summary, verification and diagnostic references can span the project.

### File changes

* **Read only** lets the model request committed files and explain a
  plan. There are no changes to check, so project commands and revisions
  are unavailable. Switching back to editing restores those choices.
* **Create & edit** (default) also permits proposals for new files, the
  folders they need and exact text replacements in existing files.
* **Create, edit, move & delete** also permits moves, renames and
  deletions within scope. Review shows both paths of each proposed move.

Review the file list, rule sharing and any requested contents before
each **Send**. **Details** shows the full request. Drift uses regular
UTF-8 files from the latest commit. It skips hidden paths, links,
ignored files and common credential names. Other files or command
output can still contain sensitive data. Team and personal restrictions
apply even when the task allows more.

### Checks

The **Drift rules** check must pass before you can apply changes.
Drift checks the proposed files together against project rules on
the latest commit.
Your policy may ask you to approve **Check** first. Other local changes
and unsaved buffers are outside this check.

**After Drift passes** defaults to **No command**. You can add one
target from the root Makefile. Choose `make build` to build the project,
`make test` to run tests or `make lint` to check style and quality. The
project defines what each target actually does. Choosing one adds a
separate approval after the Drift check passes. For example, **Run make
test** runs `make -f Makefile test` in a temporary copy of the commit
with the proposed files. This runs project code with your
user permissions, including access to your computer and network.
Only run trusted projects and review changes to scripts and Makefiles.
The copy excludes links and submodules. Recipes have a clean environment
and a two-minute limit. Drift retains up to 8 KiB each of stdout and
stderr for review.

**Offer revisions if checks fail** is on by default. If Drift or the
selected command reports a failure, review the findings, previous
proposal and any command output in **Details**. **Send for revision**
shares that request with the model. Each replacement must pass the
checks again, including a fresh approval for any project command.
Drift allows up to two revised proposals within the six-request task
limit. Turn the option off to stop on the first failure. Permission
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

## Editing buffers

Open the files in the editor first. Choose Edit, select up to eight
tracked paths and enable Include committed source. Edits require
clean UTF-8 files with LF endings that match HEAD. Save or set aside
unrelated work yourself. Links, ambiguous matches, overlapping changes,
missing files and stale documents stop the batch. Unsupported encodings
stay untouched. Drift never converts a file for chat.

Review and Send request exact text replacements. Only a completed
response can reach review. The transcript shows file and hunk IDs,
line numbers, byte offsets and escaped old and new text. An empty
selection accepts nothing. For example, enter `1 3 F2` to include
hunks 1 and 3 and every hunk of file F2. Stop rejects the change.
Check authorizes a local gate run on those changes together over HEAD.
Review remaining findings before choosing Apply. The helper rechecks
the edit permission and disk contents. The editor independently checks
all document IDs, revisions, file identities and contents before any
mutation. A failure leaves every buffer alone.

The result lists the changed buffers. Use Undo once in each edited
tab to revert. Disk writes remain ordinary manual saves. Check your
whole working diff and run the staged check before committing. Other
working changes were outside the simulated gate run.

## Agent with explicit file attachments

With attached files or a Plan handoff, Agent adds a local plan and one possible repair to the Edit workflow.
Start with Plan and switch from Ask to Agent after approval, or use
Agent directly and inspect the generated plan in the first preview.
Include committed source is required. Send authorizes that single
provider call. Check authorizes the built-in Drift gate on your hunk
selection. Apply approves just those replacements in memory. No shell
commands, staging, automatic saves or exception grants are available.

An unsuccessful gate run with blocking findings can prepare one repair
preview. Inspect the proposed context carefully. It includes the refused
proposal and diagnostic references, which can name other paths. Send
requires a new decision. Repeated output, another refusal, a failed
check, stale data or an interrupted reply ends the task unresolved.
Review the partial transcript before closing. Stop discards pending
approval and cancels provider streaming. An already running check can
finish in private storage. A fresh Preview starts a separate task.

## Compatibility and verification

Changing providers clears the previous context, transcript, model and
approvals. New Chat also turns source sharing off. The editor works
with the chat pane open or hidden, even without a provider.

| Service | Login | Shells | Ask | Plan | Edit | Agent |
|---|---|---|---|---|---|---|
| GitHub Copilot | Signed-in CLI and optional SDK | AppKit and GTK | Text | Local | Exact replacements | Workspace or attached files |
| Anthropic | Personal API key in OS store | AppKit and GTK | Text | Local | Exact replacements | Workspace or attached files |
| OpenAI | Personal API key in OS store | AppKit and GTK | Text | Local | Exact replacements | Workspace or attached files |
| Local | None, loopback server | AppKit and GTK | Text | Local | Exact replacements | Workspace or attached files |

The table describes the implemented paths. Live account availability
and model output quality vary by provider and model. No service has
access to arbitrary commands, a provider tool loop or automatic edits.
Plan does not call a provider. Direct subscription sign-in for ChatGPT
or Claude is unsupported. No fallback sends data to a different service.

### Offline coverage

Run from the checkout after building the grammars. The shared matrix
uses scripted providers to test consent for each mode and service.
The transport tests replay synthetic SDK and HTTP stream events.
The two-file helper test uses a temporary fake SDK and requires Node
in a system executable directory. Without Node this case returns early.
It exercises rejection, a gate refusal, repair, cancellation, a
permission failure, interruption and a file conflict.

```sh
make grammars
cargo test --manifest-path engine/Cargo.toml -p drift-chat
node engine/crates/drift-chat/tests/copilot.mjs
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
committed Python files and a logging rule as in docs/agent.md. Open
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
