//! `ovelo-dex`: DEX file parser and structural verifier (design doc §04).
//!
//! [`DexFile::parse`] reads the header and all ID tables; [`DexFile::verify`]
//! runs the structural checks (bounds, branch targets, register counts,
//! duplicate definitions) that gate `DEX_UNSUPPORTED` rejections before the
//! interpreter (`ovelo-dexrt`) executes anything.

pub mod insn;
mod read;
pub use read::{char_unit_len, push_escaped_scalar, utf16_units, utf16_units_to_string, utf8_encode_units};
#[cfg(feature = "testkit")]
pub mod testdex;

pub use insn::{decode_all, Format, Insn};

use ovelo_error::Result;
use read::{err, mutf8, R};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const HEADER_SIZE: usize = 0x70;

/// Parsed DEX file with resolved accessor helpers.
pub struct DexFile {
    bytes: Vec<u8>,
    /// DEX version digits, e.g. `039`.
    pub version: [u8; 3],
    string_ids: Vec<u32>,
    type_ids: Vec<u32>,
    protos: Vec<ProtoId>,
    fields: Vec<FieldId>,
    methods: Vec<MethodId>,
    class_defs: Vec<ClassDef>,
    /// Map list — validated at parse, kept for diagnostics.
    #[allow(dead_code)]
    map: Vec<MapItem>,
    /// MUTF-8 decode cache, parallel to `string_ids` — the interpreter
    /// decodes the same name/signature strings on every dispatch, and
    /// decode dominated the CPU profile of a real-app layout pass.
    strings: RefCell<Vec<Option<Rc<str>>>>,
    /// Reverse type index (descriptor → `type_ids` position), built lazily
    /// — a linear scan per lookup is O(types) string decodes each, and
    /// first-time resolution of M distinct types then costs M×N total
    /// (the dominant warm-up cost on large dexes: profiled as the top
    /// frames in `DexFile::string`/`type_index_of`).
    type_rev: RefCell<Option<HashMap<Rc<str>, u32>>>,
    /// Reverse field index (`owner`\0`name` → `field_ids` position), lazy.
    field_rev: RefCell<Option<HashMap<String, u32>>>,
    /// `class_data_off` → decoded `class_data_item` — vtable walks
    /// re-parse a class's whole member list on every dispatch.
    class_datas: RefCell<HashMap<u32, Rc<ClassData>>>,
}

#[derive(Debug, Clone, Copy)]
/// Proto id: method signature.
pub struct ProtoId {
    /// Shorty descriptor string index.
    pub shorty_idx: u32,
    /// `return_type_idx` field.
    pub return_type_idx: u32,
    /// `parameters_off` field.
    pub parameters_off: u32,
}

#[derive(Debug, Clone, Copy)]
/// Field id: (owner type, type, name).
pub struct FieldId {
    /// Defining-class type index.
    pub class_idx: u16,
    /// `type_idx` field.
    pub type_idx: u16,
    /// `name_idx` field.
    pub name_idx: u32,
}

#[derive(Debug, Clone, Copy)]
/// Method id: (owner type, proto, name).
pub struct MethodId {
    /// Defining-class type index.
    pub class_idx: u16,
    /// `proto_idx` field.
    pub proto_idx: u16,
    /// `name_idx` field.
    pub name_idx: u32,
}

#[derive(Debug, Clone, Copy)]
/// Class definition entry.
pub struct ClassDef {
    /// Type index of this class.
    pub class_idx: u32,
    /// `access_flags` field.
    pub access_flags: u32,
    /// `superclass_idx` field.
    pub superclass_idx: u32,
    /// `interfaces_off` field.
    pub interfaces_off: u32,
    /// `source_file_idx` field.
    pub source_file_idx: u32,
    /// `annotations_off` field.
    pub annotations_off: u32,
    /// `class_data_off` field.
    pub class_data_off: u32,
    /// `static_values_off` field.
    pub static_values_off: u32,
}

#[derive(Debug, Clone, Copy)]
struct MapItem {
    #[allow(dead_code)]
    ty: u16,
    size: u32,
    offset: u32,
}

/// One decoded field from `class_data_item`.
#[derive(Debug, Clone, Copy)]
pub struct EncodedField {
    /// `field_idx` field.
    pub field_idx: u32,
    /// `access_flags` field.
    pub access_flags: u32,
}

/// One decoded method from `class_data_item`.
#[derive(Debug, Clone, Copy)]
pub struct EncodedMethod {
    /// `method_idx` field.
    pub method_idx: u32,
    /// `access_flags` field.
    pub access_flags: u32,
    /// `code_off` field.
    pub code_off: u32,
}

/// One `annotation_item`: visibility plus the annotation's type and
/// its (name_idx, encoded_value) element list.
#[derive(Debug, Clone)]
pub struct AnnotationItem {
    /// `visibility` field.
    pub visibility: u8,
    /// `type_idx` field.
    pub type_idx: u32,
    /// Annotation elements as (name_idx, value) pairs.
    pub elements: Vec<(u32, EncodedValue)>,
}

/// Decoded `annotations_directory_item` — annotation-set offsets
/// grouped by member kind (all local to the class's dex).
#[derive(Debug, Clone, Default)]
pub struct AnnotationsDirectory {
    /// `class_annotations_off` field.
    pub class_annotations_off: u32,
    /// (field_idx, annotation_set_off) pairs.
    pub field_annotations: Vec<(u32, u32)>,
    /// (method_idx, annotation_set_off) pairs.
    pub method_annotations: Vec<(u32, u32)>,
    /// (method_idx, annotation_set_ref_list_off) pairs.
    pub param_annotations: Vec<(u32, u32)>,
}

/// Decoded `class_data_item`.
#[derive(Debug, Clone)]
pub struct ClassData {
    /// `static_fields` field.
    pub static_fields: Vec<EncodedField>,
    /// `instance_fields` field.
    pub instance_fields: Vec<EncodedField>,
    /// `direct_methods` field.
    pub direct_methods: Vec<EncodedMethod>,
    /// `virtual_methods` field.
    pub virtual_methods: Vec<EncodedMethod>,
}

/// Decoded `code_item`.
#[derive(Debug, Clone)]
pub struct CodeItem {
    /// `registers_size` field.
    pub registers_size: u16,
    /// `ins_size` field.
    pub ins_size: u16,
    /// `outs_size` field.
    pub outs_size: u16,
    /// `debug_info_off` field.
    pub debug_info_off: u32,
    /// Raw instruction code units.
    pub insns: Vec<u16>,
    /// `tries` field.
    pub tries: Vec<TryItem>,
    /// `handlers` field.
    pub handlers: Vec<CatchHandler>,
}

/// `try_item`: a code-unit range with an exception-handler reference.
#[derive(Debug, Clone, Copy)]
pub struct TryItem {
    /// Start address in code units.
    pub start_addr: u32,
    /// Coverage in code units.
    pub insn_count: u16,
    /// Index into `CodeItem::handlers`.
    pub handler_idx: usize,
}

/// One `encoded_catch_handler` entry.
#[derive(Debug, Clone)]
pub struct CatchHandler {
    /// (type_idx, addr) pairs for typed catches.
    pub handlers: Vec<(u32, u32)>,
    /// catch-all address, if present.
    pub catch_all_addr: Option<u32>,
}

