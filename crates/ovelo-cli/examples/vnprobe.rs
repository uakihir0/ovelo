fn main() {
    let dir = std::env::var("HOME").unwrap() + "/.ovelo/store/apks";
    let mut n = 0; let mut withvn = 0;
    let mut sample: Vec<(String,String)> = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap().take(60) {
        let p = e.unwrap().path();
        let Ok(bytes) = std::fs::read(&p) else { continue };
        let Ok((_, ents)) = ovelo_apk::zip::parse_central_directory(&bytes, &Default::default()) else { continue };
        let Some(me) = ents.iter().find(|e| e.name == "AndroidManifest.xml") else { continue };
        let Ok(xml) = ovelo_apk::zip::read_entry(&bytes, me) else { continue };
        let Ok(info) = ovelo_apk::manifest::parse_manifest(&xml) else { continue };
        n += 1;
        if let Some(vn) = &info.version_name {
            withvn += 1;
            if sample.len() < 5 { sample.push((info.package.clone(), vn.clone())); }
        }
    }
    println!("versionName present: {withvn}/{n}");
    for (p,v) in sample { println!("  {p} = {v}"); }
}
