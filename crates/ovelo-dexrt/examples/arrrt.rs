#![allow(missing_docs)]
//! Probe: arr() string-array roundtrip — do elements survive as proper strings?
use ovelo_dex::testdex::{build, C};
use ovelo_dexrt::{Obj, V, Vm};

fn main() {
    let (bytes, _ix) = build(&[C {
        ext: false, class: "LD;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
    }]);
    let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
    let a = vm.intern_str("TLSv1.3");
    let b = vm.intern_str("TLSv1.2");
    let arr = vm.alloc_array("Ljava/lang/String;", vec![V::Ref(a), V::Ref(b)]);
    if let V::Ref(ah) = arr {
        if let Some(Obj::Array { data, elem }) = vm.heap().get(ah) {
            println!("elem={elem} len={}", data.len());
            for (i, v) in data.clone().iter().enumerate() {
                if let V::Ref(h) = v {
                    let sv = vm.heap().str_val(*h).map(|x| x.to_string());
                    println!("  [{i}] ref@{h:x} strval={:?}", sv);
                    match vm.call_virtual(*h, "toString", &[]) {
                        Ok(v2) => {
                            let s = match v2 { Some(V::Ref(h2)) => vm.heap().str_val(h2).map(|x| x.to_string()), _ => None };
                            println!("      toString -> {:?}", s);
                        }
                        Err(e) => println!("      toString ERR {:?}", e),
                    }
                }
            }
        }
    }
}