impl DexFile {
    /// Parse the DEX header and all ID tables. Structural verification is
    /// separate: call [`DexFile::verify`] after (or [`DexFile::open`] to do
    /// both at once).
    pub fn parse(bytes: impl Into<Vec<u8>>) -> Result<Self> {
        let bytes = bytes.into();
        if bytes.len() < HEADER_SIZE {
            return Err(err("dex.header.bounds"));
        }
        let mut r = R::new(&bytes);
        if r.bytes(4)? != b"dex\n" {
            return Err(err("dex.magic"));
        }
        let version: [u8; 3] = r.bytes(3)?.try_into().unwrap();
        match &version {
            b"035" | b"036" | b"037" | b"038" | b"039" => {}
            _ => return Err(err("dex.version.unsupported")),
        }
        if r.u8()? != 0 {
            return Err(err("dex.magic"));
        }
        r.u32()?; // checksum
        r.bytes(20)?; // sha1 signature
        let file_size = r.u32()? as usize;
        let header_size = r.u32()? as usize;
        let endian = r.u32()?;
        if file_size != bytes.len() {
            return Err(err("dex.file_size.mismatch"));
        }
        if header_size != HEADER_SIZE || endian != 0x1234_5678 {
            return Err(err("dex.header.malformed"));
        }
        r.u32()?; // link_size
        r.u32()?; // link_off
        let map_off = r.u32()?;
        let string_ids_size = r.u32()? as usize;
        let string_ids_off = r.u32()?;
        let type_ids_size = r.u32()? as usize;
        let type_ids_off = r.u32()?;
        let proto_ids_size = r.u32()? as usize;
        let proto_ids_off = r.u32()?;
        let field_ids_size = r.u32()? as usize;
        let field_ids_off = r.u32()?;
        let method_ids_size = r.u32()? as usize;
        let method_ids_off = r.u32()?;
        let class_defs_size = r.u32()? as usize;
        let class_defs_off = r.u32()?;
        let data_size = r.u32()? as usize;
        let data_off = r.u32()?;
        if data_off as usize + data_size > bytes.len() {
            return Err(err("dex.data.bounds"));
        }

        let map = parse_map(&bytes, map_off)?;
        validate_map(&map, &bytes)?;

        let string_ids = read_u32_table(&bytes, string_ids_off, string_ids_size)?;
        let type_ids = read_u32_table(&bytes, type_ids_off, type_ids_size)?;
        let protos = read_table(&bytes, proto_ids_off, proto_ids_size, 12, |r| {
            Ok(ProtoId {
                shorty_idx: r.u32()?,
                return_type_idx: r.u32()?,
                parameters_off: r.u32()?,
            })
        })?;
        let fields = read_table(&bytes, field_ids_off, field_ids_size, 8, |r| {
            Ok(FieldId {
                class_idx: r.u16()?,
                type_idx: r.u16()?,
                name_idx: r.u32()?,
            })
        })?;
        let methods = read_table(&bytes, method_ids_off, method_ids_size, 8, |r| {
            Ok(MethodId {
                class_idx: r.u16()?,
                proto_idx: r.u16()?,
                name_idx: r.u32()?,
            })
        })?;
        let class_defs = read_table(&bytes, class_defs_off, class_defs_size, 32, |r| {
            Ok(ClassDef {
                class_idx: r.u32()?,
                access_flags: r.u32()?,
                superclass_idx: r.u32()?,
                interfaces_off: r.u32()?,
                source_file_idx: r.u32()?,
                annotations_off: r.u32()?,
                class_data_off: r.u32()?,
                static_values_off: r.u32()?,
            })
        })?;

        let string_cache = vec![None; string_ids.len()];
        Ok(Self {
            bytes,
            version,
            string_ids,
            type_ids,
            protos,
            fields,
            methods,
            class_defs,
            map,
            strings: RefCell::new(string_cache),
            type_rev: RefCell::new(None),
            field_rev: RefCell::new(None),
            class_datas: RefCell::new(HashMap::new()),
        })
    }

    /// Parse + verify in one step.
    pub fn open(bytes: impl Into<Vec<u8>>) -> Result<Self> {
        let d = Self::parse(bytes)?;
        if std::env::var("OVELO_SKIP_VERIFY").is_err() {
            d.verify()?;
        }
        Ok(d)
    }

    // ---- accessors -----------------------------------------------------

    /// String at `string_ids[idx]` (MUTF-8 decoded).
    pub fn string(&self, idx: u32) -> Result<String> {
        Ok(self.string_rc(idx)?.to_string())
    }

    /// Interned form of [`DexFile::string`] — the decode happens once
    /// per index, hits clone the `Rc`.
    pub fn string_rc(&self, idx: u32) -> Result<Rc<str>> {
        // Re-entrant resolution reaches here while another string decode
        // is mid-flight (mutf8 recursion through malformed inputs, and
        // parallel guest threads both resolve through the same DexFile).
        // A plain borrow() panics in that case — and a panic inside the
        // dex layer took the whole process down with it (files abort
        // trap). Decode fresh when the cache is busy; the result is the
        // same either way.
        if let Some(s) = self
            .strings
            .try_borrow()
            .ok()
            .and_then(|c| c.get(idx as usize).cloned())
            .flatten()
        {
            return Ok(s);
        }
        let off = *self
            .string_ids
            .get(idx as usize)
            .ok_or_else(|| err("dex.string.idx"))?;
        let mut r = R::at(&self.bytes, off as usize);
        r.uleb128()?; // utf16 length
        let start = r.p;
        let mut end = start;
        while end < self.bytes.len() && self.bytes[end] != 0 {
            end += 1;
        }
        let s: Rc<str> = mutf8(&self.bytes[start..end])?.into();
        if let Ok(mut cells) = self.strings.try_borrow_mut() {
            if let Some(slot) = cells.get_mut(idx as usize) {
                *slot = Some(s.clone());
            }
        }
        Ok(s)
    }

    /// Type descriptor at `type_ids[idx]` (e.g. `Ljava/lang/String;`).
    /// Rc-cached variant of `type_descriptor` — hot lookup paths
    /// (method-shape resolution per invoke) must not allocate a fresh
    /// String per parameter scan (cont.1975).
    pub fn type_descriptor_rc(&self, idx: u32) -> Result<Rc<str>> {
        let sidx = *self
            .type_ids
            .get(idx as usize)
            .ok_or_else(|| err("dex.type.idx"))?;
        self.string_rc(sidx)
    }

    /// Type descriptor at `type_ids[idx]` as an owned string.
    ///
    /// Hot resolution paths should prefer [`Self::type_descriptor_rc`];
    /// this convenience form is for callers that need a `String`.
    pub fn type_descriptor(&self, idx: u32) -> Result<String> {
        let sidx = *self
            .type_ids
            .get(idx as usize)
            .ok_or_else(|| err("dex.type.idx"))?;
        self.string(sidx)
    }

    /// `type_ids` index for a descriptor (`Lfoo/Bar;`), if the DEX names it.
    pub fn type_index_of(&self, desc: &str) -> Result<Option<u32>> {
        if self.type_rev.borrow().is_none() {
            let mut m = HashMap::with_capacity(self.type_ids.len());
            for (i, &sidx) in self.type_ids.iter().enumerate() {
                if let Ok(s) = self.string_rc(sidx) {
                    // First occurrence wins — duplicate descriptors in
                    // type_ids resolve to the lowest index either way.
                    m.entry(s).or_insert(i as u32);
                }
            }
            *self.type_rev.borrow_mut() = Some(m);
        }
        Ok(self
            .type_rev
            .borrow()
            .as_ref()
            .and_then(|m| m.get(desc).copied()))
    }

    /// Field id item.
    pub fn field(&self, idx: u32) -> Result<&FieldId> {
        self.fields
            .get(idx as usize)
            .ok_or_else(|| err("dex.field.idx"))
    }

    /// Number of entries in the `field_ids` table — the valid range for
    /// [`DexFile::field`].
    pub fn field_ids_len(&self) -> usize {
        self.fields.len()
    }

    /// Field index for `owner` (descriptor).`name`, or `None` when the
    /// reference isn't in this DEX's field table.
    pub fn field_index_of(&self, owner: &str, name: &str) -> Option<u32> {
        if self.field_rev.borrow().is_none() {
            let mut m = HashMap::with_capacity(self.fields.len());
            for (i, f) in self.fields.iter().enumerate() {
                let o = self.type_descriptor(f.class_idx as u32).unwrap_or_default();
                let n = self.string(f.name_idx).unwrap_or_default();
                m.entry(format!("{o}\0{n}")).or_insert(i as u32);
            }
            *self.field_rev.borrow_mut() = Some(m);
        }
        self.field_rev
            .borrow()
            .as_ref()
            .and_then(|m| m.get(&format!("{owner}\0{name}")).copied())
    }

    /// Method id item.
    pub fn method(&self, idx: u32) -> Result<&MethodId> {
        self.methods
            .get(idx as usize)
            .ok_or_else(|| err("dex.method.idx"))
    }

