A folder that adopted the gate when its families were lists of
libraries in the packs: `.drift/flow.toml` holds a `calls = "<family>"`
requirement for each family that was retired into a capability, and
`.drift/accepted.toml` the calls that broke them then, as drift 0.1.60
(32f2934, the packs' lists) knew them. `drift check` is to find every
one of them accepted still, now that the families are read as
capabilities (drift-gate/tests/families.rs). Read, never run.
