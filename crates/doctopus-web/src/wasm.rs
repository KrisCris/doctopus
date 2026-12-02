//! The WebAssembly module's interface, for `www/worker.js`.

use std::sync::Mutex;

use wasm_bindgen::prelude::*;

/// A document converted in the browser; see [`crate::Conversion`].
#[wasm_bindgen(js_name = Conversion)]
#[derive(Debug)]
pub struct WasmConversion(crate::Conversion);

#[wasm_bindgen(js_class = Conversion)]
impl WasmConversion {
    /// Convert the file `file_name` holding `data`. Fails with the message
    /// the command line would print when the file cannot be read.
    #[wasm_bindgen(constructor)]
    pub fn new(data: &[u8], file_name: &str) -> Result<WasmConversion, String> {
        crate::Conversion::new(data, file_name).map(Self)
    }

    /// The files and what they hold, as JSON.
    pub fn manifest(&self) -> String {
        self.0.manifest()
    }

    /// The content of the file at `path`.
    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.0.file(path).map(<[u8]>::to_vec)
    }

    /// The Markdown file at `path` as HTML for the viewer.
    pub fn html(&self, path: &str) -> Option<String> {
        self.0.html(path)
    }

    /// Every file in one zip file, the Markdown of the document first.
    pub fn zip(&self) -> Result<Vec<u8>, String> {
        self.0.zip()
    }
}

/// The formats this build reads, as JSON.
#[wasm_bindgen]
pub fn formats() -> String {
    crate::formats()
}

/// The doctopus version.
#[wasm_bindgen]
pub fn version() -> String {
    crate::VERSION.to_string()
}

/// The message of the last panic, for [`last_panic`].
static PANIC: Mutex<Option<String>> = Mutex::new(None);

/// Keep the message of a panic for [`last_panic`]. In WebAssembly a panic
/// aborts instead of unwinding, so the engine cannot turn it into an error
/// for the one part that caused it: the call fails as a whole, and the page
/// asks why.
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        if let Ok(mut panic) = PANIC.lock() {
            *panic = Some(info.to_string());
        }
    }));
}

/// The message of the panic that stopped the last call, if one did.
#[wasm_bindgen]
pub fn last_panic() -> Option<String> {
    PANIC.lock().ok()?.take()
}
