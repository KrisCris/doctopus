# Changelog

All notable changes to doctopus are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- The skill's install guide copies the skill from the latest release,
  checked against `SHA256SUMS`, so that it matches the installed program.
  It falls back to the `main` branch when a release has no skill archive.

## [0.1.0] - 2026-12-01

### Added

- Readers for Word (`.docx`, `.doc`), Excel (`.xlsx`, `.xlsb`, `.xls`),
  PowerPoint (`.pptx`, `.ppt`) and Visio (`.vsdx`, `.vsd`), with their
  macro and template variants.
- A PDF reader (`.pdf`): text in reading order with headings, lists and
  links; pictures; bookmarks, page labels, form field values, document
  properties and attached files. Scanned pages are reported. PDF files
  embedded in Office documents are read too.
- Readers for zip archives, whose files are read by their own readers,
  and for plain-text files, kept exactly as written.
- Embedded documents, images and attachments are read recursively, 32
  levels deep by default (`--max-depth`). Each one can be addressed as
  `FILE#id/id`. Documents nested deeper are listed as not parsed.
- `doctopus read`: Markdown, plain text or JSON output, paged, with
  selection by sheet, slide, page and cell range. Markdown keeps heading
  levels, emphasis, nested lists, line breaks, quotations, code (Word code
  styles and fixed-width text) and links from a table of contents to its
  headings.
- `doctopus convert`: a file and every document inside it, to any depth,
  as Markdown files linked to each other and to the saved pictures and
  attachments, to be read without doctopus. Visio pages also get a
  Mermaid flowchart of their connections. Without `-o`, files are written
  next to the document. Only an earlier conversion of the same file is
  overwritten; other files under the same names are left alone, and the
  conversion takes the next free name.
- `convert`, `extract` and `read -o` report where they wrote as absolute
  paths.
- An agent skill (`skills/doctopus`), also installable as a Claude Code
  plugin from this repository. It has coding agents use doctopus for
  Office and PDF files, finds the program in `~/.doctopus/bin`,
  `$DOCTOPUS_HOME/bin` or on the `PATH`, and offers to install it there.
  Its install guide lets an agent set up doctopus and the skill on its
  own. Releases have the skill packaged as `doctopus-skill-VERSION.tar.gz`
  and `.zip`.
- A web app (`crates/doctopus-web`, built with `scripts/build-web.sh`) that
  converts a document in the browser, in WebAssembly, as `doctopus convert`
  does. It shows the converted files as a tree, renders each Markdown file
  with its pictures, Mermaid diagrams and equations (typeset with KaTeX),
  follows the links between them, and downloads one file or all of them as
  a zip file. CI builds it on every run and publishes it at
  <https://kriscris.github.io/doctopus/> after each push to `main`.
- `doctopus view`: the conversion of a file, as the web app shows it, in
  the browser. It is served on 127.0.0.1 behind a random token, and the
  page shows the new conversion whenever the file changes. The command
  prints the address, opens it unless given `--no-open`, and runs until
  stopped.
- `render::convert` in `doctopus-core`: the files of `doctopus convert`,
  laid out in memory.
- `doctopus info`, `doctopus extract`, `doctopus formats` and
  `doctopus guide`.
- Release binaries for Linux, macOS and Windows on x86_64 and arm64. Linux
  has two builds: statically linked with musl, for any distribution, and
  linked against glibc 2.35 or newer. Every CI run builds them too and
  keeps them as downloadable artifacts for 14 days.
