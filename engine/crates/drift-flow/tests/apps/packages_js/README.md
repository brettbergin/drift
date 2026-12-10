# JavaScript packages to read

A folder of packages as npm leaves one (`app/node_modules`, and one
more in `vendor/node_modules`, which `app/.drift/flow.toml` lists),
and a small app that uses them (`app/src`), for
`tests/packages_js.rs`. Nothing here is installed, imported, or run:
the packages are read as text, as drift reads a real one where it is
installed (docs/flow.md, "Dependencies").

- `fetchy` (2.1.0): CommonJS, wraps `node:https` the way an HTTP
  library does. The package called (`fetchy(url)`, its `default`)
  makes a `Client`, whose methods call each other on `this` and reach
  a `Transport` it holds, which opens the request. `fetchy.get` is a
  function put on the default; `quote` is pure; `later` calls a
  method of what it is handed, which only a name says anything of.
  Its `types/index.d.ts` is no code.
- `esmy` (1.0.0): ESM, with `exports` conditions. `import` is taken
  over `browser` and `require`, whose files reach the network and a
  program and are not read. `src/index.js` hands names on (`export {
  read as load } from`, `export *`, `export { default } from`); it
  exports `./clock`, and `./feature/*` by a pattern.
- `@acme/env` (0.3.0): a package of a scope.
- `wrapfetch` (0.5.0): imports `fetchy`, and `logger`, of which it
  has its own version (2.0.0, in its own `node_modules`, which
  writes); the folder's `logger` is the one at the top (1.0.0, which
  writes nothing). The nearest wins.
- `tidy` (3.0.0): pure helpers, and a class with a `get` and a `send`
  of its own.
- `fasthash` (1.4.0): JavaScript over native code that
  `node-gyp-build` loads (`binding.gyp`): `hash` is `native`,
  `version` reaches nothing.
- `nativeonly` (0.1.0): its entry is a compiled `.node` (here a line
  of text): every name of it is `native`.
- `minibundle` (5.0.0): its `dist/bundle.min.js` is one line of more
  than 32 KiB, minified, and is not read: the package is cut, and a
  name of it that is not found has what all of it reaches, not
  certainly.
- `vendored` (1.0.0): found where the folder's rules say.

`app/src/main.js` calls them with `require`; `app/src/api.ts` imports
`fetchy` each way TypeScript can (`import x from`, `import * as`,
`import { a }`, `require`) and `esmy` by its subpaths. `absent` is
not installed.
