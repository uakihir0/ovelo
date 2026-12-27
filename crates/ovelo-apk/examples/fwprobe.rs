//! Probe framework resource resolution inside an apk or framework blob.

fn main() {
    let data = std::fs::read("/tmp/fwjar/resources.arsc").expect("read");
    let pkgs = ovelo_apk::parse_arsc(&data).expect("parse");
    for pkg in &pkgs {
        for t in &pkg.types {
            if t.name != "style" { continue; }
            for e in &t.entries {
                if (e.res_id == 0x010302d3 || (0x01030258..=0x01030270).contains(&e.res_id))
                    && (e.config == "default" || e.config.contains("v")) {
                        println!("{:#x} {} cfg={} parent={:#x} items={}", e.res_id, e.key, e.config, e.parent, e.items.len());
                    }
            }
        }
    }
}
