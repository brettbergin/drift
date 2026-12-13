# Optional chat client

The desktop client uses the separate `drift-chat` crate. The editor
kernel and local gate do not depend on it. An unavailable provider
cannot prevent editing, policy lookup or a commit check.

The host displays the provider, model, mode, exact prompt, selected
excerpts, paths and current commit before the person opts in. Only
explicit selections go in a request. The preview identifies those
inputs and its single-use consent covers their exact bytes. Changing
any input invalidates the consent. A host must separately enforce
the team external-access setting when dispatching the request.
A provider cannot supply either decision.

The transport advertises models and support for streaming, usage and
tool proposals. It emits text deltas, optional token counts and a
terminal event. The host reports success only on normal completion.
A stopped or interrupted stream can leave partial text. No transport
executes a tool. Only Agent mode can surface structured proposals to
the host for a new permission decision.

Provider credentials belong to the transport. No credential field is
accepted in the request. Errors are fixed messages and the client
doesn't log prompts, raw provider failures or credentials. Avoid putting
secrets in prompts and excerpts. File-name exclusions cannot detect
arbitrary secrets in source text.
