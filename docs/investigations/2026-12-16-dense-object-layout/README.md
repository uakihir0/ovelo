# Dense object layout redesign — design note (cont.8076/8077 expansion)

Status: DESIGN ONLY — not started. Census (OVELO_OPCENSUS) gates the
investment decision. This note exists so the migration can be executed
without re-deriving the constraints.

## Problem

Every field access in the runtime costs 1-2 SipHash HashMap lookups:

- guest `iget`/`iput`: per-object `fields: HashMap<u64, V>` hit
- host pseudo fields (`pseudo_get`/`pseudo_set`): SAME map, hit constantly
  by framework code (view properties, colors, measurement bookkeeping)
- `canon_field` resolution cache: additional SipHash hit per guest access

SipHash-1-3 costs ~25-40 cycles on small keys where a multiply-xor or
foldhash costs ~4, and a dense Vec index costs ~1-2. Field access is the
most frequent operation family in object-oriented bytecode — if the
census shows iget+iput at even 15% of executed instructions, the layout
is the single largest interpreter-cost lever available.

## Constraints discovered in static analysis

1. **Pseudo keys share the guest field map.** P_* keys (u32::MAX-range
   pseudo indices) live in the same `fields` HashMap as guest-visible
   fields. Any dense layout MUST retain an overflow map; the overflow is
   not a legacy path but a permanent part of the design.
2. **Fields can be written that the class never declared.** Sources:
   `ref_field_stub` creates entries on READ for null ref-typed fields;
   host objects receive pseudo writes; cross-dex canonical resolution
   can surprise. Overflow must preserve today's semantics bit-exact.
3. **Inheritance.** Layout must assign superclass fields at stable
   offsets — subclass instances are read through superclass-typed field
   references resolved canonically to the DECLARING class. Since
   canon_field already resolves to the declaring class's field identity,
   slot indices can be assigned per-CLASS-DEFINITION (not per
   inheritance-aware flattening) as long as the instance's layout covers
   the whole hierarchy. Simplest correct shape: layout = concatenation
   of hierarchy fields in superclass-first order, computed once per
   class at first use.
4. **No order-dependent iteration consumers** (audited cont.8076) — but
   the dense+overflow split changes what `fields.iter()` means. Every
   iteration site must become dense-slots-then-overflow. The three audit
   sites (sorted collect, first-match scan, debug dump) all tolerate this.
5. **Host objects.** `Obj::Host` carries the same fields map. Host
   objects never have class-declared layouts — they are ALL overflow by
   nature. The migration can leave Host untouched and only rework
   `Obj::Instance`, halving the blast radius.
6. **Mutable at runtime.** Classes are defined per-dex at load time;
   layout computation must be lazy (first instance allocation or first
   field access) and cached per class. Multi-dex field identity is
   already canonicalized through `canon_field` — the layout table keys
   on canonical GIdx.

## Proposed shape

```
Obj::Instance {
    class_idx,
    slots: Box<[V]>,        // dense, len = layout.nslots, zero-init = V::I32(0)? — CAREFUL: default depends on field type; see open q1
    overflow: HashMap<u64, V>,  // pseudo keys + undeclared + read-created stubs
}
```

Per-class layout cache: `HashMap<class GIdx, Rc<Layout>>` where
`Layout { map: HashMap<canon field GIdx, u32 slot>, nslots: u32 }`.

Access path (iget): canon field → lookup class layout (one hash hit,
cacheable per instruction site later) → slot index → bounds-checked Vec
read → if I32(0)-equivalent-empty marker AND overflow has key, overflow
wins? — NO: simpler, writes always write through to the right place;
slot presence is authoritative for declared fields. Read-created stubs
for DECLARED ref fields go in the slot, not overflow.

## Open questions (resolve before implementation)

1. Empty-slot representation: V has no uninit marker. Options: extra
   per-slot presence bitset, or treat slots as authoritative-from-birth
   (field_default at allocation — matches JVM semantics! instance fields
   ARE zero-init at allocation in java). The JVM-semantics answer is
   correct AND simplifies: today's None-in-map means "never written"
   which java treats as default — same thing. Verify: does any consumer
   distinguish never-written from written-default? ref_field_stub does
   (stub creation fires on null read) — but stub creation can key on
   slot==Ref(0) exactly as it keys on None-today.
2. Layout invalidation: none needed — classes immutable post-load.
3. Memory cost: dense slots waste memory for sparse objects; Android
   objects are typically fully-written — acceptable.
