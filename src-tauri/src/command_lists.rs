//! Jedes Kommando steht an vier Stellen: im Handler (`lib.rs`), im Manifest für
//! die Berechtigungen (`build.rs`), in den Freigaben (`capabilities/default.json`)
//! und als Aufruf in der Oberfläche. Die Freigaben bleiben von Hand gepflegt;
//! dieser Test sagt, wo ein Eintrag fehlt oder zu viel ist.

use std::collections::BTreeSet;
use std::path::Path;

type Names = BTreeSet<String>;

/// Was zwischen `start` und dem nächsten `end` steht.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = text.split_once(start).expect(start);
    rest.split_once(end).expect(end).0
}

/// Einträge einer Liste, getrennt durch Kommas; doppelte sind ein Fehler.
fn entries(list: &str, clean: impl Fn(&str) -> &str) -> Names {
    let mut names = Names::new();
    for entry in list.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        assert!(names.insert(clean(entry).to_owned()), "doppelt: {entry}");
    }
    names
}

fn handled() -> Names {
    let list = between(include_str!("lib.rs"), "generate_handler![", "]");
    entries(list, |e| e.trim_start_matches("commands::"))
}

fn in_manifest() -> Names {
    let list = between(include_str!("../build.rs"), ".commands(&[", "]");
    entries(list, |e| e.trim_matches('"'))
}

/// Freigegebene Kommandos in der Schreibweise des Handlers.
fn allowed() -> Names {
    let file: serde_json::Value =
        serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
    let permissions = file["permissions"].as_array().unwrap();
    permissions
        .iter()
        .filter_map(|p| p.as_str().unwrap().strip_prefix("allow-"))
        .map(|name| name.replace('-', "_"))
        .collect()
}

/// Namen, die der Code der Oberfläche `invoke` übergibt, ohne ihre Tests.
fn called() -> Names {
    let mut names = Names::new();
    collect_calls(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/app"),
        &mut names,
    );
    names
}

fn collect_calls(dir: &Path, names: &mut Names) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            collect_calls(&path, names);
        } else if file.ends_with(".ts") && !file.ends_with(".spec.ts") {
            let source = std::fs::read_to_string(&path).unwrap();
            names.extend(calls_in(&source, &path.display().to_string()));
        }
    }
}

/// `invoke("name", …)`, auch mit Typangabe oder Umbruch vor dem Namen.
fn calls_in(source: &str, file: &str) -> Vec<String> {
    source
        .match_indices("invoke")
        .filter_map(|(at, word)| {
            let before = source[..at].chars().next_back();
            let after = &source[at + word.len()..];
            let is_call = !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                && after.starts_with(['(', '<']);
            is_call.then_some(after)
        })
        .map(|after| {
            let name = after
                .split_once('(')
                .and_then(|(_, args)| args.trim_start().strip_prefix('"'))
                .and_then(|args| args.split_once('"'));
            name.unwrap_or_else(|| panic!("{file}: invoke ohne festen Namen"))
                .0
                .to_owned()
        })
        .collect()
}

fn assert_same(place: &str, names: &Names, handled: &Names) {
    let missing: Vec<_> = handled.difference(names).collect();
    let unknown: Vec<_> = names.difference(handled).collect();
    assert!(
        missing.is_empty() && unknown.is_empty(),
        "{place}: fehlt {missing:?}, nicht in lib.rs {unknown:?}"
    );
}

#[test]
fn every_command_is_listed_everywhere() {
    let handled = handled();
    assert!(!handled.is_empty());
    assert_same("build.rs", &in_manifest(), &handled);
    assert_same("capabilities/default.json", &allowed(), &handled);
    assert_same("Oberfläche", &called(), &handled);
}

#[test]
fn finds_calls_with_types_and_line_breaks() {
    let source = r#"
        import { invoke } from "@tauri-apps/api/core";
        /** Wandelt jede Ablehnung von `invoke`. */
        invoke("a", { id });
        return invoke<Record<string, Item[]>>(
          "b_c",
          payload,
        );
    "#;
    assert_eq!(calls_in(source, "test"), ["a", "b_c"]);
}