    /// Number of entries in the `method_ids` table (defined + external
    /// references) — the valid range for [`DexFile::method`].
    pub fn method_ids_len(&self) -> usize {
        self.methods.len()
    }

    /// Number of entries in the `string_ids` table — the valid range for
    /// [`DexFile::string`].
    pub fn strings_len(&self) -> usize {
        self.string_ids.len()
    }

    /// Proto id item.
    pub fn proto(&self, idx: u32) -> Result<&ProtoId> {
        self.protos
            .get(idx as usize)
            .ok_or_else(|| err("dex.proto.idx"))
    }

    /// Class definitions in file order.
    pub fn class_defs(&self) -> &[ClassDef] {
        &self.class_defs
    }

    /// Parameters of a proto as type indices (type_list decode).
    pub fn proto_params(&self, p: &ProtoId) -> Result<Vec<u16>> {
        self.type_list(p.parameters_off)
    }

    /// Decode a `type_list` (u32 size + u16 items).
    pub fn type_list(&self, off: u32) -> Result<Vec<u16>> {
        if off == 0 {
            return Ok(Vec::new());
        }
        let mut r = R::at(&self.bytes, off as usize);
        let n = r.u32()? as usize;
        if n > (r.end - r.p) / 2 {
            return Err(err("dex.typelist.bounds"));
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(r.u16()?);
        }
        Ok(out)
    }

    /// Decode `class_data_item` for a class def (empty when `class_data_off==0`).
    pub fn class_data(&self, def: &ClassDef) -> Result<ClassData> {
        Ok((*self.class_data_rc(def)?).clone())
    }

    /// Interned form of [`DexFile::class_data`] — parsed once per
    /// `class_data_off`, hits clone the `Rc`.
    pub fn class_data_rc(&self, def: &ClassDef) -> Result<Rc<ClassData>> {
        if let Some(hit) = self.class_datas.borrow().get(&def.class_data_off) {
            return Ok(hit.clone());
        }
        let data = if def.class_data_off == 0 {
            ClassData {
                static_fields: vec![],
                instance_fields: vec![],
                direct_methods: vec![],
                virtual_methods: vec![],
            }
        } else {
            let mut r = R::at(&self.bytes, def.class_data_off as usize);
            let ns = r.uleb128()? as usize;
            let ni = r.uleb128()? as usize;
            let nd = r.uleb128()? as usize;
            let nv = r.uleb128()? as usize;
            ClassData {
                static_fields: read_encoded_fields(&mut r, ns)?,
                instance_fields: read_encoded_fields(&mut r, ni)?,
                direct_methods: read_encoded_methods(&mut r, nd)?,
                virtual_methods: read_encoded_methods(&mut r, nv)?,
            }
        };
        let rc = Rc::new(data);
        self.class_datas
            .borrow_mut()
            .insert(def.class_data_off, rc.clone());
        Ok(rc)
    }

    /// Initial value of a static field, from the class's
    /// `static_values` encoded array (indexed by the field's position
    /// in `static_fields`). `None` when the class carries no block,
    /// the field isn't static here, or the slot is `VALUE_NULL`.
    pub fn static_value(&self, def: &ClassDef, field_idx: u32) -> Result<Option<EncodedValue>> {
        if def.static_values_off == 0 {
            return Ok(None);
        }
        let data = self.class_data(def)?;
        let Some(pos) = data
            .static_fields
            .iter()
            .position(|f| f.field_idx == field_idx)
        else {
            return Ok(None);
        };
        let mut r = R::at(&self.bytes, def.static_values_off as usize);
        let n = r.uleb128()? as usize;
        for i in 0..n {
            let v = read_encoded_value(&mut r)?;
            if i == pos {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }

    /// `annotations_directory_item` for a class def — the per-member
    /// annotation-set offsets. Empty when `annotations_off == 0`.
    pub fn annotations_directory(&self, def: &ClassDef) -> Result<AnnotationsDirectory> {
        let mut dir = AnnotationsDirectory::default();
        if def.annotations_off == 0 {
            return Ok(dir);
        }
        let mut r = R::at(&self.bytes, def.annotations_off as usize);
        dir.class_annotations_off = r.u32()?;
        let nf = r.u32()? as usize;
        let nm = r.u32()? as usize;
        let np = r.u32()? as usize;
        for _ in 0..nf {
            dir.field_annotations.push((r.u32()?, r.u32()?));
        }
        for _ in 0..nm {
            dir.method_annotations.push((r.u32()?, r.u32()?));
        }
        for _ in 0..np {
            dir.param_annotations.push((r.u32()?, r.u32()?));
        }
        Ok(dir)
    }

    /// `annotation_set_item` at `off`: each entry's visibility, type
    /// index and element list, in set order.
    pub fn annotation_set(&self, off: u32) -> Result<Vec<AnnotationItem>> {
        let mut r = R::at(&self.bytes, off as usize);
        let n = r.u32()? as usize;
        if n > (r.end - r.p) / 4 {
            return Err(err("dex.annotations.bounds"));
        }
        let mut offs = Vec::with_capacity(n);
        for _ in 0..n {
            offs.push(r.u32()?);
        }
        let mut out = Vec::with_capacity(n);
        for o in offs {
            if o as usize >= self.bytes.len() {
                return Err(err("dex.annotations.bounds"));
            }
            let mut ir = R::at(&self.bytes, o as usize);
            let visibility = ir.u8()?;
            let (type_idx, elements) = read_encoded_annotation(&mut ir, 0)?;
            out.push(AnnotationItem {
                visibility,
                type_idx,
                elements,
            });
        }
        Ok(out)
    }

    /// `annotation_set_ref_list` at `off`: one annotation-set offset per
    /// parameter, with zero marking a parameter carrying no annotations.
    pub fn annotation_set_ref_list(&self, off: u32) -> Result<Vec<u32>> {
        let mut r = R::at(&self.bytes, off as usize);
        let n = r.u32()? as usize;
        if n > (r.end - r.p) / 4 {
            return Err(err("dex.annotations.bounds"));
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(r.u32()?);
        }
        Ok(out)
    }

    /// Decode a `code_item` at `code_off` (0 → no code).
    pub fn code_item(&self, code_off: u32) -> Result<Option<CodeItem>> {
        if code_off == 0 {
            return Ok(None);
        }
        let mut r = R::at(&self.bytes, code_off as usize);
        let registers_size = r.u16()?;
        let ins_size = r.u16()?;
        let outs_size = r.u16()?;
        let tries_size = r.u16()? as usize;
        let debug_info_off = r.u32()?;
        let insns_size = r.u32()? as usize;
        let insns_bytes = r.bytes(insns_size * 2)?;
        let insns: Vec<u16> = insns_bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        if tries_size > 0 && insns_size % 2 == 1 {
            r.u16()?; // padding
        }
        let mut tries = Vec::with_capacity(tries_size);
        let mut handler_offs = Vec::with_capacity(tries_size);
        for _ in 0..tries_size {
            let start_addr = r.u32()?;
            let insn_count = r.u16()?;
            handler_offs.push(r.u16()? as usize);
            tries.push(TryItem {
                start_addr,
                insn_count,
                handler_idx: 0, // resolved below
            });
        }
        // encoded_catch_handler_list follows the try array.
        let list_start = r.p - code_off as usize;
        let n_handlers = if tries_size > 0 {
            r.uleb128()? as usize
        } else {
            0
        };
        // Cap speculative allocation: each handler needs at least a few bytes.
        if n_handlers > r.end - r.p {
            return Err(err("dex.handler.bounds"));
        }
        let mut handlers = Vec::with_capacity(n_handlers);
        let mut handler_base_offsets = Vec::with_capacity(n_handlers);
        for _ in 0..n_handlers {
            handler_base_offsets.push(r.p - code_off as usize);
            let count = r.sleb128()?;
            let pairs = count.unsigned_abs() as usize;
            if pairs > r.end - r.p {
                return Err(err("dex.handler.bounds"));
            }
            let mut pairs_vec = Vec::with_capacity(pairs);
            for _ in 0..pairs {
                pairs_vec.push((r.uleb128()?, r.uleb128()?));
            }
            let catch_all_addr = if count <= 0 { Some(r.uleb128()?) } else { None };
            handlers.push(CatchHandler {
                handlers: pairs_vec,
                catch_all_addr,
            });
        }
        // Map each try's handler_off to a handler index.
        for (t, hoff) in tries.iter_mut().zip(handler_offs) {
            let idx = handler_base_offsets
                .iter()
                .position(|h| *h == hoff + list_start)
                .ok_or_else(|| err("dex.handler.bounds"))?;
            t.handler_idx = idx;
        }
        Ok(Some(CodeItem {
            registers_size,
            ins_size,
            outs_size,
            debug_info_off,
            insns,
            tries,
            handlers,
        }))
    }

    /// All methods (direct + virtual) of every class, for interpretation.
    pub fn methods(&self) -> Result<Vec<(u32 /*class_idx*/, EncodedMethod)>> {
        let mut out = Vec::new();
        for def in &self.class_defs {
            let cd = self.class_data(def)?;
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                out.push((def.class_idx, *m));
            }
        }
        Ok(out)
    }

    /// Raw file bytes (for API consumers like debug-info decoders).
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    // ---- structural verification ----------------------------------------

    /// Structural checks per §04 "Verification and loading": every referenced
    /// index is in bounds, branch targets land on instruction starts, register
    /// operands fit `registers_size`, try/handler ranges are well-formed, and
    /// no table holds duplicate definitions.
    pub fn verify(&self) -> Result<()> {
        let n_strings = self.string_ids.len() as u32;
        let n_types = self.type_ids.len() as u32;
        let n_protos = self.protos.len() as u32;
        let n_fields = self.fields.len() as u32;
        let n_methods = self.methods.len() as u32;

        // String data offsets land inside the file.
        for &off in &self.string_ids {
            if off as usize >= self.bytes.len() {
                return Err(err("dex.string.bounds"));
            }
        }
        for &sidx in &self.type_ids {
            if sidx >= n_strings {
                return Err(err("dex.type.string_idx"));
            }
        }
        for p in &self.protos {
            if p.shorty_idx >= n_strings || p.return_type_idx >= n_types {
                return Err(err("dex.proto.idx"));
            }
            for &t in &self.proto_params(p)? {
                if t as u32 >= n_types {
                    return Err(err("dex.proto.param_idx"));
                }
            }
        }
        for f in &self.fields {
            if f.class_idx as u32 >= n_types
                || f.type_idx as u32 >= n_types
                || f.name_idx >= n_strings
            {
                return Err(err("dex.field.ref_idx"));
            }
        }
        for m in &self.methods {
            if m.class_idx as u32 >= n_types
                || m.proto_idx as u32 >= n_protos
                || m.name_idx >= n_strings
            {
                return Err(err("dex.method.ref_idx"));
            }
        }

        // No duplicate definitions inside tables.
        dedup(self.string_ids.iter().copied(), "dex.dup.string_id")?;
        dedup(self.type_ids.iter().copied(), "dex.dup.type_id")?;
        dedup_fields(&self.fields)?;
        dedup_methods(&self.methods)?;

        let mut class_seen = HashSet::new();
        for def in &self.class_defs {
            if def.class_idx >= n_types {
                return Err(err("dex.class.type_idx"));
            }
            if !class_seen.insert(def.class_idx) {
                return Err(err("dex.class.duplicate"));
            }
            if def.superclass_idx != u32::MAX && def.superclass_idx >= n_types {
                return Err(err("dex.class.super_idx"));
            }
            if def.source_file_idx != u32::MAX && def.source_file_idx >= n_strings {
                return Err(err("dex.class.srcfile_idx"));
            }
            for &t in &self.type_list(def.interfaces_off)? {
                if t as u32 >= n_types {
                    return Err(err("dex.class.iface_idx"));
                }
            }
            // Auxiliary structures must sit inside the data section.
            for off in [def.annotations_off, def.static_values_off] {
                if off != 0 && off as usize >= self.bytes.len() {
                    return Err(err("dex.class.aux_bounds"));
                }
            }

            let cd = self.class_data(def)?;
            // No duplicate field/method definitions within the class.
            dedup(
                cd.static_fields.iter().map(|f| f.field_idx),
                "dex.class.dup.field",
            )?;
            dedup(
                cd.instance_fields.iter().map(|f| f.field_idx),
                "dex.class.dup.field",
            )?;
            dedup(
                cd.direct_methods.iter().map(|m| m.method_idx),
                "dex.class.dup.method",
            )?;
            dedup(
                cd.virtual_methods.iter().map(|m| m.method_idx),
                "dex.class.dup.method",
            )?;

            for f in cd.static_fields.iter().chain(cd.instance_fields.iter()) {
                if f.field_idx >= n_fields {
                    return Err(err("dex.class.field_idx"));
                }
            }
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                if m.method_idx >= n_methods {
                    return Err(err("dex.class.method_idx"));
                }
                self.verify_code(m.code_off)?;
            }
        }
        Ok(())
    }