4. AOT payoff: compiled iget = load [obj + slot*8 + header] — requires
   the layout index baked at compile time (field is static per
   instruction — resolution at compile time is correct as long as class
   hierarchy is stable, which it is per boot).

## Sequencing

1. OVELO_OPCENSUS on feeder boot — decision gate
2. fast-hasher patch first regardless (prepared in
   ~/ovelo-work/perf-patch/fasthash-plan.md) — cheap, unconditional,
   and it de-risks the layout migration by making the overflow path
   fast too
3. Layout migration behind OVELO_DENSE_LAYOUT flag, bisectable
4. Regression: full gate suite + 2500-pin lib suite + per-app smoke

## Open question 1 — RESOLVED with one flagged edge

35 fields.get read sites audited. The None-vs-written-default
distinction matters in exactly one place: the read fallback chain
(`None → builtin_ifield → ref_field_stub → field_default`). Dense
zero-init slots are compatible IF the read path keys the fallbacks on
the VALUE (slot == Ref(0) triggers ref_field_stub exactly as None does
today). One flagged edge: today an EXPLICIT null write (iput of Ref(0))
creates Some(Ref(0)) which short-circuits the stub fallback, while a
never-written field creates the stub on first read — a non-java
distinction the stub lane accidentally exposes. Dense slots erase it
(explicit-null-write behaves like never-written). Java semantics do not
distinguish these states either, so the erasure is arguably more
correct; validate with the RecyclerView lp.mDecorInsets stub pin during
implementation — it is the canonical consumer of the never-written stub
path.

## Migration sequencing — shadow-write pattern (lowest risk)

Instance construction surface is small (~5-6 allocation sites in lib.rs,
inventoried). Field access centralizes through the iget/iput handlers,
pseudo_get/pseudo_set, and ~35 direct read sites. Migration in three
independently-shippable steps:

1. **shadow write**: instances gain `slots`/`overflow` alongside the
   existing map; every write writes BOTH the legacy map and the correct
   new location; reads unchanged. Zero behavioral delta by construction —
   validates write-path correctness (layout assignment, overflow routing)
   under the full gate suite with zero read risk. Cost: temporary double
   write + memory.
2. **dense read** behind OVELO_DENSE_LAYOUT (default off, then default
   on): reads go dense-first for declared fields, overflow/legacy for
   the rest. Any divergence is bisectable per-boot with the flag; the
   RecyclerView stub pin and the sorted-collect audit sites validate
   the edge semantics.
3. **legacy cleanup**: drop the redundant storage for declared fields
   (the map stays as the overflow container). Memory and write cost
   return to single.

Each step is its own commit + gate suite. Step 1 alone is expected to
cost 5-10% write-path time; steps 2-3 recover it with the read win.

## Implementation anchors (cont.8226-era static read, pre-step-1)

Concrete facts for the step-1 patch, verified against the source:

- **Construction sites**: `Obj::Instance` literals at lib.rs ~3855, ~3934,
  ~4101, ~4267, ~4275 plus jdk-module sites. Adding a variant field breaks
  only constructions (patterns use `..`), so the compiler enumerates the
  edit set — no manual audit needed.
- **field_layout_of(class) -> Rc<Vec<GIdx>>** already exists with the
  shared-superclass-prefix invariant — slot position of a field is stable
  across the whole hierarchy. This is the enabler.
- **Lazy materialization beats alloc-time templates for step 1**: start
  `slots` empty (`Vec::new().into_boxed_slice()` — zero cost at alloc),
  resize-once on first slotted iput. Avoids per-alloc layout lookup and
  zero-template memcpy for the many instances that only ever carry pseudo
  or overflow state. Zero-template correctness (typed zeros per field
  descriptor) only matters when step-2 reads land — defer the template
  cache (`zero_template_cache: class -> Rc<Vec<V>>`, clone-per-alloc) to
  the step-2 commit.
- **Membership verification is mandatory**: host code can write fields
  foreign to the object's class; without a check the slot position could
  alias an unrelated declared field. Write path: look up the object
  class's layout (one hashbrown hit, cached Rc), compare
  `layout.get(pos) == Some(canon_f)` before the slotted write; mismatch or
  out-of-range → overflow/legacy only. Step 2 should replace this with
  per-callsite resolution caching ((midx, pc) → (canon field, slot)),
  which is monomorphic in practice and removes the per-access layout hit.
