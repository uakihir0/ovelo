#![allow(missing_docs)]
//! Dex runtime analysis/debugging example tool.

use ovelo_dex::DexFile;
use ovelo_dexrt::{Obj, Vm, V};

fn main() {
    let d0 = DexFile::parse(std::fs::read("/tmp/mfapk/classes.dex").unwrap()).unwrap();
    let d1 = DexFile::parse(std::fs::read("/tmp/mfapk/classes2.dex").unwrap()).unwrap();
    let mut vm = Vm::new(d0).unwrap();
    vm.add_dex(d1).unwrap();
    for name in ["y", "c", "d", "q", "x"] {
        let v = vm.get_static_named("Lw60;", name);
        println!("w60.{name} = {:?}", v);
        if let Some(V::Ref(h)) = v {
            match vm.heap.get(h) {
                Some(Obj::Array { data, elem }) => {
                    println!("  array elem={elem} len={} data={:?}", data.len(), data)
                }
                other => println!("  obj {other:?}"),
            }
        }
    }
}