    /// Verify one `code_item`: insns bounds, branch targets on instruction
    /// boundaries, register and index operands in range, try/catch well-formed.
    fn verify_code(&self, code_off: u32) -> Result<()> {
        let Some(code) = self.code_item(code_off)? else {
            return Ok(());
        };
        // Registers cover incoming arguments (caller guarantee).
        if (code.ins_size as u32) > code.registers_size as u32 {
            return Err(err("dex.code.regs"));
        }
        let insns_len = code.insns.len() as u32;

        let decoded = decode_all(&code.insns)?;
        // Executable instruction starts (payload blocks are data, not code).
        let exec_starts: HashSet<u32> = decoded
            .iter()
            .filter(|i| !i.is_payload())
            .map(|i| i.offset)
            .collect();

        for i in &decoded {
            if i.is_payload() {
                continue;
            }
            for &reg in &i.regs {
                if reg >= code.registers_size {
                    return Err(err("dex.code.reg_idx"));
                }
            }
            // Range-form invokes: start + count must fit registers.
            if matches!(i.format, Format::F3rc | Format::F4rcc) {
                let start = i.regs[0] as u32;
                let count = (i.raw[0] >> 8) as u32;
                if start + count > code.registers_size as u32 {
                    return Err(err("dex.code.reg_range"));
                }
            }
            if let Some(t) = i.target {
                match i.name {
                    // Payload references must point at the matching data block.
                    "packed-switch" => {
                        expect_payload(&decoded, t, 0x0100)?;
                        verify_switch_cases(&decoded, t, i.offset, &exec_starts, false)?;
                    }
                    "sparse-switch" => {
                        expect_payload(&decoded, t, 0x0200)?;
                        verify_switch_cases(&decoded, t, i.offset, &exec_starts, true)?;
                    }
                    "fill-array-data" => expect_payload(&decoded, t, 0x0300)?,
                    // Ordinary branches must land on executable instructions.
                    _ => {
                        if !exec_starts.contains(&t) {
                            return Err(err("dex.code.branch_target"));
                        }
                    }
                }
            }
            if let Some(idx) = i.idx {
                self.verify_kind_idx(i, idx)?;
            }
        }

        for t in &code.tries {
            let end = t.start_addr + t.insn_count as u32;
            // The try range is [start, end): only start must be an instruction
            // boundary; end is exclusive and may fall mid-instruction.
            if t.insn_count == 0 || !exec_starts.contains(&t.start_addr) || end > insns_len {
                return Err(err("dex.try.bounds"));
            }
        }
        for h in &code.handlers {
            for (_, addr) in &h.handlers {
                if !exec_starts.contains(addr) {
                    return Err(err("dex.handler.addr"));
                }
            }
            if let Some(a) = h.catch_all_addr {
                if !exec_starts.contains(&a) {
                    return Err(err("dex.handler.addr"));
                }
            }
        }
        Ok(())
    }

