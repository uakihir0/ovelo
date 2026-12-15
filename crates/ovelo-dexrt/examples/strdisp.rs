#![allow(missing_docs)]
//! Probe: does virtual dispatch on interned strings work?
use ovelo_dex::testdex::{build, C};
use ovelo_dexrt::Vm;

fn main() {
    let (bytes, _ix) = build(&[C {
        ext: false,
        class: "LD;",
        sup: None,
        ifaces: &[],
        sfields: &[],
        ifields: &[],
        methods: vec![],
    }]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let h1 = vm.intern_str("TLSv1.3");
    println!("interned h1={h1:x}");
    println!("class_of(h1) = {:?}", vm.heap().class_of(h1));
    match vm.call_virtual(h1, "toString", &[]) {
        Ok(v) => {
            let s = match v {
                Some(ovelo_dexrt::V::Ref(h)) => vm.heap().str_val(h).map(|x| x.to_string()),
                _ => None,
            };
            println!("call_virtual toString OK: {:?}", s);
        }
        Err(e) => println!("call_virtual toString ERR: {:?}", e),
    }
    match vm.call_virtual(h1, "hashCode", &[]) {
        Ok(v) => println!("call_virtual hashCode OK: {:?}", v),
        Err(e) => println!("call_virtual hashCode ERR: {:?}", e),
    }
    match vm.call_virtual(h1, "length", &[]) {
        Ok(v) => println!("call_virtual length OK: {:?}", v),
        Err(e) => println!("call_virtual length ERR: {:?}", e),
    }
}
