fn main() {
    let home = std::env::var("HOME").unwrap();
    let path = format!("{home}/.ovelo/store/apks/411b810bec14dec9efc2f92ad90775e1450ae303b343efa775b543a777f46fef");
    let bytes = std::fs::read(&path).unwrap();
    let res = ovelo_dexrt::res::ApkResources::open(bytes).expect("open");
    for id in [0x7f06011du32, 0x7f05018a, 0x7f080001] {
        let ev = res.entry_value(id);
        let nm = res.entry_name(id).unwrap_or("?");
        let ty = res.type_name(id).unwrap_or("?");
        eprintln!("{id:#x} {ty}/{nm} -> {:?}", ev.map(|v| (v.data_type, v.data, v.string.clone())));
    }
}
