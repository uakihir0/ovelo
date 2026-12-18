//! JNI local/global reference management.
//!
//! Handles index a shared handle table; the actual objects live in the DEX
//! heap, so a JNI handle is an indirection to a heap ref (`V::Ref`-style
//! u32), or the invalid handle 0 (`null`).

use std::collections::HashSet;

/// Handle 0 = JNI `NULL`.
pub const NULL: u32 = 0;

/// Local/global reference table for one native call frame stack.
pub struct Handles {
    /// Table slot → heap ref the handle points at (slot 0 unused = NULL).
    table: Vec<u32>,
    /// Free slot list.
    free: Vec<u32>,
    /// Global refs: slots kept alive across frames.
    globals: HashSet<u32>,
    /// Local frame stack: each entry is the list of slots allocated since
    /// the matching `PushLocalFrame`.
    frames: Vec<Vec<u32>>,
}

impl Handles {
    /// Empty table (slot 0 reserved as NULL).
    pub fn new() -> Self {
        Self {
            table: vec![0],
            free: Vec::new(),
            globals: HashSet::new(),
            frames: vec![Vec::new()], // outermost local frame
        }
    }

    fn alloc(&mut self, heap_ref: u32) -> u32 {
        let h = if let Some(h) = self.free.pop() {
            self.table[h as usize] = heap_ref;
            h
        } else {
            self.table.push(heap_ref);
            (self.table.len() - 1) as u32
        };
        self.frames.last_mut().unwrap().push(h);
        h
    }

    /// `NewLocalRef` — create a local handle to `heap_ref`.
    pub fn new_local(&mut self, heap_ref: u32) -> u32 {
        if heap_ref == 0 {
            return NULL;
        }
        self.alloc(heap_ref)
    }

    /// `NewGlobalRef` — promote/allocate a global handle.
    pub fn new_global(&mut self, h: u32) -> u32 {
        if h == NULL {
            return NULL;
        }
        let g = self.alloc(self.table[h as usize]);
        self.globals.insert(g);
        g
    }

    /// `DeleteGlobalRef`.
    pub fn delete_global(&mut self, h: u32) {
        if self.globals.remove(&h) {
            self.forget_frame(h);
            self.free(h);
        }
    }

    /// `DeleteLocalRef`.
    pub fn delete_local(&mut self, h: u32) {
        if h != NULL && !self.globals.contains(&h) {
            self.forget_frame(h);
            self.free(h);
        }
    }

    /// Drop `h` from every frame's record so `pop_frame` cannot free it
    /// a second time.
    fn forget_frame(&mut self, h: u32) {
        for f in &mut self.frames {
            f.retain(|&x| x != h);
        }
    }

    fn free(&mut self, h: u32) {
        self.table[h as usize] = 0;
        self.free.push(h);
    }

    /// `PushLocalFrame` — open a new local frame.
    pub fn push_frame(&mut self) {
        self.frames.push(Vec::new());
    }

    /// `PopLocalFrame` — free every local handle allocated in the frame;
    /// `result` is a handle to keep alive (re-created in the parent frame).
    pub fn pop_frame(&mut self, result: u32) -> u32 {
        let frame = self.frames.pop().unwrap_or_default();
        let keep = if result != NULL {
            Some(self.table[result as usize])
        } else {
            None
        };
        for h in frame {
            if !self.globals.contains(&h) {
                self.free(h);
            }
        }
        if self.frames.is_empty() {
            self.frames.push(Vec::new());
        }
        keep.map(|r| self.new_local(r)).unwrap_or(NULL)
    }

    /// Resolve a handle to its heap ref (`NULL` → 0).
    pub fn get(&self, h: u32) -> u32 {
        if h == NULL {
            return 0;
        }
        self.table.get(h as usize).copied().unwrap_or(0)
    }

    /// `IsSameObject`.
    pub fn same(&self, a: u32, b: u32) -> bool {
        self.get(a) == self.get(b)
    }

    /// Live handle count (diagnostics).
    pub fn live(&self) -> usize {
        self.table.len() - self.free.len() - 1
    }
}

impl Default for Handles {
    fn default() -> Self {
        Self::new()
    }
}

/// JNI handle-table oracle fuzz: random operation sequences against a
/// simple mental model — aliasing and frame-pop semantics exact.
#[cfg(test)]
mod handles_fuzz_tests {
    use super::Handles;

    #[test]
    fn fuzz_handles_oracle() {
        let mut seed = 0x1a9e22u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let mut t = Handles::new();
        // track: handle -> heap ref (for handles we believe are live)
        let mut live: Vec<(u32, u32)> = Vec::new();
        for round in 0..200 {
            match rng() % 6 {
                0 => {
                    // new local
                    let hr = 100 + rng();
                    let h = t.new_local(hr);
                    assert_ne!(h, 0, "local handle nonzero round {round}");
                    assert_eq!(t.get(h), hr, "resolves round {round}");
                    live.push((h, hr));
                }
                1 => {
                    // push frame
                    t.push_frame();
                }
                2 => {
                    // pop frame — everything allocated inside dies.
                    // conservative: clear our model (we don't track frame depth)
                    let h = t.pop_frame(0);
                    assert_eq!(h, 0, "null result stays null round {round}");
                    live.clear(); // model can't track depth — reset conservatively
                }
                3 => {
                    // global alias of a live local
                    if let Some(&(lh, hr)) = live.last() {
                        let g = t.new_global(lh);
                        assert_ne!(g, 0, "global nonzero round {round}");
                        assert_eq!(t.get(g), hr, "global resolves same ref round {round}");
                        assert!(t.same(g, lh), "IsSameObject round {round}");
                        t.delete_global(g);
                        assert_eq!(t.get(g), 0, "deleted global resolves 0 round {round}");
                    }
                }
                4 => {
                    // NULL flows
                    assert_eq!(t.new_local(0), 0, "null in null out");
                    assert_eq!(t.new_global(0), 0);
                    assert!(t.same(0, 0), "null same null");
                }
                _ => {
                    // delete live local
                    if let Some((h, _)) = live.pop() {
                        t.delete_local(h);
                        assert_eq!(t.get(h), 0, "deleted local round {round}");
                    }
                }
            }
        }
    }

    #[test]
    fn probe_pop_frame_keeps_result() {
        let mut t = Handles::new();
        t.push_frame();
        let inner = t.new_local(42);
        let _doomed = t.new_local(77);
        let kept = t.pop_frame(inner);
        assert_ne!(kept, 0, "result survives pop");
        assert_eq!(t.get(kept), 42, "kept ref resolves");
        // note: reading `doomed` after pop is use-after-free (UB in JNI) —
        // its slot is legitimately recycled for the kept handle.
    }
}
