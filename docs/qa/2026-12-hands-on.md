# Hands-on QA, December 2026

What a pass over the installed app (0.1.29, then 0.1.30) found, driving
it on real folders: `~/code/gitlab` (Ruby and JavaScript) and
`~/code/lantern-backend` (Python, FastAPI). Each bug has the steps
that show it, what was expected, and where it stands. A fixed bug
names the release that fixed it.

## Flow

### Q1. Built-in methods are followed to the folder's functions of that name

Fixed in 0.1.31.

1. Open `~/code/lantern-backend` and choose Flow > Find Flows.
2. Open any path whose hop reads `", ".join(missing)` or
   `"\n".join(...)`, or `for k, v in d.items()`, or `path.open("wb")`.

The hop says "by name: the only function of that name" and goes to a
`join`, `items` or `open` the folder defines in another file, then on
to a sink. Of the 500 paths listed, 148 hops went through `join`, 129
through `items` and 86 through `open`. Expected: a string's `join`, a
dict's `items`, a path's `open`, and `os.path.join` are the
language's, not the folder's.

### Q2. Asking in a file Flow does not read throws away the list

1. In `~/code/gitlab`, put the caret in `loadDiff`
   (`app/assets/javascripts/merge_request_tabs.js`) and choose Flow >
   Where Does This Go. The side lists "Where loadDiff goes: 3 paths".
2. Switch to `app/controllers/organizations/application_controller.rb`
   (Ruby, which Flow has no catalog for), put the caret in a method,
   and choose Flow > What Reaches Here.

The three paths are replaced by a full look through the folder (500
paths), and the status line says "500 flows found": why nothing was
asked ("... is not a file flow reads here") flashes and is gone.
Expected: what was listed stays as it was, and the status line says
why nothing was asked.

Fixed in 0.1.32.

### Q3. A function written inside another is reached from other files

1. In `~/code/gitlab`, ask Where Does This Go in `loadDiff`.
2. Open the 8-hop path.

It goes `this.scroller.retry()` (activities.js) to a `retry` that is a
`const` inside `attempt` in `scripts/frontend/post_integration_test_summary.mjs`.
That `retry` is local to `attempt`: nothing outside it can call it.
Expected: a function declared inside another is reached by name only
from inside that other.

Fixed in 0.1.34.

### Q4. Paths that are one path by fingerprint are listed apart

1. Find Flows in `~/code/lantern-backend`.

322 of the 500 paths share a fingerprint with another listed path:
the same source line twice (two reads of `os.environ` on one line) or
several sources in one function to one sink. Each is its own row, and
a review of one marks them all. Not yet decided whether to fold them.

### Q5. A path's trust is shown as 0.00

1. Where Does This Go in `loadDiff` (gitlab).

Two of the three paths say "8 hops, trust 0.00". A path that is listed
has a trust above nothing; two decimals round it away.

Fixed in 0.1.35.

### Q6. When Did This Path Come In? shows a raw error

1. Find Flows in a window.
2. Start another look at the same folder from outside (`drift ctl
   flow.start`), which calls off the window's.
3. Choose When Did This Path Come In?.

The status line says `... could not be looked for: command(code:
"no_such...`: the engine's error as Swift prints it.

Fixed in 0.1.35.

### Q11. A method called on an attribute is followed to any method of that name

1. Find Flows in `~/code/lantern-backend` (0.1.36).

With join and items gone (Q1), the 500 paths are now led by other
names: `self._file.write(line)` (a file) is followed to `_Apply.write`
in `replan.py` in 199 paths, and `self._granted.add(domain)` (a set)
to a repository's `add`, "one of 3". Each hop says it was resolved by
name and how many candidates there were, which is what docs/flow.md
promises; but a call on an attribute of `self` says nothing about
which class it is, so these are guesses. Not fixed: telling them apart
needs the value's type (a language server's answer), not a longer
list of names. Open question for the owner: whether a call on
something other than `self`, a module, or an imported name should be
followed by name at all.

## Editor

### Q7. With soft wrap, going to a line in a file just opened stops short of it

1. `~/code/lantern-backend`, soft wrap on (the default), Find Flows.
2. Close every tab, then Flow > Next Step onto a step in
   `codex_runtime.py` (which has long lines that wrap).

The caret is on line 246; the editor shows 208 to 243. Splitting the
pane (View > Split Right) does the same: the top line stays and the
caret goes out of sight below. Expected: a caret that was in sight
stays in sight when the pane's width changes.

Fixed in 0.1.33.

## Settings

### Q8. Languages: what each server's status says is cut off

1. Settings > Languages.

The last column runs past the pane's edge and is cut after two lines:
"Not installed. To get it: npm install -g bash-language-", "drift gets
it when a CSS file". The grid is wider than the pane.

Fixed in 0.1.35.

### Q9. The footer cuts a long message

1. Settings > Architecture Rules > Add Mark.

The footer says "The mark "New mark" names nothing to call: give..."
and there is no way to read the rest.

Fixed in 0.1.35.

## Git

### Q10. Blame File opens on the first line

1. Put the caret on line 250 of a long file and choose Git > Blame File.

The blame window opens with line 1 chosen and at the top. Expected:
the line the caret was on, in sight.

Fixed in 0.1.36.

### Q12. Since 0.1.35 the Settings footer's Apply button stretches

1. Open Settings (0.1.36), any category.

Apply is about 400 points wide and Revert sits in the middle of the
footer: the message beside them, now held to Revert's edge, gave way
to the buttons instead of taking the room. Found on re-QA of the Q9
fix.

Fixed in 0.1.37.

## Not bugs

- Close Tab with one file shown in both halves of a split closes it in
  both: tabs belong to the window, and Close Tab says so.
- Markdown Preview shows a README's HTML as text: the plan says so.
- Typing into drift's own fields from the background (accessibility)
  does not reach the editor or the palette; the Settings window's
  fields do take it.

## Works

Find Flows, Where Does This Go and What Reaches Here on JavaScript and
Python; the flow graph; When Did This Path Come In? (opens the commit);
Next and Previous Step; architecture rules from the Settings page,
written to `.drift/flow.toml` and checked with Check Architecture
Rules; Settings Apply and Revert (font size, soft wrap); Show Function
History; Blame File; Markdown Preview; split right; the footer's "New
version available", which installed 0.1.30 and brought every window
back.
