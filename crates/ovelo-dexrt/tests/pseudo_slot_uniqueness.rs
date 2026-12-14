//! Regression guard: pseudo-field constants share one flat key space per
//! object; two features picking the same slot silently corrupt each other's
//! state (observed: cursor/statement routing at MAX-33, popup/LocaleManager
//! at MAX-961/962, and view measurement aliasing view top coordinates at
//! 0xFFFD_FFE8). This test scans the jdk sources and asserts every named
//! constant occupies a distinct slot.

use std::collections::HashMap;
use std::path::Path;

#[test]
fn pseudo_slot_constants_are_unique() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<_> = std::fs::read_dir(root.join("jdk"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .collect();
    files.push(root.join("lib.rs"));
    let mut slots: HashMap<u64, Vec<String>> = HashMap::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        for line in src.lines() {
            let Some(pos) = line.find("const P_") else { continue };
            let rest = &line[pos + "const ".len()..];
            let Some(name_end) = rest.find(':') else { continue };
            let name = rest[..name_end].trim();
            if !name.chars().all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
                || !name.starts_with("P_")
            {
                continue;
            }
            let Some((_, expr)) = line.split_once('=') else { continue };
            let expr: String = expr
                .split(';')
                .next()
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '_')
                .collect();
            let value = if let Some(n) = expr
                .strip_prefix("u32::MAX-")
                .or_else(|| expr.strip_prefix("u32::MAXasu64-"))
                .and_then(|n| n.parse::<u64>().ok())
            {
                Some(u64::from(u32::MAX) - n)
            } else if let Some(hex) = expr.strip_prefix("0x") {
                u64::from_str_radix(hex, 16).ok()
            } else {
                expr.parse::<u64>().ok()
            };
            let Some(value) = value else { continue };
            slots.entry(value).or_default().push(name.to_string());
        }
    }
    // Same-name redefinitions in disjoint scopes (e.g. two functions in one
    // file both declaring `const P_DP_BUF ... = MAX - 1010`) are the SAME
    // logical slot, not a collision — only distinct names sharing a slot
    // corrupt each other.
    let mut collisions: Vec<_> = slots
        .iter()
        .filter(|(_, v)| {
            let distinct: std::collections::HashSet<_> = v.iter().collect();
            distinct.len() > 1
        })
        .collect();
    collisions.sort();
    assert!(
        collisions.is_empty(),
        "pseudo-slot collisions: {:?}",
        collisions
            .iter()
            .map(|(n, names)| format!("{n:#x}: {names:?}"))
            .collect::<Vec<_>>()
    );
}
