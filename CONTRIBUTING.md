# Contributing to doctopus

Thank you for helping.
[Bug reports](https://github.com/KrisCris/doctopus/issues) with a sample
file are the most useful contribution of all. If you cannot share the
file, the output of `doctopus info FILE` and the error message help too.

## Getting started

You need Rust 1.88 or newer, plus `bash`, `curl` and Python 3 for the
scripts.

```sh
scripts/fetch-corpus.sh   # download the test corpus (about 11 MB, verified by SHA-256)
cargo test --workspace
```

Without the corpus, the corpus tests skip themselves and everything else
still runs.

## Layout

| Path | What it holds |
|---|---|
| `crates/doctopus-core` | The document model, the `Reader` trait, format detection, the engine that parses embedded content, containers (zip and OLE compound files), and the Markdown, text, JSON and info renderers. It knows no file format. |
| `crates/doctopus-office` | Readers for Word, Excel, PowerPoint and Visio: Office Open XML in `src/ooxml`, the binary formats of Office 97-2003 in `src/legacy`. |
| `crates/doctopus-pdf` | The PDF reader, on the hayro interpreter: page text and layout in `src/page.rs` and `src/layout.rs`, the catalog (links, bookmarks, forms, attachments) in `src/catalog.rs`. See [docs/pdf.md](docs/pdf.md). |
| `crates/doctopus-archive` | The zip archive reader: each file in an archive becomes a part, read by its own reader. |
| `crates/doctopus-text` | The plain-text reader. |
| `crates/doctopus` | The command line. `src/convert.rs` writes documents out as linked Markdown files, laid out by `render::convert` in `doctopus-core`. |
| `crates/doctopus-web` | The web app: the same conversion in WebAssembly, with a static page in `www/` that shows the files and their links, and the local server of `doctopus view`, which serves that page with one file's conversion. See [its README](crates/doctopus-web/README.md). |
| `skills/doctopus` | The agent skill: when and how a coding agent uses doctopus (`SKILL.md`), and how an agent installs doctopus and the skill (`references/install.md`). When a command, option or default changes, update it along with `crates/doctopus/src/guide.md`. |
| `.claude-plugin/` | Makes the repository a Claude Code plugin marketplace whose one plugin is the skill. |
| `testdata/corpus.tsv` | The third-party test corpus: sources, file names and hashes. The files are downloaded, not committed. |
| `scripts/` | Fetching the corpus, checking release binaries, collecting third-party licenses, packaging the skill, building and checking the web app. |
| `docs/adding-a-format.md` | How to add a reader for a new file type. |
| `docs/pdf.md` | How PDF maps onto the document model, and why the PDF reader uses hayro. |

## Principles

- **The user is often an agent.** Output must be deterministic and
  structured. It is paged rather than unbounded. Every error says what
  exists and what to try next.
- **Untrusted input.** Readers never panic, never trust sizes or counts
  from a file, and read as much as they can. What they cannot read becomes
  a warning. See "Damaged and hostile input" in
  [docs/adding-a-format.md](docs/adding-a-format.md).
- **Self-contained binaries.** No C dependencies and no dynamic libraries
  beyond what the operating system provides. Check new dependencies for
  this, and for permissive licenses (`deny.toml`).

## Checks

CI runs all of these. Run them before opening a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Snapshots

`crates/doctopus-office/tests/corpus.rs` renders every Office file of the
corpus and compares the result with the snapshots in
`crates/doctopus-office/tests/snapshots/`. `crates/doctopus-pdf/tests/corpus.rs`
does the same for the PDF files, and for the PDF files embedded in the
Office ones. When a change alters the output on purpose, review the
differences and accept them:

```sh
cargo install cargo-insta
cargo insta test --review -p doctopus-office --test corpus
cargo insta test --review -p doctopus-pdf --test corpus
```

Look at each change. The snapshots are how an output regression gets
noticed.

### Fuzzing

`crates/doctopus-office/tests/robustness.rs` and
`crates/doctopus-pdf/tests/robustness.rs` damage each corpus file a few
times on every test run. After changing a reader, run them longer in
release mode:

```sh
DOCTOPUS_FUZZ_ROUNDS=300 cargo test --release -p doctopus-office --test robustness
DOCTOPUS_FUZZ_ROUNDS=300 cargo test --release -p doctopus-pdf --test robustness
```

A panic in a reader fails the test and names the file, the round and the
source location.

### The web app

CI builds the web app in its Web app job and keeps the result as a
downloadable artifact. After a push to `main`, once every check but the
binary builds passes, the Deploy job publishes it to GitHub Pages at
<https://kriscris.github.io/doctopus/>. To build and try it locally:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.127 --locked   # the version in Cargo.lock
scripts/build-web.sh
node scripts/check-web.mjs
python3 -m http.server -d target/web 8000
```

The `wasm-bindgen` command must be the version of the crate in
`Cargo.lock`; the script stops with the command to install it otherwise.
When updating the crate, update `wasm-bindgen` in the root `Cargo.toml`
too, where it is pinned exactly.

`doctopus view` serves the same page from the command line, with
`www/index.html`, `app.js`, `style.css` and `icon.svg` built into the
program, so a change to them shows there after `cargo build` without the
WebAssembly build:

```sh
cargo run -p doctopus -- view report.docx
```

## Releases

1. Update the version in the root `Cargo.toml` and `CHANGELOG.md`.
2. Tag the commit `vX.Y.Z` and push the tag.
3. The release workflow builds and checks the binaries, packages the skill
   in `skills/doctopus` as `doctopus-skill-X.Y.Z.tar.gz` and `.zip`
   (`scripts/package-skill.py`), and attaches them all, with a
   `SHA256SUMS` file, to a draft GitHub release. Review the draft and
   publish it.

The release workflow can also be run by hand to build the binaries and
the skill archives without releasing.

Both CI (the Binaries jobs) and the release workflow build the binaries
with `.github/workflows/binaries.yml`, which holds the list of targets:
Linux (glibc and static musl), macOS and Windows, each on x86_64 and
arm64. Each target is built with `cargo build --release --locked`, on a
runner of its own architecture except for Intel macOS, which is
cross-compiled on Apple silicon and run under Rosetta. The job checks the
binary:

- The musl builds must be fully static. The glibc builds may only need
  glibc's own libraries and libgcc_s, and the others only libraries the
  operating system provides (`scripts/check-binary.py`).
- The glibc builds must not need a glibc newer than the 2.35 promised in
  the README (`readelf -V`; versions marked weak, which the loader does
  not insist on, do not count), and must run in an Ubuntu 22.04
  container, whose glibc is 2.35. The arm64 one is built on Ubuntu 22.04
  itself: there the GNU linker cannot record a newer glibc.
- `doctopus --version` and `doctopus formats` must run.

It then uploads an archive with the README, the licenses and
`THIRD-PARTY-LICENSES.txt`. In CI the archives are named
`doctopus-dev.<commit>-<target>` and kept for 14 days.

## License

Contributions are accepted under the terms of both the MIT license and the
Apache License, Version 2.0, the same as the project.
