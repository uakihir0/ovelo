#![allow(missing_docs)]
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut rdr = quick_xml::Reader::from_str(&text);
    let mut buf = Vec::new();
    let mut events = 0u32;
    let mut first_err = None;
    loop {
        match rdr.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Eof) => { println!("EOF events={events}"); break; }
            Ok(_) => events += 1,
            Err(e) => {
                if first_err.is_none() { first_err = Some(format!("{e} at event#{events} pos={}", rdr.error_position())); }
                println!("first error: {e} pos={} after {events} events", rdr.error_position());
                break;
            }
        }
        buf.clear();
    }
}
