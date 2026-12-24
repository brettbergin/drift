# Project Rules

Open **Flow > Project Rules** or choose **Rules** in the chat sidebar.
Local scans need a Git repository with a commit. They work without
a provider. A separate review keeps unsent chat text, attachments and
chat history out of the scan.

## Inspect a standard

The sidebar shows the latest commit's policy and the state of local
commit hooks. Enter a project-relative path and choose **Scan locally**
to see which standards govern it. A path can name a future file. The
[inheritance chain](capabilities.md#which-rule-applies-to-a-file) follows the gate. The
path is for lookup only. A new standard applies to the whole project.

Recent policy changes list up to eight Git commits touching the rules,
exceptions, owner list, signatures or effects lock. The displayed owner
list and presence of a signature describe committed files. Open **Manage
Rules** to verify the current sign-off, inspect violations and allowed
exceptions, edit rules and turn commit checks on or off. **Capabilities**
opens the working folder scan, including dependency evidence and custom
capabilities. The two views can differ when the project has local edits.

## From an example to an enforced standard

1. Scan a project that has a logging wrapper and direct output calls.
   Pick the wrapper in the implementation list and choose **Simulate**.
   Alternatively, load a model in chat, open Rules, enter "Require our
   shared logging helper everywhere" and choose **Ask model**.
2. The optional provider request lists the exact metadata to review.
   Only **Send to Model** authorizes a request. It includes your goal,
   implementation paths and names, counts and kinds. Drift excludes file
   contents, owner data, Git history and source excerpts. Names and
   paths can themselves be sensitive. Normal provider permissions apply.
3. Read the proposed change to `.drift/flow.toml`. Inspect the allowed
   sites, existing violations, proposed exceptions and uncertain calls.
   A shared helper can be called from a new file. A new direct output
   call there would violate this standard. Existing exceptions apply
   according to the [baseline rules](capabilities.md#definition-choosing-the-way).
   Check [confidence thresholds](gate.md#confidence-and-blocking) separately.
4. **Review in Rules** runs another scan on the working folder. A
   missing or uncertain candidate, changed rule or different finding
   fingerprints invalidates the handoff. Check the full proposal and
   decide whether to allow the existing exceptions. Cancel leaves the
   rule untouched. Approval writes through the same controls as
   **Make Standard**. Review any legacy helper caller restrictions there.
5. In **Manage Rules**, sign off where required, enable commit checks
   and review the policy diff before committing it. The assistant never
   grants an exception, edits an existing rule or signs on your behalf.
   Follow the [review requirements](gate.md#review-authority-for-a-capability).
6. After committing, use Plan or Agent on a tracked file. Review the
   effective rule and example references. Check a proposed change.
   If refused, inspect the approved alternatives and any repair request.
   Send and check the revised selection again before applying. See
   [Agent review](chat.md#agent-in-a-workspace).

## Limits

The model selects one numbered implementation. The engine constructs
the rule. Only new, repository-wide, single-implementation capability
standards are eligible here. A model recommendation can misunderstand
your intent. Check the displayed restriction. Requests for unsupported
patterns, uncertain implementations or changes to an existing policy
belong in the [Rules and Capabilities views](flow.md#rules). Use the
rule form for a required validation step or prohibited path. Advanced
scope and authority definitions still use the versioned policy file.

Each scan works on regular files at HEAD, up to 50,000 tree entries and
128 MiB. It does not follow links or enter submodules. Linked policy
inputs prevent inspection. The sidebar shows up to ten implementations
per capability and offers up to 80 choices in total. The simulation
lists up to 50 findings per category. Use the console for the full
review. An implementation file count covers the selected place, not
unrelated files. An uncommitted draft or unsupported operation cannot
be certified as compliant by this preview.

A proposal lasts for the current review. Back to Chat dismisses it.
Scanning again replaces the proposal. No model is needed for the
commit check or for reviewing the approved policy later.