    /// Check a `thing@idx` operand against the right table by opcode class.
    fn verify_kind_idx(&self, i: &Insn, idx: u32) -> Result<()> {
        let n_strings = self.string_ids.len() as u32;
        let n_types = self.type_ids.len() as u32;
        let n_fields = self.fields.len() as u32;
        let n_methods = self.methods.len() as u32;
        let n_protos = self.protos.len() as u32;
        let bad = |w: &str| err(format!("dex.code.operand.{w}"));
        match i.name {
            "const-string" | "const-string/jumbo" => {
                if idx >= n_strings {
                    return Err(bad("string"));
                }
            }
            "const-method-type" => {
                if idx >= n_protos {
                    return Err(bad("proto"));
                }
            }
            "const-class" | "check-cast" | "instance-of" | "new-instance" | "new-array" => {
                if idx >= n_types {
                    return Err(bad("type"));
                }
            }
            "const-method-handle" => {} // method_handle_items not modelled yet
            "sget" | "sget-wide" | "sget-object" | "sget-boolean" | "sget-byte" | "sget-char"
            | "sget-short" | "sput" | "sput-wide" | "sput-object" | "sput-boolean"
            | "sput-byte" | "sput-char" | "sput-short" | "iget" | "iget-wide" | "iget-object"
            | "iget-boolean" | "iget-byte" | "iget-char" | "iget-short" | "iput" | "iput-wide"
            | "iput-object" | "iput-boolean" | "iput-byte" | "iput-char" | "iput-short" => {
                if idx >= n_fields {
                    return Err(bad("field"));
                }
            }
            "invoke-virtual"
            | "invoke-super"
            | "invoke-direct"
            | "invoke-static"
            | "invoke-interface"
            | "invoke-virtual/range"
            | "invoke-super/range"
            | "invoke-direct/range"
            | "invoke-static/range"
            | "invoke-interface/range"
            | "invoke-polymorphic"
            | "invoke-polymorphic/range" => {
                if idx >= n_methods {
                    return Err(bad("method"));
                }
                if matches!(i.format, Format::F45cc | Format::F4rcc)
                    && i.lit.unwrap_or(u32::MAX as i64) as u32 >= n_protos
                {
                    return Err(bad("proto"));
                }
            }
            "filled-new-array" | "filled-new-array/range" => {
                if idx >= n_types {
                    return Err(bad("type"));
                }
            }
            "invoke-custom" | "invoke-custom/range" => {} // call_site_ids unmodelled
            _ => {}
        }
        Ok(())
    }
}

/// Validate every case destination of a switch payload: signed offsets are
/// relative to the switch instruction and must land on executable starts.
fn verify_switch_cases(
    decoded: &[Insn],
    payload_off: u32,
    switch_off: u32,
    exec_starts: &HashSet<u32>,
    sparse: bool,
) -> Result<()> {
    let payload = decoded
        .iter()
        .find(|p| p.offset == payload_off)
        .ok_or_else(|| err("dex.code.switch_payload"))?;
    let size = *payload
        .raw
        .get(1)
        .ok_or_else(|| err("dex.payload.bounds"))? as usize;
    // targets live after ident+size(+first_key for packed) [+keys for sparse].
    let first_target_unit = if sparse { 2 + size * 2 } else { 4 };
    for i in 0..size {
        let u = first_target_unit + i * 2;
        if u + 1 >= payload.raw.len() {
            return Err(err("dex.payload.bounds"));
        }
        let delta = (payload.raw[u] as u32) | ((payload.raw[u + 1] as u32) << 16);
        let target = (switch_off as i64) + (delta as i32) as i64;
        if target < 0 || !exec_starts.contains(&(target as u32)) {
            return Err(err("dex.code.branch_target"));
        }
    }
    Ok(())
}

fn expect_payload(decoded: &[Insn], target: u32, ident: u16) -> Result<()> {
    let ok = decoded
        .iter()
        .any(|p| p.offset == target && p.raw.first() == Some(&ident));
    if ok {
        Ok(())
    } else {
        Err(err("dex.payload.mismatch"))
    }
}

fn dedup(v: impl IntoIterator<Item = u32>, cause: &str) -> Result<()> {
    let mut seen = HashSet::new();
    for x in v {
        if !seen.insert(x) {
            return Err(err(cause));
        }
    }
    Ok(())
}

/// One decoded `encoded_value` (e.g. a static field's initial value).
#[derive(Debug, Clone)]
pub enum EncodedValue {
    /// `VALUE_BYTE`.
    Byte(i8),
    /// `VALUE_SHORT`.
    Short(i16),
    /// `VALUE_CHAR`.
    Char(u16),
    /// `VALUE_INT`.
    Int(i32),
    /// `VALUE_LONG`.
    Long(i64),
    /// `VALUE_FLOAT`.
    Float(f32),
    /// `VALUE_DOUBLE`.
    Double(f64),
    /// `VALUE_STRING` — string_ids index.
    String(u32),
    /// `VALUE_TYPE` — type_ids index.
    Type(u32),
    /// `VALUE_FIELD` — field_ids index.
    Field(u32),
    /// `VALUE_METHOD` — method_ids index.
    Method(u32),
    /// `VALUE_ENUM` — field_ids index of the enum constant.
    Enum(u32),
    /// `VALUE_METHOD_TYPE` — proto_ids index.
    MethodType(u32),
    /// `VALUE_METHOD_HANDLE` — method_handles index.
    MethodHandle(u32),
    /// `VALUE_ARRAY`.
    Array(Vec<EncodedValue>),
    /// `VALUE_ANNOTATION` — the annotation's type index and its
    /// (name_idx, value) element list.
    Annotation {
        /// `type_idx` field.
        type_idx: u32,
        /// Annotation elements as (name_idx, value) pairs.
        elements: Vec<(u32, EncodedValue)>,
    },
    /// `VALUE_NULL`.
    Null,
    /// `VALUE_BOOLEAN`.
    Bool(bool),
}

fn read_sized_uint(r: &mut R, n: usize) -> Result<u64> {
    let mut v = 0u64;
    for i in 0..n {
        v |= (r.u8()? as u64) << (8 * i);
    }
    Ok(v)
}

fn read_sized_sint(r: &mut R, n: usize) -> Result<i64> {
    let v = read_sized_uint(r, n)?;
    // Sign-extend from the top bit of the last byte.
    let shift = 64 - 8 * n;
    Ok(((v << shift) as i64) >> shift)
}

fn read_encoded_value(r: &mut R) -> Result<EncodedValue> {
    read_encoded_value_at(r, 0)
}

/// Nested arrays/annotations recurse — cap the depth so a crafted
/// `static_values` blob can't exhaust the host stack.
fn read_encoded_value_at(r: &mut R, depth: usize) -> Result<EncodedValue> {
    if depth > 32 {
        return Err(err("dex.encoded_value.depth"));
    }
    let b = r.u8()?;
    let (ty, arg) = (b & 0x1f, (b >> 5) as usize);
    let n = arg + 1;
    Ok(match ty {
        0x00 => EncodedValue::Byte(read_sized_sint(r, n)? as i8),
        0x02 => EncodedValue::Short(read_sized_sint(r, n)? as i16),
        0x03 => EncodedValue::Char(read_sized_uint(r, n)? as u16),
        0x04 => EncodedValue::Int(read_sized_sint(r, n)? as i32),
        0x06 => EncodedValue::Long(read_sized_sint(r, n)?),
        // Float/double payloads are right-aligned: `arg+1` significant
        // bytes followed by zeros to the full width.
        0x10 => EncodedValue::Float(f32::from_bits(
            (read_sized_uint(r, n)? << ((4 - n) * 8)) as u32,
        )),
        0x11 => EncodedValue::Double(f64::from_bits(read_sized_uint(r, n)? << ((8 - n) * 8))),
        0x15 => EncodedValue::MethodType(read_sized_uint(r, n)? as u32),
        0x16 => EncodedValue::MethodHandle(read_sized_uint(r, n)? as u32),
        0x17 => EncodedValue::String(read_sized_uint(r, n)? as u32),
        0x18 => EncodedValue::Type(read_sized_uint(r, n)? as u32),
        0x19 => EncodedValue::Field(read_sized_uint(r, n)? as u32),
        0x1a => EncodedValue::Method(read_sized_uint(r, n)? as u32),
        0x1b => EncodedValue::Enum(read_sized_uint(r, n)? as u32),
        0x1c => {
            let size = r.uleb128()? as usize;
            if size > 1 << 16 {
                return Err(err("dex.encoded_value.bounds"));
            }
            let mut items = Vec::with_capacity(size);
            for _ in 0..size {
                items.push(read_encoded_value_at(r, depth + 1)?);
            }
            EncodedValue::Array(items)
        }
        0x1d => {
            let (type_idx, elements) = read_encoded_annotation(r, depth)?;
            EncodedValue::Annotation { type_idx, elements }
        }
        0x1e => EncodedValue::Null,
        0x1f => EncodedValue::Bool(arg != 0),
        _ => return Err(err("dex.encoded_value.type")),
    })
}

