# §942. Choosing the CI's tests from the diff

Issue 359, after the CI's tests went under nextest.

A CI leg runs every one of the workspace's 8,400-odd tests on every
pull request, whatever it changed. A pull request now runs only the
tests of the packages its change reaches, and master still runs them
all, so anything a selection misses is caught at the merge.

## The choice

`tools/affected` is a small program, in a workspace of its own beside
`tools/icon`, so its dependencies stay out of the product's
`Cargo.lock`. It uses determinator, from the guppy project (MIT OR
Apache-2.0). Given two commits, determinator matches each changed file
to the package it lies in. It also compares the two commits' package
graphs, so a dependency change marks its users, and it adds every
package that depends on what changed, dev-dependencies included. The
program prints that set as a cargo-nextest filterset: `all()`,
`none()`, or `package(=a) | package(=b) | ...`.

A new `select` job in `ci.yml` runs it on Linux and hands the
filterset to the three legs. A pull request is compared with the
branch it goes into: its checkout is the merge commit, whose first
parent is the base. A push to any other branch is compared with
where the branch left master. A push to master, a release's call and
anything else get `all()`. If the job fails, the legs run everything.
On `none()` a leg still runs fmt and clippy but skips the ONNX
Runtime, the build and the tests.

The legs still build every test binary. Passing the selection's
packages to cargo with `-p` would build fewer, but it saves nothing
in practice. Nearly every selection includes greycard-ui, and building
it builds nearly everything else beside greycard-slint's long compile.
And `-p` unifies features over fewer packages, so the crates are
compiled differently from master's build and miss its sccache entries.
The trial showed it: on a second run, with the whole workspace's build
of a66dad2d already in sccache, a leg building that same commit with
`-p` hit none of it and compiled greycard-slint again, 7 minutes.

## Files outside a crate

A file that lies in no package and matches no rule marks everything
changed, so a new top-level folder fails safe. `tools/affected/rules.toml`
says what the rest reach:

- **Everything:** `Cargo.lock`, the root `Cargo.toml`, the toolchain,
  `.config/nextest.toml`, `ci.yml`, `scripts/ort-dylib.sh`, and
  `tools/affected` itself. `Cargo.lock` could instead be compared
  package by package, as determinator does by default, but that misses
  a dependency whose source moves under the same version, such as a
  git rev.
- **`translations/`:** greycard-slint and greycard-ui, whose build
  scripts read the catalogs. greycard-ui's tests read the template.
- **`assets/`:** greycard-slint (the icon in `app.slint`), greycard-cli
  and greycard-ui (the Windows resource).
- **Files a test reads elsewhere:** two guide pages and a fuzz seed
  that greycard-edit includes, a fuzz seed that greycard-core and
  greycard-ui include, a prompt list that greycard-ui includes, and a
  greycard-library fixture that greycard-core opens.
- **The vendored femtovg renderer:** the workspace packages that depend
  on it, read from the graph.
- **Nothing:** the rest of `docs/`, the other workflows, `scripts/`,
  `packaging/`, `hooks/`, `fuzz/` and the other tools.

greycard-core's `layering` and `scratch_removal` tests read every
crate's sources and manifests, and `docs/architecture.md`. Any change
under `crates/` runs those two binaries even when greycard-core is not
otherwise reached.

`tools/affected`'s own tests run in the `select` job before the choice.
They check that every tracked file matches a package or a rule. They
also find every file a crate reads from outside its folder by a literal
path, through `include_str!`, `include_bytes!`, or a `.join("..")`
after `CARGO_MANIFEST_DIR`, and check that a change to it reaches that
crate. Writing them found two reads the first rules missed: greycard-core
includes the focus-point fuzz seed, and greycard-ui's walk test reads
greycard-slint's `ui/` folder whole, license file included, which
determinator's defaults ignore. They cannot see a read inside a build
script, a path put together at run time, or one built with `concat!`.
Those are listed in the rules by hand, and the full run on master is
what catches one that is missed.

## What it saves

Over the last 60 commits on master, each against its parent:

| | commits |
|---|---|
| `none()`: docs and notes only | 18 |
| some packages, greycard-ui among them | 40 |
| `all()`: a `Cargo.lock` change | 2 |
| some packages, without greycard-ui | 0 |

Every commit that changed code reached greycard-ui, so the saving is in
the other crates' tests, not in the window's. Timed on a Linux runner
(ubuntu-24.04), once with cold caches and again with the dependencies
restored:

| commit | tests | test step, cold | warm |
|---|---|---|---|
| a66dad2d, two `.slint` files | 3,265 | 3.4 to 4.4 min | 3.3 min |
| 1e8574aa, greycard-match and -engine | 4,480 | 14.5 min | 14.2 min |
| the whole suite at a66dad2d | 8,432 | 20.3 min | 20.4 min |

The window's tests are quick for their number; greycard-engine's and
the GPU tests on lavapipe are most of a run. So a change that reaches
greycard-engine runs most of the time even when it runs half the
tests: 6 minutes saved of 20. A `.slint` or catalog change saves about
16 minutes of a Linux leg. A docs-only pull request skips the build
and the tests, half an hour or more of a leg; `ci.yml`'s path filter
already did that for a push, but a pull request had none.

The build is untouched. Cold it took 21 to 23 minutes on every leg,
half of it the dependencies and nine minutes of it greycard-slint
alone, on the way to greycard-ui. With the dependencies restored and
every crate of ours in sccache, the whole workspace built in 7.3
minutes, nearly all of it greycard-ui's test binary, which links and
so is never cached. A `.slint` change adds greycard-slint's 7 to 10
minutes in front of that whatever is selected.

## Left out

- The `push` path filter in `ci.yml` keeps its own list of the docs a
  test reads. The two guide pages were missing from it, so a push that
  changed only them ran no tests; they are added here.
- `cargo deny` and `cargo about` read the workspace's lock file, not
  `tools/affected/Cargo.lock`. Nothing from the tool ships.
- greycard-version's build script reads git's HEAD, so greycard-version
  and everything built on it (greycard-cli and greycard-ui) compile anew
  at every commit, whatever changed.
