# doctopus-web

doctopus in the browser, at <https://kriscris.github.io/doctopus/>. A
static web page converts a dropped document in WebAssembly, exactly as
`doctopus convert` does, without a server: the file never leaves the
browser.

`doctopus view FILE` shows the same page for a file on this computer: the
command line converts the file and serves the page with its conversion on
127.0.0.1, and the page shows each new conversion when the file changes.

- The file tree on the left holds `NAME.md`, the pictures and files in
  `NAME.parts/`, and the Markdown of every embedded document at
  `NAME.parts/<id>/<Stem>.md`.
- The viewer renders the selected Markdown file with its pictures, draws
  Visio diagrams from their Mermaid blocks, and typesets equations
  (`$...$` and `$$...$$`, which Word and PowerPoint equations become) with
  KaTeX. A link to another
  converted file opens it and selects it in the tree; the page's address
  (`#/NAME.parts/emb1/Budget.md`) names the file shown, so the back button
  and bookmarks work.
- Any file, or the whole tree as a zip file, can be downloaded.

## Building

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.127 --locked   # the version in Cargo.lock
scripts/build-web.sh                  # writes target/web
python3 -m http.server -d target/web 8000
node scripts/check-web.mjs            # loads the build in Node and converts a file
```

The page needs no build tools of its own: `www/` is plain HTML, CSS and
JavaScript, and `scripts/build-web.sh` adds the WebAssembly module and its
wasm-bindgen glue next to it. It also replaces the `?v=dev` that ends the
page's references to its own files with a stamp of the build, so that a
browser holding files of an earlier build in its cache never mixes them
with a newer one. CI publishes the build to GitHub Pages after each push
to `main`.

## How it works

- `src/lib.rs` holds `Conversion`: `Conversion::new(bytes, name)` reads
  the document with every doctopus reader and lays out its files with
  `doctopus_core::render::convert`, the same code the command line writes
  to disk. The page then asks for the list of files, their bytes, a
  Markdown file as HTML, and a zip file of everything. `src/wasm.rs`
  exports it to JavaScript.
- `src/serve.rs` is the web server of `doctopus view`. It serves the
  page's files, built into the program, and answers the page's questions
  from a `Conversion` the command line made, converting the file again
  when it changes. It listens on 127.0.0.1 only, every address starts with
  a random token, and requests must name the server as their host, so that
  neither other users of the computer nor web pages can read the document.
  The page knows it is served from the `data-served` the server adds to its
  root element.
- `src/html.rs` turns a Markdown file into HTML for the viewer. Documents
  are untrusted, so the HTML keeps only the renderer's own `<br>`, `<sup>`
  and `<sub>` tags and shows any other HTML as text. Links keep only web and
  mail addresses, and pictures load only from the conversion itself.
- `www/worker.js` runs the module in a Web Worker. In WebAssembly a panic
  aborts instead of unwinding, so a reader that panics fails the whole file
  rather than one embedded part, and the page starts a fresh worker.
- `www/app.js` is the page. Mermaid and KaTeX are the only things loaded
  from elsewhere: pinned releases from jsdelivr, checked against their
  hashes, and only when a file has a diagram or an equation. The page's
  Content Security Policy allows nothing else.

Licensed under either of Apache-2.0 or MIT, at your option.
