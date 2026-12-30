//! Orphan-module fence for the demo crate (Amperstrand/micronuts#166).
//!
//! `lib.rs` gets its wallet-core modules by re-export — `pub use
//! micronuts_wallet_core::{engine, flow, mint_wire, payload, state};`. The M2
//! extraction (777a6b6) swapped the five `pub mod X;` lines for those
//! re-exports but left the old files in `src/`. A file no `mod` names is read
//! by no compiler: editing it changes nothing. That is how the NUT-09 #165 fix
//! came to be written into `src/mint_wire.rs` first — "patched the twin, ran
//! the rig, saw zero effect".
//!
//! The duplicate itself is gone: `src/mint_wire.rs` was deleted and the demo
//! crate uses wallet-core's adapter. What is fenced is the failure mode that
//! produced it, three ways:
//!
//! 1. `every_source_file_is_a_declared_module` — no undeclared `.rs` file
//!    under `src/`, so a leftover cannot sit there looking live.
//! 2. `known_orphans_list_is_current` — an allowlisted file that was deleted
//!    or declared fails the test, so the list only shrinks and never rots.
//! 3. `wallet_carries_no_mint_wire_copy` plus the compile-time identity check
//!    at the bottom — the crate's `mint_wire` is wallet-core's module, so a
//!    fresh local copy cannot replace the re-export unnoticed.
//!
//! Heuristic, std only: a `src/<name>.rs` file counts as declared when any
//! file under `src/` contains the token sequence `mod <name>` followed by `;`
//! or `{` outside a `//` line comment, or names it in a `#[path = "..."]`
//! attribute. Module *names* are matched, not paths: two files with the same
//! stem in different directories are not told apart.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Files under `src/` that are crate roots or directory modules, never
/// declared by a `mod` line of their own name.
const ROOTS: &[&str] = &["lib.rs", "main.rs", "mod.rs"];

/// Known undeclared files: leftovers of the M2 extraction, each the stale
/// pre-extraction copy of a module `lib.rs` now re-exports from wallet-core.
/// Listed so the fence is honest about the tree it guards; outside #166
/// (which removed the fifth, `mint_wire.rs`). Delete them in a follow-up and
/// drop the entries here.
const KNOWN_ORPHANS: &[&str] = &[
    "engine.rs",  // stale copy of micronuts_wallet_core::engine
    "flow.rs",    // stale copy of micronuts_wallet_core::flow
    "payload.rs", // stale copy of micronuts_wallet_core::payload
    "state.rs",   // stale copy of micronuts_wallet_core::state
];

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Every `.rs` file under `src/`, sorted, as `(relative path, file name)`.
fn source_files(src: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("read src/")
            .map(|entry| entry.expect("directory entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let relative = path
                    .strip_prefix(src)
                    .expect("under src/")
                    .to_string_lossy()
                    .replace('\\', "/");
                let name = path.file_name().expect("file name").to_string_lossy();
                out.push((relative, name.into_owned()));
            }
        }
    }
    out
}