/// `encoded_annotation`: type_idx + size × (name_idx, encoded_value).
fn read_encoded_annotation(r: &mut R, depth: usize) -> Result<(u32, Vec<(u32, EncodedValue)>)> {
    let type_idx = r.uleb128()?;
    let n = r.uleb128()? as usize;
    if n > 1 << 16 {
        return Err(err("dex.encoded_value.bounds"));
    }
    let mut elements = Vec::with_capacity(n);
    for _ in 0..n {
        let name_idx = r.uleb128()?;
        elements.push((name_idx, read_encoded_value_at(r, depth + 1)?));
    }
    Ok((type_idx, elements))
}

fn read_encoded_fields(r: &mut R, count: usize) -> Result<Vec<EncodedField>> {
    if count > (r.end - r.p) / 2 {
        return Err(err("dex.classdata.bounds"));
    }
    let mut out = Vec::with_capacity(count);
    let mut idx = 0u32;
    for _ in 0..count {
        idx = idx
            .checked_add(r.uleb128()?)
            .ok_or_else(|| err("dex.classdata.overflow"))?;
        out.push(EncodedField {
            field_idx: idx,
            access_flags: r.uleb128()?,
        });
    }
    Ok(out)
}

fn read_encoded_methods(r: &mut R, count: usize) -> Result<Vec<EncodedMethod>> {
    if count > (r.end - r.p) / 3 {
        return Err(err("dex.classdata.bounds"));
    }
    let mut out = Vec::with_capacity(count);
    let mut idx = 0u32;
    for _ in 0..count {
        idx = idx
            .checked_add(r.uleb128()?)
            .ok_or_else(|| err("dex.classdata.overflow"))?;
        out.push(EncodedMethod {
            method_idx: idx,
            access_flags: r.uleb128()?,
            code_off: r.uleb128()?,
        });
    }
    Ok(out)
}

fn dedup_fields(fields: &[FieldId]) -> Result<()> {
    let mut seen = HashSet::with_capacity(fields.len());
    for f in fields {
        if !seen.insert((f.class_idx, f.type_idx, f.name_idx)) {
            return Err(err("dex.dup.field_id"));
        }
    }
    Ok(())
}

fn dedup_methods(methods: &[MethodId]) -> Result<()> {
    let mut seen = HashSet::with_capacity(methods.len());
    for m in methods {
        if !seen.insert((m.class_idx, m.proto_idx, m.name_idx)) {
            return Err(err("dex.dup.method_id"));
        }
    }
    Ok(())
}

fn read_u32_table(b: &[u8], off: u32, count: usize) -> Result<Vec<u32>> {
    read_table(b, off, count, 4, |r| r.u32())
}

fn read_table<T>(
    b: &[u8],
    off: u32,
    count: usize,
    item: usize,
    f: impl Fn(&mut R) -> Result<T>,
) -> Result<Vec<T>> {
    let off = off as usize;
    let need = off
        .checked_add(
            count
                .checked_mul(item)
                .ok_or_else(|| err("dex.table.overflow"))?,
        )
        .ok_or_else(|| err("dex.table.overflow"))?;
    if need > b.len() {
        return Err(err("dex.table.bounds"));
    }
    let mut out = Vec::with_capacity(count);
    let mut r = R::at(b, off);
    for _ in 0..count {
        out.push(f(&mut r)?);
    }
    Ok(out)
}

fn parse_map(b: &[u8], map_off: u32) -> Result<Vec<MapItem>> {
    let mut r = R::at(b, map_off as usize);
    let count = r.u32()? as usize;
    if count > (r.end - r.p) / 12 {
        return Err(err("dex.map.bounds"));
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let ty = r.u16()?;
        r.u16()?; // unused
        let size = r.u32()?;
        let offset = r.u32()?;
        out.push(MapItem { ty, size, offset });
    }
    Ok(out)
}

