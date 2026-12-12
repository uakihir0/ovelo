use ovelo_dexrt::res::ApkResources;

fn main() {
    let bytes = std::fs::read("/Users/N3275/.ovelo/store/apks/6a89be96b5ec39f5e2b11bd61dc7031f4b88261b324ab13af5743fbc62f0cddb").unwrap();
    let res = ApkResources::open(bytes).unwrap();
    // fossify override colors — are they static dark?
    for name in ["you_dialog_background_color", "you_surface_color", "you_primary_color"] {
        if let Some(id) = res.typed_id_named(name, "color") {
            if let Some(ev) = res.entry_value(id) {
                println!("{name} {id:#x}: type={:#x} data={:#010x}", ev.data_type, ev.data);
            } else {
                println!("{name} {id:#x}: no direct entry (config-split?)");
            }
        } else {
            println!("{name}: not found");
        }
    }
    // the app theme chain — find AppTheme styles and their parents
    for name in ["AppTheme", "AppTheme.Base", "AppTheme.Base.System"] {
        if let Some(sid) = res.style_id_by_name(name) {
            let parent = res.style_parent(sid).unwrap_or(0);
            let pname = res.entry_name(parent).unwrap_or("?").to_string();
            println!("{name} ({sid:#x}) parent={parent:#x} {pname}");
        } else {
            println!("{name}: no style");
        }
    }
    // materialAlertDialogTheme overlay resolution: what does the AppTheme carry?
    let madt = res.attr_id_named("materialAlertDialogTheme").unwrap_or(0);
    println!("materialAlertDialogTheme attr={madt:#x}");
    if let Some(sid) = res.style_id_by_name("AppTheme.Base") {
        if let Some(ev) = res.style_item(sid, madt) {
            let tn = res.entry_name(ev.data).unwrap_or("?").to_string();
            println!("AppTheme.Base materialAlertDialogTheme: type={:#x} data={:#x} {tn}", ev.data_type, ev.data);
        } else {
            println!("AppTheme.Base: no materialAlertDialogTheme item");
        }
    }
}
