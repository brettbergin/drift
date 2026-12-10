# effects_graph

A small Python app whose functions reach the runtime's doors through
each other, for `tests/summary.rs` (docs/flow.md, "Effect summaries"):
wrappers two and three calls deep across files by imports, a call
matched by its name alone, a name two functions have, recursion, a
function written inside another, code at the top of a file, a method
calling a function, a file of the folder's named as a module of the
runtime is (`tools/random.py`), an import that names a file only by
its last name (`tools/deep/yaml.py`), one function with two effects by two
chains, and two chains of different lengths to one door. Read, never
run.
