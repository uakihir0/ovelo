use ovelo_dexrt::res::ApkResources;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let blob = std::fs::read(&args[1]).unwrap();
    let id = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
    let res = ApkResources::open(blob).unwrap();
    match res.document(id) {
        Some(doc) => {
            for el in doc.iter() {
                let mut line = format!("{}{} d{}", "  ".repeat(el.depth as usize), el.name, el.depth);
                for a in &el.attrs {
                    line.push_str(&format!(" {}={:?}", a.name, a.value));
                }
                println!("{}", &line[..line.len().min(200)]);
            }
        }
        None => println!("no document for {id:#x}"),
    }
    println!("name: {:?}", res.resource_name(id));
}