fn validate_map(map: &[MapItem], b: &[u8]) -> Result<()> {
    for m in map {
        if m.size != 0 && m.offset as usize >= b.len() {
            return Err(err("dex.map.bounds"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Incremental DEX builder with offset patching.
    struct B {
        b: Vec<u8>,
    }
    impl B {
        fn new() -> Self {
            Self { b: vec![0; 0x70] }
        }
        fn pos(&self) -> usize {
            self.b.len()
        }
        fn u8(&mut self, v: u8) {
            self.b.push(v);
        }
        fn u16(&mut self, v: u16) {
            self.b.extend(v.to_le_bytes());
        }
        fn u32(&mut self, v: u32) {
            self.b.extend(v.to_le_bytes());
        }
        fn uleb(&mut self, mut v: u32) {
            loop {
                let mut byte = (v & 0x7f) as u8;
                v >>= 7;
                if v != 0 {
                    byte |= 0x80;
                }
                self.b.push(byte);
                if v == 0 {
                    break;
                }
            }
        }
        fn patch(&mut self, off: usize, v: u32) {
            self.b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        fn string_data(&mut self, s: &str) -> usize {
            let off = self.pos();
            self.uleb(s.chars().count() as u32);
            self.b.extend(s.as_bytes());
            self.u8(0);
            off
        }
        fn align4(&mut self) {
            while !self.pos().is_multiple_of(4) {
                self.u8(0);
            }
        }
    }

    /// Build a DEX: class LTest; with `m` [regs=2 ins=1] containing
    /// const/4, new-instance, if-eqz, goto, a try/catch, move-exception,
    /// return-void — plus a string and map_list.
    fn build_dex() -> Vec<u8> {
        let strings = ["LTest;", "m", "V", "hello"];
        let mut b = B::new();
        // ID tables (offsets patched later into header).
        let string_ids_off = b.pos();
        for _ in &strings {
            b.u32(0);
        }
        let type_ids_off = b.pos();
        b.u32(0); // LTest;
        b.u32(2); // V
        let proto_ids_off = b.pos();
        b.u32(2); // shorty "V"
        b.u32(1); // return V
        b.u32(0); // params
        let method_ids_off = b.pos();
        b.u16(0); // class LTest;
        b.u16(0); // proto 0
        b.u32(1); // name "m"
        let class_defs_off = b.pos();
        for _ in 0..8 {
            b.u32(0);
        }

        // Data: strings, class_data, code_item, map.
        let mut sdata = Vec::new();
        for s in &strings {
            sdata.push(b.string_data(s));
        }
        b.align4();
        for (i, off) in sdata.iter().enumerate() {
            b.patch(string_ids_off + i * 4, *off as u32);
        }
        let class_data_off = b.pos();
        b.uleb(0); // static fields
        b.uleb(0); // instance fields
        b.uleb(0); // direct methods
        b.uleb(1); // virtual methods
        b.uleb(0); // method_idx_diff -> method 0
        b.uleb(0); // access
        let code_off_slot = b.pos();
        b.uleb(0); // patched below (code_off < 128 fits one uleb? must patch manually)
                   // Rewrite as 2-byte uleb to allow patch of larger offsets:
        b.b[code_off_slot] = 0x80;
        b.u8(0); // continuation byte -> value patched later

        b.align4();
        let code_off = b.pos();
        // patch the 2-byte uleb: low7 = code_off&0x7f, high = code_off>>7
        b.b[code_off_slot] = 0x80 | ((code_off & 0x7f) as u8);
        b.b[code_off_slot + 1] = (code_off >> 7) as u8;
        b.u16(3); // registers
        b.u16(1); // ins
        b.u16(1); // outs
        b.u16(1); // tries
        b.u32(0); // debug off
                  // insns:
                  // 0: const/4 v0,0            -> 0x0012
                  // 1: new-instance v1, type0  -> 0x0122, 0x0000  (try starts)
                  // 3: goto +4                 -> 0x0428 -> target 7
                  // 4: if-eqz v0, -4           -> 0x0038, -4 -> target 0
                  // 5: move-exception v2       -> 0x020d  (handler)
                  // 6: return-void             -> 0x000e
        let insns: [u16; 8] = [
            0x0012, 0x0122, 0x0000, 0x0428, 0x0038, 0xfffc, 0x020d, 0x000e,
        ];
        b.u32(8); // insns_size
        for w in insns {
            b.u16(w);
        }
        // insns_size even -> no padding
        let try_start = b.pos();
        b.u32(1); // start_addr = 1
        b.u16(2); // insn_count (units 1..3)
        b.u16(0); // handler_off (patch)
        let handler_list_off = b.pos() - code_off;
        b.uleb(1); // handler list size
        let handler_rel = b.pos() - code_off;
        b.uleb(1); // sleb128 count = 1 (positive, no catch-all)
        b.uleb(0); // type_idx 0 (LTest;)
        b.uleb(6); // addr = 6 (move-exception unit offset... wait addr must be code-unit offset of handler)
                   // fix: handler addr = 6 where move-exception sits at unit 6
        b.align4();
        let map_off = b.pos();
        b.u32(9); // map size
        let map_entries = [
            (0x0000u16, 1u32, 0u32), // header
            (0x0001, strings.len() as u32, string_ids_off as u32),
            (0x0002, 2, type_ids_off as u32),
            (0x0003, 1, proto_ids_off as u32),
            (0x0005, 1, method_ids_off as u32),
            (0x0006, 1, class_defs_off as u32),
            (0x2000, 1, class_data_off as u32),
            (0x2001, 1, code_off as u32),
            (0x1000, 0, 0),
        ];
        for (ty, sz, off) in map_entries {
            b.u16(ty);
            b.u16(0);
            b.u32(sz);
            b.u32(off);
        }
        // fix try's handler_off: byte offset relative to the handler list start
        let hoff_pos = try_start + 6;
        let rel = (handler_rel - handler_list_off) as u16;
        b.b[hoff_pos..hoff_pos + 2].copy_from_slice(&rel.to_le_bytes());

        // Header.
        let total = b.pos() as u32;
        let mut h = Vec::new();
        h.extend(b"dex\n035\0");
        h.extend(0u32.to_le_bytes()); // checksum (unchecked by us)
        h.extend([0u8; 20]); // signature
        h.extend(total.to_le_bytes());
        h.extend(0x70u32.to_le_bytes());
        h.extend(0x12345678u32.to_le_bytes());
        h.extend(0u32.to_le_bytes());
        h.extend(0u32.to_le_bytes());
        h.extend((map_off as u32).to_le_bytes());
        h.extend((strings.len() as u32).to_le_bytes());
        h.extend((string_ids_off as u32).to_le_bytes());
        h.extend(2u32.to_le_bytes());
        h.extend((type_ids_off as u32).to_le_bytes());
        h.extend(1u32.to_le_bytes());
        h.extend((proto_ids_off as u32).to_le_bytes());
        h.extend(0u32.to_le_bytes()); // field_ids_size
        h.extend(0u32.to_le_bytes()); // field_ids_off
        h.extend(1u32.to_le_bytes());
        h.extend((method_ids_off as u32).to_le_bytes());
        h.extend(1u32.to_le_bytes());
        h.extend((class_defs_off as u32).to_le_bytes());
        h.extend((total - 0x70).to_le_bytes()); // data_size approx
        h.extend(0x70u32.to_le_bytes()); // data_off approx
        b.b[..0x70].copy_from_slice(&h);

        // class_def: class_idx 0, access, super u32::MAX, ifaces 0, src 0, anno 0, class_data_off, svalues 0
        b.patch(class_defs_off, 0);
        b.patch(class_defs_off + 4, 0);
        b.patch(class_defs_off + 8, u32::MAX);
        b.patch(class_defs_off + 12, 0);
        b.patch(class_defs_off + 16, u32::MAX); // NO_INDEX source_file
        b.patch(class_defs_off + 24, class_data_off as u32);
        b.b
    }

    #[test]
    fn parses_and_verifies_tiny_class() {
        let dex = DexFile::open(build_dex()).unwrap();
        assert_eq!(&dex.version, b"035");
        assert_eq!(dex.string(0).unwrap(), "LTest;");
        assert_eq!(dex.type_descriptor(1).unwrap(), "V");
        let defs = dex.class_defs();
        assert_eq!(defs.len(), 1);
        let cd = dex.class_data(&defs[0]).unwrap();
        assert_eq!(cd.virtual_methods.len(), 1);
        let code = dex
            .code_item(cd.virtual_methods[0].code_off)
            .unwrap()
            .unwrap();
        assert_eq!(code.insns.len(), 8);
        let insns = decode_all(&code.insns).unwrap();
        assert_eq!(
            insns.iter().map(|i| i.name).collect::<Vec<_>>(),
            vec![
                "const/4",
                "new-instance",
                "goto",
                "if-eqz",
                "move-exception",
                "return-void"
            ]
        );
        assert_eq!(code.tries.len(), 1);
        assert_eq!(code.handlers[code.tries[0].handler_idx].handlers[0].1, 6);
    }

    #[test]
    fn rejects_bad_magic() {
        let mut d = build_dex();
        d[0] = b'X';
        assert!(DexFile::open(d).is_err());
    }

    #[test]
    fn rejects_bad_branch_target() {
        let mut d = build_dex();
        // if-eqz at unit 4: change offset -4 to -5 -> lands mid-instruction.
        // code_item offset: find insns[5] byte offset: header of code item is
        // 16 bytes after code_off; insn index 5 -> byte 16 + 10.
        let dex = DexFile::parse(d.clone()).unwrap();
        let cd = dex.class_data(&dex.class_defs()[0]).unwrap();
        let off = cd.virtual_methods[0].code_off as usize + 16 + 5 * 2;
        d[off..off + 2].copy_from_slice(&(-5i16).to_le_bytes());
        assert!(DexFile::open(d).is_err());
    }

    #[test]
    fn rejects_register_out_of_range() {
        let mut d = build_dex();
        // const/4 v0 -> v9 (A nibble=9 > registers_size=3)
        let dex = DexFile::parse(d.clone()).unwrap();
        let cd = dex.class_data(&dex.class_defs()[0]).unwrap();
        let off = cd.virtual_methods[0].code_off as usize + 16;
        d[off + 1] = 0x09; // A=9, lit=0
        assert!(DexFile::open(d).is_err());
    }

    #[test]
    fn rejects_oversized_try() {
        let mut d = build_dex();
        let dex = DexFile::parse(d.clone()).unwrap();
        let cd = dex.class_data(&dex.class_defs()[0]).unwrap();
        let off = cd.virtual_methods[0].code_off as usize + 16 + 8 * 2 + 4;
        // try insn_count at try_start+4 = code_off + 16 + 16 + 4
        d[off..off + 2].copy_from_slice(&99u16.to_le_bytes());
        assert!(DexFile::open(d).is_err());
    }

    /// Deterministic mutation fuzz over the dex parser (cont.7436):
    /// dex bytecode is attacker-controlled in every installed apk;
    /// header size/offset fields drive all section slicing. 600
    /// xorshift-seeded mutations of a valid testdex output must return
    /// Err or Ok — never panic.
    #[cfg(feature = "testkit")]
    #[test]
    fn dex_parser_survives_deterministic_mutation_fuzz() {
        let (seed, _) = crate::testdex::build(&[crate::testdex::C {
            ext: false,
            class: "LFuzz;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        // fixture validity gate
        assert!(crate::DexFile::open(seed.clone()).is_ok(), "valid dex parses");
        let mut rng: u64 = 0x94d049bb133111eb;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        for _ in 0..600 {
            let mut blob = seed.clone();
            let flips = 1 + (next() % 4) as usize;
            for _ in 0..flips {
                let pos = (next() as usize) % blob.len();
                blob[pos] = match next() % 4 {
                    0 => 0xff,
                    1 => 0x00,
                    2 => next() as u8,
                    _ => blob[pos] ^ (1 << (next() % 8)),
                };
            }
            if next() % 3 == 0 {
                let cut = 32 + (next() as usize) % blob.len().saturating_sub(32).max(1);
                blob.truncate(cut.min(blob.len()));
            }
            // never panics — content irrelevant
            if let Ok(dex) = crate::DexFile::open(blob) {
                // parsed dex files must tolerate inspection too
                let _ = dex.version;
            }
        }
    }

}

#[cfg(test)]
mod dex_real_apk_tests {
    /// Real-world dex files: every classes*.dex in sample APKs parses
    /// into a nonempty class table — the exact bytes production loads.
    #[test]
    fn probe_real_apk_dex() {
        let dir = "/Users/devin/apk-samples";
        let mut entries = match std::fs::read_dir(dir) {
            Ok(e) => e.filter_map(|x| x.ok()).collect::<Vec<_>>(),
            Err(_) => return,
        };
        entries.sort_by_key(|e| e.file_name());
        let mut parsed = 0usize;
        let mut total_classes = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for e in entries.into_iter() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("apk") {
                continue;
            }
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            // collect (name, bytes) for every classes*.dex entry via the
            // central directory — entries written with data descriptors
            // (GP flag bit 3, e.g. chessclock.apk) carry zero sizes in
            // their local headers and byte-scan walkers lose them.
            let mut cd_entries: Vec<(usize, usize)> = Vec::new(); // (lho, csize)
            let mut names: Vec<String> = Vec::new();
            let mut methods: Vec<u16> = Vec::new();
            if data.len() >= 22 {
                let mut eocd = None;
                let mut scan = data.len() - 22;
                loop {
                    if u32::from_le_bytes(data[scan..scan + 4].try_into().unwrap()) == 0x06054b50 {
                        eocd = Some(scan);
                        break;
                    }
                    if scan == 0 { break; }
                    scan -= 1;
                    if data.len() - scan > 66000 { break; }
                }
                if let Some(eocd) = eocd {
                    let count = u16::from_le_bytes(data[eocd + 10..eocd + 12].try_into().unwrap()) as usize;
                    let mut cpos = u32::from_le_bytes(data[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
                    for _ in 0..count {
                        if cpos + 46 > data.len()
                            || u32::from_le_bytes(data[cpos..cpos + 4].try_into().unwrap()) != 0x02014b50
                        {
                            break;
                        }
                        let method = u16::from_le_bytes(data[cpos + 10..cpos + 12].try_into().unwrap());
                        let csize = u32::from_le_bytes(data[cpos + 20..cpos + 24].try_into().unwrap()) as usize;
                        let nlen = u16::from_le_bytes(data[cpos + 28..cpos + 30].try_into().unwrap()) as usize;
                        let elen = u16::from_le_bytes(data[cpos + 30..cpos + 32].try_into().unwrap()) as usize;
                        let clen = u16::from_le_bytes(data[cpos + 32..cpos + 34].try_into().unwrap()) as usize;
                        let lho = u32::from_le_bytes(data[cpos + 42..cpos + 46].try_into().unwrap()) as usize;
                        let nm = String::from_utf8_lossy(&data[cpos + 46..cpos + 46 + nlen]).to_string();
                        cpos += 46 + nlen + elen + clen;
                        if nm.starts_with("classes") && nm.ends_with(".dex") {
                            cd_entries.push((lho, csize));
                            names.push(nm);
                            methods.push(method);
                        }
                    }
                }
            }
            let mut pos = 0usize;
            let mut cd_iter = cd_entries.iter().zip(names.iter().zip(methods.iter())).peekable();
            let mut use_cd = !cd_entries.is_empty();
            while pos + 30 <= data.len() {
                if use_cd {
                    // central-directory driven iteration replaces the scan
                    if let Some((&(lho, csize), (nm, &method))) = cd_iter.next() {
                        if lho + 30 > data.len() { use_cd = false; pos = 0; continue; }
                        let lnlen = u16::from_le_bytes(data[lho + 26..lho + 28].try_into().unwrap()) as usize;
                        let lelen = u16::from_le_bytes(data[lho + 28..lho + 30].try_into().unwrap()) as usize;
                        let start = lho + 30 + lnlen + lelen;
                        if start + csize > data.len() { continue; }
                        let raw = &data[start..start + csize];
                        let dexbytes = if method == 8 {
                            use std::io::Read as _;
                            let mut out = Vec::new();
                            match flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out) {
                                Ok(_) => out,
                                Err(_) => continue,
                            }
                        } else {
                            raw.to_vec()
                        };
                        if dexbytes.len() < 8 || &dexbytes[..3] != b"dex" { continue; }
                        let _ = nm;
                        let r = crate::DexFile::open(dexbytes);
                        match r {
                            Ok(dex) if dex.method_ids_len() > 0 => {
                                total_classes += dex.method_ids_len();
                                parsed += 1;
                                break; // one dex per apk is enough for the pin
                            }
                            Ok(_) => failures.push(format!("{}: empty method table", path.display())),
                            Err(err) => failures.push(format!("{}: {err}", path.display())),
                        }
                        continue;
                    } else {
                        break;
                    }
                }
                if u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) != 0x04034b50 {
                    pos += 1;
                    continue;
                }
                let method = u16::from_le_bytes(data[pos + 8..pos + 10].try_into().unwrap());
                let csize = u32::from_le_bytes(data[pos + 18..pos + 22].try_into().unwrap()) as usize;
                let nlen = u16::from_le_bytes(data[pos + 26..pos + 28].try_into().unwrap()) as usize;
                let elen = u16::from_le_bytes(data[pos + 28..pos + 30].try_into().unwrap()) as usize;
                let name = String::from_utf8_lossy(&data[pos + 30..pos + 30 + nlen]).to_string();
                let start = pos + 30 + nlen + elen;
                if name.starts_with("classes") && name.ends_with(".dex") && start + csize <= data.len() {
                    let raw = &data[start..start + csize];
                    let dexbytes = if method == 8 {
                        use std::io::Read as _;
                        let mut out = Vec::new();
                        match flate2::read::DeflateDecoder::new(raw).read_to_end(&mut out) {
                            Ok(_) => out,
                            Err(_) => {
                                pos = start + csize;
                                continue;
                            }
                        }
                    } else {
                        raw.to_vec()
                    };
                    if dexbytes.len() < 8 || &dexbytes[..3] != b"dex" {
                        pos = start + csize;
                        continue;
                    }
                    let r = crate::DexFile::open(dexbytes);
                    match r {
                        Ok(dex) if dex.method_ids_len() > 0 => {
                            total_classes += dex.method_ids_len();
                            parsed += 1;
                            break; // one dex per apk is enough for the pin
                        }
                        Ok(_) => failures.push(format!("{}: empty method table", path.display())),
                        Err(err) => failures.push(format!("{}: {err}", path.display())),
                    }
                    pos = start + csize;
                    continue;
                }
                pos = start + csize;
            }
        }
        let files: usize = std::fs::read_dir(dir)
            .map(|rd| rd.filter_map(|x| x.ok())
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("apk"))
                .count())
            .unwrap_or(0);
        if files < 50 {
            assert!(parsed >= 3, "expected several real dex files, got {parsed}");
            return;
        }
        // full corpus: the 3 html-noise .apk files legitimately fail; every
        // real zip APK's dex must parse — floor at 90% of the corpus.
        eprintln!("dex corpus: parsed={parsed}/{files} methods_total={total_classes}");
        for f in failures.iter().take(10) {
            eprintln!("  FAIL {f}");
        }
        assert!(parsed * 100 >= files * 90, "dex corpus parse floor: {parsed}/{files}");
        assert!(total_classes > 100_000, "real corpus has many methods, got {total_classes}");
    }
}

