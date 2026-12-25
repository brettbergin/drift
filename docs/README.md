# drift documentation

Choose the task you want to complete. The guides describe the current
checkout. For a particular version, see the [release notes](releases/).

## Check a change

| Task | Start here |
| --- | --- |
| Try drift without changing a project | [Install the checker](standalone.md), then [run the terminal trial](../README.md#try-the-checker) or [read the transcript](demo/README.md) |
| Adopt a standard in an existing project | [Find implementations and choose a helper](capabilities.md) |
| Restrict a call or require a step on a path | [Write an assertion](assertions.md) |
| Understand a refusal | [Compare revisions](gate.md#usage), [interpret the result](gate.md#what-blocks) and [check coverage](conformance.md) |
| Protect a policy | [Sign it](gate.md#the-seal), [install local hooks](gate.md#the-gate) and [check pull requests](gate.md#in-ci) |
| Connect an external coding agent | [Inspect policy, generate guidance and use MCP or edit hooks](agent.md) |

## Use the editor

| Task | Guide |
| --- | --- |
| Open, navigate and change files | [Editor](editor.md) and [multiple folders](workspaces.md) |
| Trace a call or inspect a dependency | [Flow](flow.md) |
| Review a proposed standard | [Project Rules](rule-assistant.md) |
| Set up a provider or delegate a task | [Ask, Plan, Edit and Agent](chat.md) |
| Customize the editor | [Settings](config.md), [key bindings](keys.md), [syntax colors](theme.md) and [file icons](icons.md) |
| Run the GTK app | [Linux](linux.md) |
| Install or run the x64 preview | [Windows](windows.md) |

## Build and extend drift

- [Contribute](../CONTRIBUTING.md) and review the [engine and desktop architecture](PLAN.md).
- [Add a language pack](packs.md) or [write a feature](extending.md).
  The [engine command reference](commands.md) is generated from Rust.
- [Prepare a release](releasing.md).
- For planned work, see the [strategy](strategy.md), [design goals](enforcement-architecture.md)
  and [roadmap](roadmap.md).

## Evaluate the results

- **Current coverage** - [language controls](conformance.md) and [generated matrix](language-matrix.md).
- **Adoption** - [reproduce the trial](adoption.md), [pilot protocol](pilot.md)
  and [policy research](policy-research.md).
- **Historical measurements** - [labeled gate sample](gate-sample.md),
  [assertions](assertions-proof.md), [capabilities](capabilities-proof.md),
  [editor benchmarks](editor-validation.md), [hands-on QA](qa/2026-12-hands-on.md)
  and the [original prototypes](spikes/). These reports describe the builds tested.