- **iget hot-path accounting at 38M insn/s** (post table-cache): canon_field
  hit ~10-15ns, fields.get ~10-15ns, everything else small. The two
  hashbrown hits are the whole ballgame — dense read eliminates the
  fields.get entirely and canon_field can fold into the per-callsite cache.
- iput handler is at lib.rs ~18869 (`0x59..=0x5f`), iget at ~18744
  (`0x52..=0x58`). Both canonicalize via `canon_field(gi(ins.idx))` first —
  the slot write/read inserts right after that point.

## Step-2 prerequisite audit (cont.8228 era) — write-path centralization

Step 1 established that dex iput mirrors into slots. But dense READS cannot
trust slots until EVERY write to an Instance's fields map also mirrors —
a host direct write bypassing slots would go stale in the dense read.
Counted 41 direct `fields.insert`/`entry` sites: view.rs 11, lib.rs 10,
android.rs 6, mod.rs 4, jni.rs 3, io.rs 2, gfx.rs 2, text/lang/http 1 each.
Sites writing Host objects (no slots — overflow-only by design) are
harmless, but or-patterns covering both families make per-site typing
ambiguous, so the safe migration is uniform:

- introduce `Vm::write_instance_field(&mut self, h, canon_f, v)` — does the
  heap borrow, the legacy insert, and the slot mirror (reusing the
  slot_pos_of cache); Host receivers pass through to the plain insert
- migrate all 41 sites + the iput opcode body itself to the helper
- pseudo_set is unaffected: pseudo keys never resolve in slot_pos_of, so
  they stay overflow-only naturally — no migration needed there
- THEN step 2 dense reads are sound: slot hit → value; miss (pos beyond
  materialized len or field unslotted) → legacy map / default. The
  never-written/write-zero erasure is acceptable per the JVM zero-init
  argument already documented.

Fallback note: because slots and the legacy map are written with the same
value at the same moment, a slot value can never be NEWER than the map;
the only staleness direction is host-bypass writes, which the helper
eliminates. After migration, dense read `slots[pos]` is authoritative
whenever `pos < slots.len()`.

## Economics clarification (cont.8228 era) — the callsite cache IS the win

A naive dense read is cost-NEUTRAL, not a win: today's iget pays
`canon_field` hit + `fields.get` hit (~10-15ns each); swapping `fields.get`
for `slot_pos_of` + vec-index trades one hashbrown hit for another. The
actual economics:

- the dense layout's value is that positions are STABLE, so resolution
  can be cached per CALLSITE: `HashMap<(midx, pc), (canon_f, pos, len)>`
  — one hit total instead of three (canon_field, slot_pos/fields.get,
  plus layout verification). iget fast path becomes: callsite hit +
  heap.get + vec index + width canon ≈ 15-18ns vs current ~28ns.
- Monomorphic validity: the instruction's field REFERENCE is fixed per
  callsite, so canon_f can never change; the slot position is stable per
  the layout invariant; the object class VARIES per receiver but the
  shared-prefix invariant keeps positions valid across the hierarchy.
  The only invalidation: none — positions never move once computed.
  (Exception: multi-dex lazy loading can re-canon fields? verify during
  implementation — canon_field itself is already cached forever, so the
  same stability argument the existing runtime relies on applies.)
- Foreign-host-write edge: a callsite entry keyed by canon_f remains
  correct for slotted writes regardless of receiver class — the position
  is in the owner's layout and prefixes are shared. Verification of
  membership per receiver class disappears in the callsite design
  because slot_pos_of already answered it per class: store per-callsite
  only canon_f+owner-pos, and at read time index the receiver's slots —
  valid iff receiver class ⊇ owner in hierarchy, which dex verification
  guarantees for guest accesses. Host-bypass writes still need the
  write-path centralization to keep slots authoritative.
- expected remaining cost after step 2+3: iget ~15-18ns (from ~28),
  iput similar; the legacy-map write can drop for slotted fields in
  step 3, recovering the step-1 double-write cost.

## GC hazard for step 3 (verified cont.8228)

The mark phase (`value.rs` ~1136) scans `fields` for Instance objects but
NOT `slots` — correct for step 1 (slots only duplicate what the legacy map
holds). Step 3 (legacy cleanup) MUST add slot scanning to the mark phase
in the SAME commit that drops declared fields from the map, or refs held
only in slots die mid-collection. Step 2 (dense read, map still written)
is unaffected.
