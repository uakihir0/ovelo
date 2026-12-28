#![allow(missing_docs)]
use ovelo_apk::zip::{parse_central_directory, read_entry};
use ovelo_dex::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let mut hits = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        let path = ent.path();
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok((_cd, ents)) = parse_central_directory(&bytes, &Default::default()) else { continue };
        let mut uses_pull = false;
        let mut uses_sax = false;
        for e in &ents {
            if !e.name.starts_with("classes") || !e.name.ends_with(".dex") { continue; }
            let Ok(buf) = read_entry(&bytes, e) else { continue };
            let Ok(dex) = DexFile::parse(buf) else { continue };
            if matches!(dex.type_index_of("Lorg/xmlpull/v1/XmlPullParser;"), Ok(Some(_))) { uses_pull = true; }
            if matches!(dex.type_index_of("Lorg/xml/sax/ContentHandler;"), Ok(Some(_))) { uses_sax = true; }
            if uses_pull && uses_sax { break; }
        }
        if uses_pull || uses_sax {
            let hash = ent.file_name().to_string_lossy().to_string();
            hits.push(format!("{hash} pull={uses_pull} sax={uses_sax}"));
        }
    }
    println!("{}", hits.len());
    for h in hits { println!("{h}"); }
}
