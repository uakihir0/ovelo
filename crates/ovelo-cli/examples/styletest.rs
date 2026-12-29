fn main() {
    let home = std::env::var("HOME").unwrap();
    let path = format!("{home}/.ovelo/store/apks/411b810bec14dec9efc2f92ad90775e1450ae303b343efa775b543a777f46fef");
    let bytes = std::fs::read(&path).unwrap();
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for (id, nm) in res.entry_names_iter() {
        if nm.contains("ListItem.TextBox") && res.type_name(id) == Some("style") {
            let o = res.style_item(id, 0x010100c4);
            eprintln!("{id:#x} {nm} orientation={:?}", o.map(|v| (v.data_type, v.data)));
        }
    }
}