/// Source text with `//` line comments removed. A `//` that does not follow
/// whitespace or the line start (the `//` of a `https://` inside a string) is
/// left alone.
fn strip_line_comments(text: &str) -> String {
    text.lines()
        .map(|line| {
            let bytes = line.as_bytes();
            for i in 0..bytes.len().saturating_sub(1) {
                if bytes[i] == b'/'
                    && bytes[i + 1] == b'/'
                    && (i == 0 || bytes[i - 1].is_ascii_whitespace())
                {
                    return &line[..i];
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Module names declared anywhere in `sources`: `mod <ident>` then `;` or `{`.
fn declared_modules(sources: &[String]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for text in sources {
        let chars: Vec<char> = text.chars().collect();
        for i in 0..chars.len() {
            let word_start = i == 0 || !is_ident_char(chars[i - 1]);
            if !word_start || !chars[i..].starts_with(&['m', 'o', 'd']) {
                continue;
            }
            let mut j = i + 3;
            if j < chars.len() && is_ident_char(chars[j]) {
                continue; // `module`, `modbus`, ...
            }
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let start = j;
            while j < chars.len() && is_ident_char(chars[j]) {
                j += 1;
            }
            if start == j {
                continue;
            }
            let mut k = j;
            while k < chars.len() && chars[k].is_whitespace() {
                k += 1;
            }
            if k < chars.len() && (chars[k] == ';' || chars[k] == '{') {
                names.insert(chars[start..j].iter().collect());
            }
        }
    }
    names
}

/// True when a source has a `#[path = "..."]` attribute naming `file_name`.
fn named_by_path_attribute(sources: &[String], file_name: &str) -> bool {
    sources.iter().any(|text| {
        text.lines()
            .any(|line| line.contains("#[path") && line.contains(file_name))
    })
}

/// The undeclared `.rs` files under `src/`, relative to `src/`.
fn orphans() -> BTreeSet<String> {
    let src = src_dir();
    let files = source_files(&src);
    let sources: Vec<String> = files
        .iter()
        .map(|(relative, _)| {
            strip_line_comments(&std::fs::read_to_string(src.join(relative)).expect("read source"))
        })
        .collect();
    let declared = declared_modules(&sources);
    let mut orphans = BTreeSet::new();
    for (relative, name) in files {
        if ROOTS.contains(&name.as_str()) {
            continue;
        }
        let stem = Path::new(&name)
            .file_stem()
            .expect("file stem")
            .to_string_lossy();
        if declared.contains(stem.as_ref()) || named_by_path_attribute(&sources, &name) {
            continue;
        }
        orphans.insert(relative);
    }
    orphans
}

#[test]
fn every_source_file_is_a_declared_module() {
    let orphans = orphans();
    let known: BTreeSet<&str> = KNOWN_ORPHANS.iter().copied().collect();
    let unexpected: Vec<&String> = orphans
        .iter()
        .filter(|path| !known.contains(path.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "undeclared source file(s) under micronuts-wallet/src/: {unexpected:?}. No `mod` line names \
         them, so no compiler reads them and edits to them change nothing (Amperstrand/micronuts#166: \
         the NUT-09 #165 fix was first written into such a file). Delete the file, or declare it.",
    );
}

#[test]
fn known_orphans_list_is_current() {
    let orphans = orphans();
    for known in KNOWN_ORPHANS {
        assert!(
            orphans.contains(*known),
            "KNOWN_ORPHANS lists src/{known} but it is no longer undeclared (deleted, or declared \
             as a module). Remove the entry so the list only shrinks.",
        );
    }
}

#[test]
fn wallet_carries_no_mint_wire_copy() {
    let src = src_dir();
    for name in ["mint_wire.rs", "mint_wire/mod.rs"] {
        assert!(
            !src.join(name).exists(),
            "micronuts-wallet/src/{name} is back. The crate's mint_wire is the re-export `pub use \
             micronuts_wallet_core::mint_wire;` in lib.rs (Amperstrand/micronuts#166): a second \
             copy of the adapter is the drift trap that made the #165 fix land twice. Delete the \
             file; change the adapter in micronuts-wallet-core/src/mint_wire.rs.",
        );
    }
}

/// Never constructed: it only gives the identity check below a transport.
struct Probe;

impl micronuts_wallet_core::mint_wire::JsonTransport for Probe {
    fn get_json(
        &self,
        _path: &str,
    ) -> Result<serde_json::Value, cashu_core_lite::error::CashuError> {
        unimplemented!("probe transport")
    }

    fn post_json(
        &self,
        _path: &str,
        _body: &serde_json::Value,
    ) -> Result<serde_json::Value, cashu_core_lite::error::CashuError> {
        unimplemented!("probe transport")
    }
}

/// Compile-time half of the fence: `micronuts_wallet::mint_wire` must BE
/// `micronuts_wallet_core::mint_wire` (one module, re-exported), never a
/// local copy. A copy behind its own `mod mint_wire;` would pass the orphan
/// check above — it is declared, after all — but not this: the two
/// `WireMintClient<Probe>` types would differ and this file would not compile.
#[allow(dead_code)]
fn _mint_wire_is_the_shared_module(
    client: micronuts_wallet::mint_wire::WireMintClient<Probe>,
) -> micronuts_wallet_core::mint_wire::WireMintClient<Probe> {
    client
}
