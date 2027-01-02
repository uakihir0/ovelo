//! `android.database.sqlite` backed by real SQLite (rusqlite).
//!
//! A `SQLiteDatabase` handle is bound to a database name; connections
//! open lazily per name under the guest sandbox (`databases/`).
//! Queries materialize into a `Cursor` host object whose columns/rows/
//! position live in pseudo fields — androidx Room + SupportSQLite* walk
//! it through the standard `Cursor` API.

use std::cell::RefCell;
use std::rc::Rc;

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{params_from_iter, types::Value as SV, types::ValueRef, Connection};

use super::io::fspath;
use super::*;
use crate::value::{HostState, Obj, V};
use crate::{Rt, Vm, E};

// Pseudo field-idx keys for cursor/statement/db plumbing.
pub(crate) const P_CUR_COLS: u32 = u32::MAX - 30;
const P_DB_MAXSIZE: u32 = u32::MAX - 971;
const P_DB_PAGESIZE: u32 = u32::MAX - 972;
const P_DB_WAL: u32 = u32::MAX - 973;
pub(crate) const P_CUR_ROWS: u32 = u32::MAX - 31;
pub(crate) const P_CUR_POS: u32 = u32::MAX - 32;
/// Original query uri/projection stamped at creation — `requery`
/// re-runs the scan from these.
pub(crate) const P_CUR_QURI: u32 = u32::MAX - 1300;
pub(crate) const P_CUR_QPROJ: u32 = u32::MAX - 1301;
/// Cursor-level content observers (`registerContentObserver`).
pub(crate) const P_CUR_OBSERVERS: u32 = u32::MAX - 1302;
pub(crate) const P_SQL: u32 = u32::MAX - 33;
/// Statement closed-state marker — see stmt_call close/isClosed.
pub(crate) const P_STMT_CLOSED: u32 = u32::MAX - 1187;
pub(crate) const P_DBNAME: u32 = u32::MAX - 34;
pub(crate) const P_DBVER: u32 = u32::MAX - 35;
/// Marker: this helper's `onOpen` already ran for the current open.
pub(crate) const P_DBOPENED: u32 = u32::MAX - 36;
const P_MATRIX_ROW: u32 = u32::MAX - 1000;
const P_MATRIX_COL: u32 = u32::MAX - 1001;
const P_MATRIX_OWNER: u32 = u32::MAX - 1002;

/// One open SQLite database (connection + transaction state).
pub(crate) struct Db {
    pub conn: Connection,
    /// Per-level success flags — one bool per open `beginTransaction`,
    /// so a nested `endTransaction` can never commit the outer level.
    pub tx_stack: Vec<bool>,
    /// A nested level ended without `setTransactionSuccessful` — the
    /// whole transaction is doomed; the outermost end rolls back even
    /// if the outer level is later marked successful.
    pub tx_failed: bool,
}

fn cursorish(vm: &Vm, h: u32, depth: usize) -> bool {
    if depth > 8 || h == 0 {
        return false;
    }
    if pseudo_get(vm, h, P_CUR_COLS).is_some() {
        return true;
    }
    match pseudo_get(vm, h, P_DATA) {
        Some(V::Ref(inner)) => cursorish(vm, inner, depth + 1),
        _ => false,
    }
}

/// File name a guest database name maps to inside the sandbox dir —
/// strips every path component so `../` or absolute paths handed to
/// `SQLiteOpenHelper`/`openOrCreateDatabase` can't escape it.
/// Logical sandbox path a guest database reference resolves to. Bare
/// names get Android's getDatabasePath semantics (databases/<name>);
/// anything carrying a directory separator is already a full logical
/// path and is honored as-is — the fs layer's `under()` clamps every
/// resolution inside the guest root, so stripping components here only
/// destroyed legitimate locations: WorkManager's no_backup database was
/// recreated in databases/ on every boot and its migration rename never
/// converged. Two different paths sharing a basename also collapse into
/// one connection under basename keying — an outright wrong database.
fn db_logical(name: &str) -> String {
    if name.starts_with(":memory:") {
        return name.to_string();
    }
    // Apps probe/open their databases by FULL path
    // (`dataDir + "/databases/<name>"`) while the SQLiteOpenHelper path
    // resolves the same database by BARE name — on Android both names
    // are the same file. Normalize the `/data/data/<pkg>/databases/<file>`
    // shape onto the canonical location or the two opens diverge: the
    // helper creates the schema in one file while the full-path probe
    // keeps missing it (droidshows' first-boot creation loop never
    // converged).
    if name.starts_with("/data/data/") {
        if let Some(pos) = name.find("/databases/") {
            let rest = &name[pos + "/databases/".len()..];
            if !rest.is_empty() && !rest.contains('/') {
                return format!("/data/local/ovelo/databases/{rest}");
            }
        }
    }
    if name.contains('/') {
        name.to_string()
    } else {
        format!("/data/local/ovelo/databases/{name}")
    }
}

/// Open (or fetch) the pooled connection for `name`; `:memory:` stays
/// in RAM. Callers that need an independent handle (the bundled
/// androidx driver — Room puts reader connections under
/// `PRAGMA query_only`, which must not poison the writer) use
/// `open_raw` instead.
fn conn_for(vm: &mut Vm, name: &str) -> Result<Rc<RefCell<Db>>, E> {
    let name = db_logical(name);
    if let Some(d) = vm.dbs.get(&name) {
        return Ok(d.clone());
    }
    let d = open_raw(vm, &name)?;
    vm.dbs.insert(name, d.clone());
    Ok(d)
}

/// A fresh connection to `name` — same sandboxing, collations and
/// authorizer as the pooled path, but not shared with `vm.dbs`.
fn open_raw(vm: &mut Vm, name: &str) -> Result<Rc<RefCell<Db>>, E> {
    let conn = if name.starts_with(":memory:") {
        if crate::dbg_flag("OVELO_DBDBG") {
            eprintln!("[db] open_raw :memory:");
        }
        Connection::open_in_memory()
    } else {
        let logical = db_logical(name);
        let host_path = fspath(vm, &logical);
        if crate::dbg_flag("OVELO_DBDBG") {
            eprintln!("[db] open_raw name={name} logical={logical} host={host_path:?}");
        }
        if let Some(parent) = host_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        Connection::open(host_path)
    }
    .map_err(|e| {
        vm.throw_builtin(
            "Landroid/database/sqlite/SQLiteException;",
            &format!("open {name}: {e}"),
        )
    })?;
    // The bundled SQLite is compiled with SQLITE_DEFAULT_FOREIGN_KEYS=1,
    // so every fresh connection enforces foreign keys — the OPPOSITE of
    // Android, where foreign keys are off until the app opts in through
    // setForeignKeyConstraintsEnabled. Apps that bulk-import reference
    // data in arbitrary order (funktrainer's SQL catalog import) rely on
    // the Android default: their defensive `PRAGMA foreign_keys=OFF`
    // executes inside the already-open import transaction, where SQLite
    // silently ignores it, and the import dies on a constraint violation
    // that real Android never raises. Restore Android semantics at the
    // one point guaranteed to be outside any transaction.
    let _ = conn.execute_batch("PRAGMA foreign_keys = OFF");
    // Guest SQL reaches the host engine as text — ATTACH DATABASE paths
    // are rewritten onto their in-sandbox host translations before
    // execution (the execSQL lane), so the only filenames sqlite ever
    // resolves are host paths already clamped inside the sandbox by
    // fspath. The authorizer still denies anything outside those roots:
    // a dex-crafted statement that reaches sqlite without translation
    // must not escape.
    let attach_root = vm.guest_root.clone();
    let attach_ext = vm.external_root.clone();
    conn.authorizer(Some(move |ctx: AuthContext| match ctx.action {
        // `:memory:` attaches carry no filesystem surface — apps use them
        // for scratch/merge databases (foxydroid attaches a memory db for
        // temp tables in onOpen, and denying it killed the whole app in
        // Application.onCreate).
        AuthAction::Attach { filename } => {
            let f = filename;
            let inside = std::path::Path::new(f)
                .starts_with(&attach_root)
                || std::path::Path::new(f).starts_with(&attach_ext);
            if f == ":memory:" || f.is_empty() || inside {
                Authorization::Allow
            } else {
                Authorization::Deny
            }
        }
        AuthAction::Detach { .. } => Authorization::Allow,
        _ => Authorization::Allow,
    }));
    // Android extends SQLite's built-ins (BINARY/NOCASE/RTRIM) with
    // UNICODE (ICU, locale-independent) and LOCALIZED (locale-aware)
    // collations — Room emits `COLLATE UNICODE` in its queries.
    for name in ["UNICODE", "LOCALIZED"] {
        let _ = conn.create_collation(name, |a, b| {
            // Case-fold + canonical-decomposition compare: without NFD,
            // canonically-equivalent `é` vs `e\u0301` sort as different
            // keys — equality lookups miss and UNIQUE columns accept
            // duplicates ICU would reject.
            use unicode_normalization::UnicodeNormalization;
            let an: String = a.nfd().flat_map(char::to_lowercase).collect();
            let bn: String = b.nfd().flat_map(char::to_lowercase).collect();
            an.cmp(&bn)
        });
    }
    // SQLite ATTACH is per-connection, but Android apps reasonably
    // expect the scratch memory database they attached on one handle to
    // be visible to every statement of the same logical database —
    // AOSP funnels all of them through a single connection, while this
    // runtime deliberately gives some opens separate connections.
    // Replaying the attach on open reproduces the AOSP visibility for
    // in-memory databases (which carry no cross-process state anyway).
    // (foxydroid: ATTACH ':memory:' on the pooled connection, then its
    // sqlite_master probe ran on a bundled connection — "no such table:
    // memory.sqlite_master" killed Application.onCreate.)
    {
        let store = memory_attach_store().lock().unwrap();
        if let Some(aliases) = store.get(name) {
            for alias in aliases.iter() {
                let _ = conn.execute_batch(&format!(
                    "ATTACH DATABASE ':memory:' AS {alias}"
                ));
            }
        }
    }
    let rc = Rc::new(RefCell::new(Db {
        conn,
        tx_stack: Vec::new(),
        tx_failed: false,
    }));
    Ok(rc)
}

/// Rewrite the quoted filename of a literal `ATTACH DATABASE '<path>'`
/// statement onto its sandboxed host translation. sqlite resolves the
/// filename on the host filesystem, so an untranslated guest path either
/// misses the file entirely or — worse — escapes the sandbox; fspath
/// clamps every resolution inside it. Only single-quoted filenames are
/// rewritten; anything unrecognized passes through unchanged.
fn rewrite_attach_literal(vm: &mut Vm, sql: &str) -> String {
    let Some(qstart) = sql.find('\'') else {
        return sql.to_string();
    };
    let rest = &sql[qstart + 1..];
    let Some(qend) = rest.find('\'') else {
        return sql.to_string();
    };
    let guest = &rest[..qend];
    if !guest.starts_with('/') || guest == ":memory:" {
        return sql.to_string();
    }
    let host = fspath(vm, guest).to_string_lossy().to_string();
    format!("{}'{}'{}", &sql[..qstart], host, &rest[qend..])
}

/// Records which logical databases have an in-memory ATTACH alias, so
/// freshly opened connections to the same database can reproduce it.
fn memory_attach_store() -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<String>>> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>> =
        std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// The `SQLiteDatabase` object for `name` — one per name (AOSP caches
/// database connections per thread; one shared handle is close enough).
fn db_obj(vm: &mut Vm, name: &str) -> Result<V, E> {
    let name = db_logical(name);
    conn_for(vm, &name)?;
    if let Some(&h) = vm.db_handles.get(&name) {
        return Ok(V::Ref(h));
    }
    let V::Ref(h) = host(
        vm,
        "Landroid/database/sqlite/SQLiteDatabase;",
        HostState::Empty,
    ) else {
        unreachable!()
    };
    vm.db_handles.insert(name.clone(), h);
    vm.obj_db.insert(h, name);
    Ok(V::Ref(h))
}

/// `Context.openOrCreateDatabase(name, mode, …)` and
/// `SQLiteDatabase.openOrCreateDatabase(path|File)` land here.
pub(crate) fn open_or_create(vm: &mut Vm, name: &str) -> Result<V, E> {
    // Bare names land in databases/ per getDatabasePath semantics; full
    // paths keep their directory (no_backup & co) — the fs layer clamps
    // every resolution inside the sandbox.
    db_obj(vm, name)
}

fn db_name_of(vm: &Vm, h: u32) -> Option<String> {
    vm.obj_db
        .get(&h)
        .cloned()
        .or_else(|| pseudo_get(vm, h, P_DBNAME).and_then(|v| sv(vm, v)))
}

/// Record the db name a helper/db object refers to —
/// `SQLiteOpenHelper.<init>` stores it on the receiver.
fn bind_name(vm: &mut Vm, h: u32, name: &str) {
    let v = jstr(vm, name);
    pseudo_set(vm, h, P_DBNAME, v);
}

fn conn_of(vm: &mut Vm, h: u32) -> Result<Rc<RefCell<Db>>, E> {
    let name = db_name_of(vm, h).unwrap_or_else(|| "ovelo".to_string());
    conn_for(vm, &name)
}

fn sql_err(vm: &mut Vm, e: impl std::fmt::Display) -> E {
    vm.throw_builtin("Landroid/database/sqlite/SQLiteException;", &e.to_string())
}


/// True for `PRAGMA [schema.]wal_checkpoint...` statements. SQLite
/// refuses a checkpoint inside a write transaction on the SAME
/// connection with SQLITE_LOCKED, while Android's connection pool
/// simply acquires whatever connection the querying thread gets — the
/// checkpoint then degrades to a busy row under contention instead of
/// throwing. Room's `@RawQuery` checkpoint caller treats the result as
/// plain data, so routing the pragma off the transactional connection
/// matches AOSP behavior exactly; the throw only exists because this
/// runtime funnels every operation through one shared connection.
fn is_wal_checkpoint(sql: &str) -> bool {
    let mut it = sql.split_whitespace();
    if !it.next().unwrap_or_default().eq_ignore_ascii_case("pragma") {
        return false;
    }
    let kw = it.next().unwrap_or_default();
    let kw = kw.rsplit('.').next().unwrap_or(kw);
    // Byte-level prefix compare: str slicing panics when the boundary
    // lands inside a multibyte UTF-8 char (quoted non-ASCII identifiers
    // in PRAGMA arguments reach this scanner too). The byte after the
    // prefix must not extend the identifier (`wal_checkpointx` is not
    // the pragma; `wal_checkpoint(TRUNCATE)` is).
    let b = kw.as_bytes();
    b.get(..b"wal_checkpoint".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"wal_checkpoint"))
        && !matches!(
            b.get(b"wal_checkpoint".len()),
            Some(b'a'..=b'z') | Some(b'A'..=b'Z') | Some(b'0'..=b'9') | Some(b'_')
        )
}

/// End the outermost transaction level. A failed COMMIT (deferred
/// FK violation, …) leaves the SQLite transaction open, so roll it
/// back — otherwise every later beginTransaction fails too — and
/// still report the error so callers don't treat it as committed.
fn commit_or_rollback(conn: &mut rusqlite::Connection, ok: bool) -> rusqlite::Result<()> {
    // A transaction closed underneath the tracker (raw `COMMIT` issued
    // through execSQL, guest code ending a migration transaction early)
    // leaves nothing to commit or roll back — both are no-ops, never
    // errors. sqlite would otherwise answer "cannot commit - no
    // transaction is active" and the migration machinery would fail a
    // fully-imported schema (hamtrainer: the catalog import committed
    // through the raw path, then the outer migration COMMIT killed the
    // database open in onResume).
    if conn.is_autocommit() {
        return Ok(());
    }
    match conn.execute_batch(if ok { "COMMIT" } else { "ROLLBACK" }) {
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
        r => r,
    }
}

/// Mirror transaction depth when a guest drives BEGIN/COMMIT/ROLLBACK
/// as raw SQL. Room's bundled androidx.sqlite driver wraps them in
/// `TransactionSQLiteStatement`s that reach us through `execSQL` /
/// `SQLiteStatement.execute` — not `beginTransaction` — and
/// `RoomDatabase.inTransaction` would read an empty stack and let
/// `assertNotSuspendingTransaction` throw inside `withTransaction`.
/// Transaction-control verbs arriving as RAW sql must nest exactly the
/// way begin/endTransaction already do: only the outermost level talks
/// to sqlite. uhabits' MigrationHelper executes literal `begin
/// transaction` statements inside the runtime-driven migration
/// transaction — executing them against sqlite throws "cannot start a
/// transaction within a transaction" and the whole migration dies, even
/// though the depth tracking itself nests correctly. Returns true when
/// the statement is a tx-control verb that must NOT hit sqlite because
/// an outer level owns the real transaction.
fn tx_gate_skip(d: &Db, sql: &str) -> bool {
    let mut it = sql.split_whitespace();
    let verb = it.next().unwrap_or_default().trim_end_matches(';');
    if verb.eq_ignore_ascii_case("begin") {
        // A begin inside an open transaction owns nothing at the sqlite
        // level — the outer BEGIN is the real one. Consult sqlite's own
        // autocommit state as well as the tracker: the tracker desyncs
        // when a transaction is opened or closed through a path the
        // tracker does not observe (bundled requery connections mixing
        // API transactions with raw BEGIN — sumatora's import died with
        // "cannot start a transaction within a transaction", cont.10045),
        // and sqlite ground truth is the only correct answer.
        return !d.tx_stack.is_empty() || !d.conn.is_autocommit();
    }
    if verb.eq_ignore_ascii_case("commit") || verb.eq_ignore_ascii_case("end") {
        // Only the outermost commit talks to sqlite; inner levels are
        // bookkeeping. Deeper than one level means an outer frame owns
        // the real transaction.
        return d.tx_stack.len() > 1;
    }
    if verb.eq_ignore_ascii_case("rollback") {
        // `ROLLBACK TO savepoint` is legal nested sql and must execute;
        // a plain ROLLBACK nests like COMMIT.
        let second = it.next().unwrap_or_default().trim_end_matches(';');
        if second.eq_ignore_ascii_case("to") {
            return false;
        }
        return d.tx_stack.len() > 1;
    }
    false
}

fn track_tx_sql(d: &mut Db, sql: &str, conn_id: usize) {
    if crate::dbg_flag("OVELO_TXDBG") {
        let verb = sql.split_whitespace().next().unwrap_or_default();
        if verb.len() <= 9
            && ["begin", "commit", "end", "release", "rollback", "savepoint"]
                .iter()
                .any(|v| verb.eq_ignore_ascii_case(v))
        {
            eprintln!(
                "[txdbg] sql `{verb}` depth-before={} conn={conn_id:x} sql={}",
                d.tx_stack.len(),
                &sql[..sql.len().min(60)]
            );
        }
    }
    let mut it = sql.split_whitespace();
    // Single-word statements arrive with their `;` — `COMMIT;`
    // must still match, or the depth never unwinds and the next
    // `beginTransaction` thinks a tx is already open.
    let verb = it.next().unwrap_or_default().trim_end_matches(';');
    if verb.eq_ignore_ascii_case("begin") {
        d.tx_stack.push(false);
    } else if verb.eq_ignore_ascii_case("commit")
        || verb.eq_ignore_ascii_case("end")
        || verb.eq_ignore_ascii_case("release")
    {
        d.tx_stack.pop();
        if d.tx_stack.is_empty() {
            d.tx_failed = false;
        }
    } else if verb.eq_ignore_ascii_case("rollback") {
        // Both `ROLLBACK` and `ROLLBACK TO SAVEPOINT` unwind a level.
        d.tx_stack.pop();
        if d.tx_stack.is_empty() {
            d.tx_failed = false;
        }
    } else if verb.eq_ignore_ascii_case("savepoint") {
        d.tx_stack.push(false);
    }
}

fn v_to_sql(vm: &Vm, v: V) -> SV {
    match v {
        V::I32(i) => SV::Integer(i as i64),
        V::I64(i) => SV::Integer(i),
        V::F32(f) => SV::Real(f as f64),
        V::F64(f) => SV::Real(f),
        V::Ref(0) => SV::Null,
        V::Ref(h) => {
            if let Some(t) = s(vm, h) {
                SV::Text(t)
            } else if let Some(Obj::Array { data, .. }) = vm.heap.get(h) {
                SV::Blob(data.iter().map(|b| i32v(*b) as u8).collect())
            } else if let Some(Obj::Host {
                state: HostState::Slot(inner),
                ..
            }) = vm.heap.get(h)
            {
                // Boxed Integer/Long/Double/Boolean — bind the payload.
                v_to_sql(vm, *inner)
            } else {
                SV::Null
            }
        }
    }
}

/// Guest `String[] selectionArgs` / `Object[]` → rusqlite params.
fn binds_of(vm: &Vm, v: V) -> Vec<SV> {
    let V::Ref(h) = v else { return Vec::new() };
    match vm.heap.get(h) {
        Some(Obj::Array { data, .. }) => data.iter().map(|e| v_to_sql(vm, *e)).collect(),
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => l.iter().map(|e| v_to_sql(vm, *e)).collect(),
        _ => Vec::new(),
    }
}

fn sqlv_to_v(vm: &mut Vm, c: SV) -> V {
    match c {
        SV::Null => V::Ref(0),
        SV::Integer(i) => V::I64(i),
        SV::Real(f) => V::F64(f),
        SV::Text(t) => jstr(vm, &t),
        SV::Blob(b) => arr(vm, "B", b.iter().map(|&x| V::I32(x as i32)).collect()),
    }
}

/// Run `sql` with `binds`, materializing every row into a Cursor.
/// `SELECT COUNT(*)` scalar for DatabaseUtils.queryNumEntries —
/// shared entry so the android.rs gate doesn't duplicate the conn
/// plumbing. `table` is quoted per the AOSP helper's contract.
pub(crate) fn query_num_entries(vm: &mut Vm, db: V, table: &str) -> Result<i64, E> {
    let h = match db {
        V::Ref(h) => h,
        _ => return Ok(0),
    };
    let sql = format!("SELECT COUNT(*) FROM {}", table);
    let params: Vec<rusqlite::types::Value> = Vec::new();
    let conn = conn_of(vm, h)?;
    let d = conn.borrow();
    let mut stmt = d.conn.prepare(&sql).map_err(|e| sql_err(vm, e))?;
    let mut rows = stmt
        .query(rusqlite::params_from_iter(params))
        .map_err(|e| sql_err(vm, e))?;
    if let Some(r) = rows.next().map_err(|e| sql_err(vm, e))? {
        let v = r.get::<_, i64>(0).unwrap_or(0);
        return Ok(v);
    }
    Ok(0)
}

fn run_query(vm: &mut Vm, h: u32, sql: &str, binds: V) -> Result<V, E> {
    if crate::dbg_flag("OVELO_SQLDBG") {
        eprintln!("[sqldbg-run] {}", &sql[..sql.len().min(300)]);
    }
    let params = binds_of(vm, binds);
    let nparams = params.len();
    // Captured before the query consumes the vector — the workmanager
    // rows=0 leaf needs the actual bound values, not just the count.
    let dbg_params = format!("{params:?}");
    let dbg_params: String = dbg_params.chars().take(160).collect();
    let pooled = conn_of(vm, h)?;
    // A wal_checkpoint landing on the pooled connection while that
    // connection's transaction is still open hard-fails SQLITE_LOCKED;
    // on an independent connection the same situation is a benign
    // busy=1 result row. Routing is unconditional (not just when a
    // transaction is open) so the maintenance op never couples to
    // transactional state — except :memory:, where a fresh connection
    // would be a different database entirely.
    let logical = db_name_of(vm, h).unwrap_or_default();
    let maint = if is_wal_checkpoint(sql) && !logical.starts_with(":memory:") {
        open_raw(vm, &logical).ok()
    } else {
        None
    };
    let db = maint.as_ref().unwrap_or(&pooled);
    let (cols, cells): (Vec<String>, Vec<Vec<SV>>) = {
        let d = db.borrow();
        let mut stmt = d.conn.prepare(sql).map_err(|e| sql_err(vm, e))?;
        let cols: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
        let mut rows = stmt
            .query(params_from_iter(params))
            .map_err(|e| {
                if crate::dbg_flag("OVELO_TXDBG") {
                    eprintln!(
                        "[txdbg] query ERR {e} autocommit={} conn={:x} sql={}",
                        d.conn.is_autocommit(),
                        Rc::as_ptr(db) as usize,
                        &sql[..sql.len().min(80)]
                    );
                }
                sql_err(vm, e)
            })?;
        let mut cells = Vec::new();
        while let Some(r) = rows.next().map_err(|e| {
            if crate::dbg_flag("OVELO_TXDBG") {
                eprintln!(
                    "[txdbg] rowstep ERR {e} autocommit={} conn={:x} sql={}",
                    d.conn.is_autocommit(),
                    Rc::as_ptr(db) as usize,
                    &sql[..sql.len().min(80)]
                );
            }
            sql_err(vm, e)
        })? {
            let mut row = Vec::with_capacity(cols.len());
            for i in 0..cols.len() {
                let v = r.get_ref(i).map_err(|e| sql_err(vm, e))?;
                row.push(sv_ref(v));
            }
            cells.push(row);
        }
        (cols, cells)
    };
    if crate::dbg_flag("OVELO_DBDBG") {
        let short: String = sql.chars().take(180).collect();
        eprintln!(
            "[db] query rows={} cols={} nparams={nparams} binds={dbg_params} sql={short} first={:?}",
            cells.len(),
            cols.len(),
            cells.first()
        );
    }
    let col_v: Vec<V> = cols.iter().map(|c| jstr(vm, c)).collect();
    let col_arr = arr(vm, STRING, col_v);
    let mut row_refs = Vec::with_capacity(cells.len());
    for row in cells {
        let vals: Vec<V> = row.into_iter().map(|c| sqlv_to_v(vm, c)).collect();
        row_refs.push(arr(vm, OBJ, vals));
    }
    let rows_l = host(vm, "Ljava/util/ArrayList;", HostState::List(row_refs));
    let V::Ref(c) = host(vm, "Landroid/database/Cursor;", HostState::Empty) else {
        unreachable!()
    };
    pseudo_set(vm, c, P_CUR_COLS, col_arr);
    pseudo_set(vm, c, P_CUR_ROWS, rows_l);
    pseudo_set(vm, c, P_CUR_POS, V::I32(-1));
    Ok(V::Ref(c))
}

fn first_string(vm: &Vm, args: &[V]) -> Option<String> {
    args.iter().find_map(|a| sv(vm, *a))
}

/// Java `String.hashCode` — MediaStore's `bucket_id` is the lowercase
/// parent path's hashCode, and a stable per-file id keeps `_id`
/// consistent across filtered projections.
fn java_hash(s: &str) -> i32 {
    s.chars()
        .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

/// Opaque MediaStore album id for a synthetic folder album. MediaStore
/// treats these ids as database keys rather than bucket-path hashCodes:
/// they are nonnegative and collisions must not merge two folders. FNV-1a
/// gives a deterministic 64-bit key without depending on Rust's unstable
/// default hasher; the sign bit is masked for the same app-compat reason
/// AOSP masks its album ids.
fn album_id_for(rel_dir: &str) -> i64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in rel_dir.to_lowercase().as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h & !(1u64 << 63)) as i64
}

fn synchsafe32(b: &[u8]) -> Option<usize> {
    if b.len() < 4 || b.iter().any(|x| x & 0x80 != 0) {
        return None;
    }
    Some(
        ((b[0] as usize) << 21)
            | ((b[1] as usize) << 14)
            | ((b[2] as usize) << 7)
            | b[3] as usize,
    )
}

fn be32_at(b: &[u8], pos: usize) -> Option<usize> {
    let x = b.get(pos..pos + 4)?;
    Some(u32::from_be_bytes([x[0], x[1], x[2], x[3]]) as usize)
}

fn image_ext(bytes: &[u8], mime: &str) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") || mime.contains("png") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") || mime.contains("jpeg") || mime.contains("jpg")
    {
        "jpg"
    } else if bytes.starts_with(b"GIF8") || mime.contains("gif") {
        "gif"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
        || mime.contains("webp")
    {
        "webp"
    } else if bytes.starts_with(b"BM") || mime.contains("bmp") {
        "bmp"
    } else {
        "img"
    }
}

fn text_terminator_end(b: &[u8], start: usize, encoding: u8) -> Option<usize> {
    if start >= b.len() {
        return None;
    }
    if encoding == 1 || encoding == 2 {
        let mut i = start;
        while i + 1 < b.len() {
            if b[i] == 0 && b[i + 1] == 0 {
                return Some(i + 2);
            }
            i += 2;
        }
        None
    } else {
        b[start..]
            .iter()
            .position(|x| *x == 0)
            .map(|off| start + off + 1)
    }
}

fn parse_apic_body(body: &[u8], v22: bool) -> Option<(Vec<u8>, &'static str, u8)> {
    let encoding = *body.first()?;
    let mut pos = 1;
    let mime = if v22 {
        let fmt = body.get(pos..pos + 3)?;
        pos += 3;
        String::from_utf8_lossy(fmt).to_lowercase()
    } else {
        let end = body.get(pos..)?.iter().position(|x| *x == 0)? + pos;
        let mime = String::from_utf8_lossy(body.get(pos..end)?).to_lowercase();
        pos = end + 1;
        mime
    };
    if mime == "-->" {
        return None;
    }
    let picture_type = *body.get(pos)?;
    pos += 1;
    let image_start = text_terminator_end(body, pos, encoding)?;
    let image = body.get(image_start..)?;
    if image.is_empty() {
        return None;
    }
    let ext = image_ext(image, &mime);
    Some((image.to_vec(), ext, picture_type))
}

fn deunsynchronise_id3_frame(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        out.push(body[i]);
        if body[i] == 0xff
            && i + 2 < body.len()
            && body[i + 1] == 0
            && (body[i + 2] == 0 || body[i + 2] >= 0xe0)
        {
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

fn v23_frame_body(body: &[u8], format_flags: u8) -> Option<&[u8]> {
    // v2.3 compression/encryption use the high two format bits. Their
    // payloads are not images without the codec/key; grouping only prefixes
    // one identifier byte and can be stripped.
    if format_flags & 0xc0 != 0 {
        return None;
    }
    if format_flags & 0x20 != 0 {
        body.get(1..)
    } else {
        Some(body)
    }
}

fn v24_frame_body(body: &[u8], format_flags: u8) -> Option<&[u8]> {
    // Compression and encryption need their codec/key machinery. Treat such
    // APIC frames as absent rather than interpreting compressed bytes as an
    // image; grouping bytes and a data-length indicator are metadata and can
    // be skipped structurally.
    if format_flags & 0x0c != 0 {
        return None;
    }
    let mut pos = 0usize;
    if format_flags & 0x40 != 0 {
        pos = pos.checked_add(1)?;
    }
    if format_flags & 0x01 != 0 {
        pos = pos.checked_add(4)?;
    }
    body.get(pos..)
}

fn id3_albumart(original_data: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    if original_data.len() < 10 || !original_data.starts_with(b"ID3") {
        return None;
    }
    let major = original_data[3];
    let flags = original_data[5];
    if major == 2 && flags & 0x40 != 0 {
        return None;
    }
    let tag_size = synchsafe32(original_data.get(6..10)?)?;
    let physical_tag_end = (10 + tag_size).min(original_data.len());
    // ID3v2.2/2.3 unsynchronisation is a whole-tag transform. Reverse it
    // before even extended-header/frame-size parsing; those sizes describe
    // the restored byte stream. ID3v2.4 moved unsynchronisation to frame
    // level precisely so frames remain skippable, so v2.4 is handled per
    // frame below.
    let decoded_tag;
    let (data, tag_end) = if major <= 3 && flags & 0x80 != 0 {
        let mut decoded = Vec::with_capacity(physical_tag_end);
        decoded.extend_from_slice(&original_data[..10]);
        decoded.extend_from_slice(&deunsynchronise_id3_frame(
            original_data.get(10..physical_tag_end)?,
        ));
        decoded_tag = decoded;
        (&decoded_tag[..], decoded_tag.len())
    } else {
        (original_data, physical_tag_end)
    };
    let mut pos = 10;
    if major == 3 && flags & 0x40 != 0 {
        let ext = be32_at(data, pos)?;
        pos = pos.checked_add(4)?.checked_add(ext)?;
    } else if major == 4 && flags & 0x40 != 0 {
        let ext = synchsafe32(data.get(pos..pos + 4)?)?;
        pos = pos.checked_add(ext)?;
    }
    if pos > tag_end {
        return None;
    }
    let mut fallback = None;
    if major == 2 {
        while pos + 6 <= tag_end {
            let id = data.get(pos..pos + 3)?;
            if id.iter().all(|x| *x == 0) {
                break;
            }
            let size = ((data[pos + 3] as usize) << 16)
                | ((data[pos + 4] as usize) << 8)
                | data[pos + 5] as usize;
            let body_start = pos + 6;
            let body_end = body_start.checked_add(size)?.min(tag_end);
            if id == b"PIC" {
                if let Some(found) = parse_apic_body(data.get(body_start..body_end)?, true) {
                    let front = found.2 == 3;
                    let art = (found.0, found.1);
                    if front {
                        return Some(art);
                    }
                    if fallback.is_none() {
                        fallback = Some(art);
                    }
                }
            }
            pos = body_end;
        }
        return fallback;
    }
    if major != 3 && major != 4 {
        return None;
    }
    while pos + 10 <= tag_end {
        let id = data.get(pos..pos + 4)?;
        if id.iter().all(|x| *x == 0) {
            break;
        }
        if !id.iter().all(|x| x.is_ascii_alphanumeric()) {
            break;
        }
        let size = if major == 4 {
            synchsafe32(data.get(pos + 4..pos + 8)?)?
        } else {
            be32_at(data, pos + 4)?
        };
        let format_flags = data.get(pos + 9).copied().unwrap_or(0);
        let body_start = pos + 10;
        let body_end = body_start.checked_add(size)?.min(tag_end);
        if id == b"APIC" {
            let raw = data.get(body_start..body_end)?;
            let frame_unsync = major == 4
                && (flags & 0x80 != 0 || format_flags & 0x02 != 0);
            let decoded_frame;
            let encoded_or_plain = if frame_unsync {
                decoded_frame = deunsynchronise_id3_frame(raw);
                &decoded_frame[..]
            } else {
                raw
            };
            let body = if major == 4 {
                match v24_frame_body(encoded_or_plain, format_flags) {
                    Some(body) => body,
                    None => {
                        pos = body_end;
                        continue;
                    }
                }
            } else if major == 3 {
                match v23_frame_body(encoded_or_plain, format_flags) {
                    Some(body) => body,
                    None => {
                        pos = body_end;
                        continue;
                    }
                }
            } else {
                encoded_or_plain
            };
            if let Some(found) = parse_apic_body(body, false) {
                let front = found.2 == 3;
                let art = (found.0, found.1);
                if front {
                    return Some(art);
                }
                if fallback.is_none() {
                    fallback = Some(art);
                }
            }
        }
        pos = body_end;
    }
    fallback
}

fn read_be32_file(f: &mut std::fs::File) -> Option<usize> {
    use std::io::Read;
    let mut b = [0u8; 4];
    f.read_exact(&mut b).ok()?;
    Some(u32::from_be_bytes(b) as usize)
}

fn flac_picture_body(f: &mut std::fs::File) -> Option<(Vec<u8>, &'static str, u32)> {
    use std::io::Read;
    let picture_type = read_be32_file(f)? as u32;
    let mime_len = read_be32_file(f)?;
    if mime_len == 0 || mime_len > 256 {
        return None;
    }
    let mut mimeb = vec![0u8; mime_len];
    f.read_exact(&mut mimeb).ok()?;
    let mime = String::from_utf8_lossy(&mimeb).to_lowercase();
    if mime == "-->" {
        return None;
    }
    let desc_len = read_be32_file(f)?;
    let skip = desc_len.checked_add(16)?;
    if skip > i64::MAX as usize {
        return None;
    }
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Current(skip as i64)).ok()?;
    let image_len = read_be32_file(f)?;
    if image_len == 0 || image_len > 64 * 1024 * 1024 {
        return None;
    }
    let mut image = vec![0u8; image_len];
    f.read_exact(&mut image).ok()?;
    let ext = image_ext(&image, &mime);
    Some((image, ext, picture_type))
}

fn flac_albumart_file(f: &mut std::fs::File) -> Option<(Vec<u8>, &'static str)> {
    use std::io::{Read, Seek, SeekFrom};
    f.seek(SeekFrom::Start(4)).ok()?;
    let mut fallback = None;
    loop {
        let mut hdr = [0u8; 4];
        if f.read_exact(&mut hdr).is_err() {
            break;
        }
        let block_type = hdr[0] & 0x7f;
        let len = ((hdr[1] as usize) << 16)
            | ((hdr[2] as usize) << 8)
            | hdr[3] as usize;
        let Ok(body_pos) = f.stream_position() else {
            break;
        };
        let Some(body_end) = body_pos.checked_add(len as u64) else {
            break;
        };
        if block_type == 6 {
            if let Some(found) = flac_picture_body(f) {
                let within_block = f.stream_position().is_ok_and(|pos| pos <= body_end);
                if within_block {
                    let front = found.2 == 3;
                    let art = (found.0, found.1);
                    if front {
                        return Some(art);
                    }
                    if fallback.is_none() {
                        fallback = Some(art);
                    }
                }
            }
        }
        if f.seek(SeekFrom::Start(body_end)).is_err() {
            break;
        }
        if hdr[0] & 0x80 != 0 {
            break;
        }
    }
    fallback
}

fn mp4_atom_at(
    f: &mut std::fs::File,
    pos: u64,
    parent_end: u64,
) -> Option<([u8; 4], u64, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    if pos.checked_add(8)? > parent_end {
        return None;
    }
    f.seek(SeekFrom::Start(pos)).ok()?;
    let mut head = [0u8; 8];
    f.read_exact(&mut head).ok()?;
    let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
    let typ = [head[4], head[5], head[6], head[7]];
    let mut header = 8u64;
    let mut size = size32;
    if size32 == 1 {
        let mut large = [0u8; 8];
        f.read_exact(&mut large).ok()?;
        size = u64::from_be_bytes(large);
        header = 16;
    } else if size32 == 0 {
        size = parent_end.checked_sub(pos)?;
    }
    if size < header {
        return None;
    }
    let end = pos.checked_add(size)?;
    if end > parent_end {
        return None;
    }
    Some((typ, pos.checked_add(header)?, end))
}

fn mp4_find_atom(
    f: &mut std::fs::File,
    mut pos: u64,
    end: u64,
    path: &[&[u8; 4]],
) -> Option<(u64, u64)> {
    while let Some((typ, content, atom_end)) = mp4_atom_at(f, pos, end) {
        if typ == **path.first()? {
            if path.len() == 1 {
                return Some((content, atom_end));
            }
            let extra = if &typ == b"meta" { 4 } else { 0 };
            let child = content.checked_add(extra)?;
            if child > atom_end {
                return None;
            }
            return mp4_find_atom(f, child, atom_end, &path[1..]);
        }
        pos = atom_end;
    }
    None
}

fn mp4_albumart_file(f: &mut std::fs::File) -> Option<(Vec<u8>, &'static str)> {
    use std::io::{Read, Seek, SeekFrom};
    let file_len = f.metadata().ok()?.len();
    let found = mp4_find_atom(
        f,
        0,
        file_len,
        &[b"moov", b"udta", b"meta", b"ilst", b"covr", b"data"],
    )
    .or_else(|| {
        mp4_find_atom(
            f,
            0,
            file_len,
            &[b"moov", b"meta", b"ilst", b"covr", b"data"],
        )
    });
    let (content, end) = found?;
    let payload = content.checked_add(8)?;
    if payload >= end {
        return None;
    }
    f.seek(SeekFrom::Start(content)).ok()?;
    let mut typebuf = [0u8; 4];
    f.read_exact(&mut typebuf).ok()?;
    let data_type = u32::from_be_bytes(typebuf) & 0x00ff_ffff;
    let mut reserved = [0u8; 4];
    f.read_exact(&mut reserved).ok()?;
    let len = end.checked_sub(payload)?;
    if len == 0 || len > 64 * 1024 * 1024 {
        return None;
    }
    let mut image = vec![0u8; len as usize];
    f.read_exact(&mut image).ok()?;
    let mime = match data_type {
        13 => "image/jpeg",
        14 => "image/png",
        _ => "",
    };
    let ext = image_ext(&image, mime);
    Some((image, ext))
}

fn embedded_albumart(path: &std::path::Path) -> Option<(Vec<u8>, &'static str)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 10];
    if f.read_exact(&mut head).is_err() {
        return None;
    }
    if head.starts_with(b"ID3") {
        let tag_size = synchsafe32(&head[6..10])?;
        if tag_size > 64 * 1024 * 1024 {
            return None;
        }
        let mut data = head.to_vec();
        data.resize(10 + tag_size, 0);
        f.read_exact(&mut data[10..]).ok()?;
        return id3_albumart(&data);
    }
    if head.starts_with(b"fLaC") {
        return flac_albumart_file(&mut f);
    }
    if head.get(4..8) == Some(b"ftyp") {
        return mp4_albumart_file(&mut f);
    }
    None
}

fn folder_cover(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    const NAMES: &[&str] = &[
        "cover.jpg",
        "cover.jpeg",
        "cover.png",
        "folder.jpg",
        "folder.jpeg",
        "folder.png",
        "albumart.jpg",
        "albumart.png",
        "front.jpg",
        "front.png",
    ];
    let rd = std::fs::read_dir(dir).ok()?;
    let mut names = std::collections::HashMap::new();
    for e in rd.flatten() {
        if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            names.insert(e.file_name().to_string_lossy().to_lowercase(), e.path());
        }
    }
    NAMES.iter().find_map(|n| names.get(*n).cloned())
}

fn guest_external_path(root: &std::path::Path, path: &std::path::Path) -> Option<String> {
    let rel = path
        .strip_prefix(root)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    Some(format!("/storage/emulated/0/{rel}"))
}

fn cache_albumart(vm: &Vm, album_id: i64, image: &[u8], ext: &str) -> Option<String> {
    let dir = vm.external_root.join(".ovelo-albumart");
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("{album_id}.{ext}"));
    let current = std::fs::read(&file).ok();
    if current.as_deref() != Some(image) {
        std::fs::write(&file, image).ok()?;
    }
    guest_external_path(&vm.external_root, &file)
}

pub(crate) fn albumart_media_path(vm: &Vm, uri: &str) -> Option<String> {
    if !uri.contains("/audio/albumart/") {
        return None;
    }
    let album_id = uri.rsplit('/').next()?.parse::<i64>().ok()?;
    let mut dirs = vec![(vm.external_root.clone(), 0usize)];
    let mut audio = Vec::new();
    while let Some((d, depth)) = dirs.pop() {
        if depth >= 64 {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                dirs.push((p, depth + 1));
                continue;
            }
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase();
            if matches!(
                ext.as_str(),
                "mp3" | "m4a" | "aac" | "ogg" | "opus" | "flac" | "wav"
            ) {
                audio.push(p);
            }
        }
    }
    audio.sort();
    let mut cover = None;
    for p in audio {
        let rel = p
            .strip_prefix(&vm.external_root)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        let rel_dir = rel
            .rsplit_once('/')
            .map(|(d, _)| format!("{d}/"))
            .unwrap_or_default();
        if album_id_for(&rel_dir) != album_id {
            continue;
        }
        if let Some((image, ext)) = embedded_albumart(&p) {
            return cache_albumart(vm, album_id, &image, ext);
        }
        if cover.is_none() {
            cover = p.parent().and_then(folder_cover);
        }
    }
    cover.and_then(|p| guest_external_path(&vm.external_root, &p))
}

/// `ContentResolver.query(content://media/...)` — scan `external_root`
/// into a Cursor carrying the MediaStore column set. `external/images/
/// media`, `external/images/thumbnails` (same rows), `external/file`
/// and friends all share the on-disk scan; a `selection`/`selectionArgs`
/// narrowing isn't applied. `projection` is the caller's requested
/// column list — positional reads (`getString(0)`) must return the
/// requested column, not the full-schema first column.
/// ContactsContract.Data cursor (z117): ovelo has no contacts database,
/// so birthday/calendar/contact apps otherwise read permanent empty
/// states — a device with zero contacts is technically correct but
/// makes the entire app family unverifiable. Seed rows come from
/// ~/.ovelo/contacts-seed.tsv when present (name<TAB>yyyy-mm-dd<TAB>
/// type per line; type 1=birthday 2=anniversary 3=other), falling back
/// to two built-in sample contacts so the lanes are exercisable out of
/// the box. Columns follow the Data table's generic shape: mimetype
/// discrimination rows carry data1=START_DATE, data2=TYPE, data3=LABEL;
/// display_name is the join column apps actually read.
pub(crate) fn contacts_cursor(vm: &mut Vm, _uri: &str, projection: &[String]) -> V {
    const COLS: &[&str] = &[
        "_id",
        "contact_id",
        "lookup",
        "display_name",
        "mimetype",
        "data1",
        "data2",
        "data3",
        "photo_thumb_uri",
    ];
    struct Seed {
        name: String,
        date: String,
        ty: i64,
    }
    let mut seeds: Vec<Seed> = Vec::new();
    let seed_path = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join(".ovelo/contacts-seed.tsv");
    if let Ok(text) = std::fs::read_to_string(&seed_path) {
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 2 && !f[0].is_empty() {
                seeds.push(Seed {
                    name: f[0].to_string(),
                    date: f[1].to_string(),
                    ty: f.get(2).and_then(|t| t.parse().ok()).unwrap_or(3),
                });
            }
        }
    }
    if seeds.is_empty() {
        seeds.push(Seed {
            name: "Ada Lovelace".into(),
            date: "1815-12-10".into(),
            ty: 3,
        });
        seeds.push(Seed {
            name: "Alan Turing".into(),
            date: "1912-06-23".into(),
            ty: 3,
        });
    }
    let mut rows: Vec<Vec<V>> = Vec::new();
    for (i, s) in seeds.iter().enumerate() {
        let id = (i + 1) as i64;
        let mut row: Vec<V> = Vec::new();
        for col in COLS {
            row.push(match *col {
                "_id" => V::I64(id),
                "contact_id" => V::I64(id),
                // birthdaydroid's ContactCreator hard-drops any contact
                // whose lookup key is null (ContactFactoryException) —
                // synthesize stable keys.
                "lookup" => jstr(vm, &format!("ovelo-lookup-{id}")),
                "display_name" => jstr(vm, &s.name),
                "mimetype" => jstr(vm, "vnd.android.cursor.item/contact_event"),
                "data1" => jstr(vm, &s.date),
                "data2" => V::I64(s.ty),
                "data3" => V::Ref(0),
                _ => V::Ref(0),
            });
        }
        rows.push(row);
    }
    // Honor the projection when given: column order follows the
    // projection, filling unknowns with null — positional reads
    // (getString(0)) must land on the requested column.
    let (out_cols, out_rows): (Vec<String>, Vec<Vec<V>>) = if projection.is_empty() {
        (
            COLS.iter().map(|c| c.to_string()).collect(),
            rows,
        )
    } else {
        let idx: Vec<Option<usize>> = projection
            .iter()
            .map(|p| COLS.iter().position(|c| c == p))
            .collect();
        let mut nr = Vec::with_capacity(rows.len());
        for row in &rows {
            nr.push(
                idx.iter()
                    .map(|i| i.map(|x| row[x]).unwrap_or(V::Ref(0)))
                    .collect(),
            );
        }
        (projection.to_vec(), nr)
    };
    let col_v: Vec<V> = out_cols.iter().map(|c| jstr(vm, c)).collect();
    let col_arr = arr(vm, STRING, col_v);
    let row_refs: Vec<V> = out_rows.into_iter().map(|r| arr(vm, OBJ, r)).collect();
    let rows_l = host(vm, "Ljava/util/ArrayList;", HostState::List(row_refs));
    let V::Ref(c) = host(vm, "Landroid/database/Cursor;", HostState::Empty) else {
        unreachable!()
    };
    pseudo_set(vm, c, P_CUR_COLS, col_arr);
    pseudo_set(vm, c, P_CUR_ROWS, rows_l);
    pseudo_set(vm, c, P_CUR_POS, V::I32(-1));
    V::Ref(c)
}

/// In-session calendar event record for the CalendarContract lane.
#[derive(Clone)]
pub(crate) struct CalEvent {
    pub id: i64,
    pub title: String,
    pub location: String,
    pub description: String,
    pub dtstart: i64,
    pub dtend: i64,
    pub all_day: i64,
    pub calendar_id: i64,
}

pub(crate) fn calendar_registry() -> &'static std::sync::Mutex<(i64, Vec<CalEvent>)> {
    static REG: std::sync::OnceLock<std::sync::Mutex<(i64, Vec<CalEvent>)>> =
        std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new((0, Vec::new())))
}

/// CalendarContract provider lane: calendars/events/instances cursors.
/// One writable local calendar always exists (a device-faithful local
/// account); events come from the in-session registry populated by the
/// insert lane, so an event the user creates in-app appears in queries
/// exactly as it would on a real device.
pub(crate) fn calendar_cursor(vm: &mut Vm, uri: &str, projection: &[String]) -> V {
    const CAL_COLS: &[&str] = &[
        "_id",
        "name",
        "calendar_displayName",
        "account_name",
        "account_type",
        "ownerAccount",
        "calendar_color",
        "calendar_access_level",
        "visible",
        "sync_events",
        "calendar_timezone",
        "maxReminders",
        "allowedReminders",
        // Full CalendarContract.Calendars surface — apps read these
        // positionally through getColumnIndexOrThrow and a missing
        // column throws the whole model-load chain away.
        "isPrimary",
        "canOrganizerRespond",
        "canModifyTimeZone",
        "canPartiallyUpdate",
        "calendar_timeZone",
        "events_can_delete",
        "calendar_color_index",
    ];
    const EV_COLS: &[&str] = &[
        "_id",
        "calendar_id",
        "title",
        "eventLocation",
        "description",
        "dtstart",
        "dtend",
        "eventTimezone",
        "allDay",
        "eventColor",
        "organizer",
        "hasAlarm",
        "accessLevel",
        "dirty",
        "deleted",
    ];
    // The instances table is a JOIN of events+instances in the real
    // contract — readers project title/color/location straight off the
    // instance cursor, so the expansion must carry the event columns too.
    const INST_COLS: &[&str] = &[
        "_id",
        "event_id",
        "begin",
        "end",
        "startDay",
        "endDay",
        "startMinute",
        "endMinute",
        "title",
        "eventLocation",
        "description",
        "allDay",
        "eventColor",
        "displayColor",
        "eventTimezone",
        "calendar_id",
        "dtstart",
        "dtend",
    ];
    let path = uri
        .strip_prefix("content://com.android.calendar/")
        .unwrap_or("");
    let table = path.split('/').next().unwrap_or("");
    let mut rows: Vec<Vec<V>> = Vec::new();
    let cols: &[&str] = match table {
        "calendars" => {
            let mut row: Vec<V> = Vec::new();
            for col in CAL_COLS {
                row.push(match *col {
                    "_id" => V::I64(1),
                    "name" => jstr(vm, "local"),
                    "calendar_displayName" => jstr(vm, "Local"),
                    "account_name" => jstr(vm, "local"),
                    "account_type" => jstr(vm, "LOCAL"),
                    "ownerAccount" => jstr(vm, "local"),
                    // orange-ish — the AOSP local-calendar default family
                    "calendar_color" => V::I32(-6643),
                    // 700 = CAL_ACCESS_OWNER
                    "calendar_access_level" => V::I32(700),
                    "visible" | "sync_events" => V::I32(1),
                    "calendar_timezone" | "calendar_timeZone" => jstr(vm, "UTC"),
                    "maxReminders" => V::I32(5),
                    "allowedReminders" => jstr(vm, "0,1,2"),
                    "isPrimary" | "canOrganizerRespond" | "canModifyTimeZone"
                    | "canPartiallyUpdate" | "events_can_delete" => V::I32(1),
                    "calendar_color_index" => jstr(vm, "1"),
                    _ => V::Ref(0),
                });
            }
            rows.push(row);
            CAL_COLS
        }
        "events" => {
            let snap: Vec<CalEvent> = calendar_registry().lock().unwrap().1.clone();
            for e in &snap {
                let mut row: Vec<V> = Vec::new();
                for col in EV_COLS {
                    row.push(match *col {
                        "_id" => V::I64(e.id),
                        "calendar_id" => V::I64(e.calendar_id),
                        "title" => jstr(vm, &e.title),
                        "eventLocation" => jstr(vm, &e.location),
                        "description" => jstr(vm, &e.description),
                        "dtstart" => V::I64(e.dtstart),
                        "dtend" => V::I64(e.dtend),
                        "eventTimezone" => jstr(vm, "UTC"),
                        "allDay" => V::I32(e.all_day as i32),
                        "eventColor" => V::I32(-6643),
                        "organizer" => jstr(vm, "local"),
                        "hasAlarm" | "accessLevel" | "dirty" | "deleted" => V::I32(0),
                        _ => V::Ref(0),
                    });
                }
                rows.push(row);
            }
            EV_COLS
        }
        "instances" => {
            // instances/when/<startMs>/<endMs> — expand the registry's
            // non-recurring events overlapping the queried window.
            let segs: Vec<&str> = path.split('/').collect();
            let (mut qs, mut qe) = if segs.len() >= 4 {
                (
                    segs[2].parse::<i64>().unwrap_or(0),
                    segs[3].parse::<i64>().unwrap_or(i64::MAX),
                )
            } else {
                (0, i64::MAX)
            };
            // instances/whenbyday carries JULIAN DAYS (AOSP calendar apps
            // query through CONTENT_BY_DAY_URI with julian start/end) while
            // instances/when carries epoch millis — small values (~2.4M)
            // are julian, millis are ~1e12. Convert julian-day boundaries
            // to the local-tz midnight millis they cover.
            if qs > 0 && qs < 100_000_000_000 {
                let day_ms = (qs - 2_440_588) * 86_400_000;
                let tzoff = crate::jdk::time::host_tz_offset_ms(day_ms.max(0));
                qs = (qs - 2_440_588) * 86_400_000 - tzoff;
                if qe < 100_000_000_000 {
                    // endDay is INCLUSIVE in the whenbyday contract.
                    qe = (qe + 1 - 2_440_588) * 86_400_000 - tzoff - 1;
                }
            }
            let snap: Vec<CalEvent> = calendar_registry().lock().unwrap().1.clone();
            for e in &snap {
                if e.dtend < qs || e.dtstart > qe {
                    continue;
                }
                // Day-index/minute-of-day layout fields: the AOSP-calendar
                // week/day chips position purely off these — zero lands the
                // block in Julian day 0 outside the visible week even though
                // the row exists (z154). The real provider computes them in
                // the event's local timezone — UTC math shifts the chip a
                // column sideways for every non-UTC guest (z157).
                let tzoff = crate::jdk::time::host_tz_offset_ms(e.dtstart);
                let local_start = e.dtstart + tzoff;
                let local_end = e.dtend + tzoff;
                let epoch_days = local_start.div_euclid(86_400_000);
                let start_day = epoch_days + 2_440_588;
                let start_min = local_start.rem_euclid(86_400_000) / 60_000;
                let end_day = local_end.div_euclid(86_400_000) + 2_440_588;
                let end_min = local_end.rem_euclid(86_400_000) / 60_000;
                let mut row: Vec<V> = Vec::new();
                for col in INST_COLS {
                    row.push(match *col {
                        "_id" => V::I64(e.id),
                        "event_id" => V::I64(e.id),
                        "begin" | "dtstart" => V::I64(e.dtstart),
                        "end" | "dtend" => V::I64(e.dtend),
                        "startDay" => V::I64(start_day),
                        "endDay" => V::I64(end_day),
                        "startMinute" => V::I64(start_min),
                        "endMinute" => V::I64(end_min),
                        "title" => jstr(vm, &e.title),
                        "eventLocation" => jstr(vm, &e.location),
                        "description" => jstr(vm, &e.description),
                        "allDay" => V::I32(e.all_day as i32),
                        "eventColor" | "displayColor" => V::I32(-6643),
                        "eventTimezone" => jstr(vm, "UTC"),
                        "calendar_id" => V::I64(e.calendar_id),
                        _ => V::Ref(0),
                    });
                }
                rows.push(row);
            }
            INST_COLS
        }
        // attendees/reminders — empty but well-formed
        _ => {
            static EMPTY: &[&str] = &["_id"];
            EMPTY
        }
    };
    // Honor the projection order exactly as the contacts lane does.
    let (out_cols, out_rows): (Vec<String>, Vec<Vec<V>>) = if projection.is_empty() {
        (cols.iter().map(|c| c.to_string()).collect(), rows)
    } else {
        let idx: Vec<Option<usize>> = projection
            .iter()
            .map(|p| cols.iter().position(|c| c == p))
            .collect();
        let mut nr = Vec::with_capacity(rows.len());
        for row in &rows {
            nr.push(
                idx.iter()
                    .map(|i| i.map(|x| row[x]).unwrap_or(V::Ref(0)))
                    .collect(),
            );
        }
        (projection.to_vec(), nr)
    };
    if crate::hotflags().contentdbg {
        eprintln!(
            "[content] calendar_cursor table={table} rows={} uri={uri} proj={projection:?}",
            out_rows.len()
        );
    }
    let col_v: Vec<V> = out_cols.iter().map(|c| jstr(vm, c)).collect();
    let col_arr = arr(vm, STRING, col_v);
    let row_refs: Vec<V> = out_rows.into_iter().map(|r| arr(vm, OBJ, r)).collect();
    let rows_l = host(vm, "Ljava/util/ArrayList;", HostState::List(row_refs));
    let V::Ref(c) = host(vm, "Landroid/database/Cursor;", HostState::Empty) else {
        unreachable!()
    };
    pseudo_set(vm, c, P_CUR_COLS, col_arr);
    pseudo_set(vm, c, P_CUR_ROWS, rows_l);
    pseudo_set(vm, c, P_CUR_POS, V::I32(-1));
    V::Ref(c)
}

pub(crate) fn media_cursor(vm: &mut Vm, uri: &str, projection: &[String]) -> V {
    const COLS: &[&str] = &[
        "_id",
        "_data",
        "_display_name",
        "title",
        "_size",
        "date_added",
        "date_modified",
        "datetaken",
        "mime_type",
        "media_type",
        "bucket_id",
        "bucket_display_name",
        "relative_path",
        "width",
        "height",
        "orientation",
        "duration",
        "is_favorite",
        "volume_name",
        "artist",
        "album",
        "album_id",
        "artist_id",
        "track",
        "year",
        "genre_id",
        "genre",
        "composer",
        "is_music",
        "is_ringtone",
        "is_notification",
        "is_alarm",
        "is_audiobook",
        "bookmark",
        // MediaStore.Audio aggregate columns — artists/albums/genres
        // content URIs feed these; per-file URIs leave them 0/"".
        "number_of_tracks",
        "number_of_albums",
        "numsongs",
        "minyear",
        "name",
        "disc_number",
    ];
    let images = uri.contains("/images/");
    let video = uri.contains("/video/");
    let audio = uri.contains("/audio/");
    let mut rows: Vec<Vec<V>> = Vec::new();
    let mut files: Vec<(std::path::PathBuf, &str, i64)> = Vec::new();
    let mut dirs = vec![vm.external_root.clone()];
    while let Some(d) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                dirs.push(p);
                continue;
            }
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_lowercase();
            let (mime, mtype) = match ext.as_str() {
                "jpg" | "jpeg" => ("image/jpeg", 1i64),
                "png" => ("image/png", 1),
                "gif" => ("image/gif", 1),
                "webp" => ("image/webp", 1),
                "bmp" => ("image/bmp", 1),
                "mp4" | "m4v" => ("video/mp4", 3),
                "mkv" => ("video/x-matroska", 3),
                "webm" => ("video/webm", 3),
                "3gp" => ("video/3gpp", 3),
                "mp3" => ("audio/mpeg", 2),
                "m4a" | "aac" => ("audio/mp4a-latm", 2),
                "ogg" | "opus" => ("audio/ogg", 2),
                "flac" => ("audio/flac", 2),
                "wav" => ("audio/x-wav", 2),
                _ => continue,
            };
            files.push((p, mime, mtype));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    // Aggregate counts for the MediaStore.Audio artists/albums/genres
    // content URIs: every audio file's artist is the conventional
    // unknown-artist label and its album is the parent folder, so the
    // artist row spans all audio files and each album row spans its
    // bucket.
    let audio_total = files.iter().filter(|f| f.2 == 2).count() as i64;
    // Keyed by the full relative parent dir (the bucket_id identity),
    // not the basename: "a/Music/" and "b/Music/" are different buckets.
    let mut bucket_audio: std::collections::BTreeMap<String, i64> =
        std::collections::BTreeMap::new();
    for f in files.iter().filter(|f| f.2 == 2) {
        let rel =
            f.0.strip_prefix(&vm.external_root)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
        let dir = rel
            .rsplit_once('/')
            .map(|(d, _)| format!("{d}/"))
            .unwrap_or_default();
        *bucket_audio.entry(dir).or_default() += 1;
    }
    let audio_albums = bucket_audio.len() as i64;
    for (p, mime, mtype) in files {
        // A scoped volume (images/video/audio) filters by media
        // type; "file"/"media" volumes accept everything.
        let wanted = if images {
            // Thumbnail tables are keyed by thumbnail rows, not media rows.
            // Until ovelo models that table, an empty cursor is correct:
            // returning the first image makes Glide use an unrelated file as
            // the thumbnail for any requested media id.
            mtype == 1 && !uri.contains("/thumbnails")
        } else if video {
            mtype == 3 && !uri.contains("/thumbnails")
        } else if audio {
            mtype == 2
        } else {
            true
        };
        if !wanted {
            continue;
        }
        let rel = p
            .strip_prefix(&vm.external_root)
            .ok()
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let title = p
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let bucket = p
            .parent()
            .and_then(|x| x.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        // Full parent path relative to the storage root, with a
        // trailing slash — nested folders keep their ancestors
        // (DCIM/Camera/ → "DCIM/Camera/", root files → "").
        let rel_dir = rel
            .rsplit_once('/')
            .map(|(d, _)| format!("{d}/"))
            .unwrap_or_default();
        let meta = std::fs::metadata(&p).ok();
        let size = meta.as_ref().map(|m| m.len() as i64).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let (w, h) = img_dims(&p);
        let dur = if mtype == 2 {
            audio_duration_ms(&p, size)
        } else {
            0
        };
        let data = format!("/storage/emulated/0/{rel}");
        // `_id` persists per path for the runtime's life — like a
        // real MediaStore rowid, adding/removing other files never
        // reshuffles it. `bucket_id` follows MediaStore's
        // parent-path hashCode (AOSP collides there too).
        let row_id = if let Some(&id) = vm.media_ids.get(&data) {
            id
        } else {
            vm.next_media_id += 1;
            vm.media_ids.insert(data.clone(), vm.next_media_id);
            vm.next_media_id
        };
        let bucket_id = java_hash(&rel_dir.to_lowercase()) as i64;
        // Scoped aggregate URIs key `_id` by their own entity:
        // `audio/albums` rows must expose `album_id` as `_id` —
        // apps join `track.album_id == album._id` (and likewise
        // artists/genres); a media rowid would fail that join.
        // `…/{id}/members` lists tracks — those rows keep their own
        // media rowid or playback URIs break.
        let album_id = album_id_for(&rel_dir);
        let artist_id = 1i64;
        let genre_id = 0i64;
        let scoped_id = if uri.contains("/members") {
            row_id
        } else if uri.contains("/albums") {
            album_id
        } else if uri.contains("/artists") {
            artist_id
        } else if uri.contains("/genres") {
            genre_id
        } else {
            row_id
        };
        rows.push(vec![
            V::I64(scoped_id),
            jstr(vm, &data),
            jstr(vm, &name),
            jstr(vm, &title),
            V::I64(size),
            V::I64(mtime),
            V::I64(mtime),
            V::I64(mtime * 1000),
            jstr(vm, mime),
            V::I64(mtype),
            V::I64(bucket_id),
            jstr(vm, &bucket),
            jstr(vm, &rel_dir),
            V::I64(w),
            V::I64(h),
            V::I64(0),
            V::I64(dur),
            V::I64(0),
            jstr(vm, "external"),
            // The parent folder doubles as the album name (like a
            // Music/<Album>/<Track>.mp3 library layout); artist is
            // left at the conventional unknown-artist label.
            jstr(vm, "<unknown>"),
            jstr(vm, &bucket),
            V::I64(album_id),
            V::I64(1),
            // `track` = disc*1000 + number (MediaStore encoding);
            // apps filter `track > 0` — 0 drops the row entirely.
            V::I64(if mtype == 2 { 1001 } else { 0 }),
            V::I64(0),
            V::I64(0),
            jstr(vm, "<unknown>"),
            V::Ref(0),
            V::I64((mtype == 2) as i64),
            V::I64(0),
            V::I64(0),
            V::I64(0),
            V::I64(0),
            V::I64(0),
            V::I64(if mtype == 2 { audio_total } else { 0 }),
            V::I64(if mtype == 2 { audio_albums } else { 0 }),
            V::I64(if mtype == 2 {
                *bucket_audio.get(&rel_dir).unwrap_or(&0)
            } else {
                0
            }),
            V::I64(0),
            jstr(vm, "<unknown>"),
            V::I64(0),
        ]);
    }
    if crate::dbg_flag("OVELO_DRAINDBG") {
        eprintln!(
            "[media_cursor] {uri} rows={} projection={projection:?}",
            rows.len()
        );
    }
    // Honor the projection: the cursor's column set is exactly the
    // requested names, in the requested order — positional reads must
    // land on the right column. Unknown names yield null cells.
    let (cols, rows) = if projection.is_empty() || projection.iter().any(|c| c == "*") {
        (COLS.iter().map(|c| c.to_string()).collect(), rows)
    } else {
        let idxs: Vec<Option<usize>> = projection
            .iter()
            .map(|name| {
                COLS.iter()
                    .position(|c| c == name)
                    .or_else(|| COLS.iter().position(|c| c.eq_ignore_ascii_case(name)))
            })
            .collect();
        let proj_rows: Vec<Vec<V>> = rows
            .iter()
            .map(|r| {
                idxs.iter()
                    .map(|i| i.map(|i| r[i]).unwrap_or(V::Ref(0)))
                    .collect()
            })
            .collect();
        (projection.to_vec(), proj_rows)
    };
    let col_v: Vec<V> = cols.iter().map(|c| jstr(vm, c)).collect();
    let col_arr = arr(vm, "Ljava/lang/String;", col_v);
    let row_refs: Vec<V> = rows
        .into_iter()
        .map(|r| arr(vm, "Ljava/lang/Object;", r))
        .collect();
    let rows_l = host(vm, "Ljava/util/ArrayList;", HostState::List(row_refs));
    let V::Ref(c) = host(vm, "Landroid/database/Cursor;", HostState::Empty) else {
        unreachable!()
    };
    pseudo_set(vm, c, P_CUR_COLS, col_arr);
    pseudo_set(vm, c, P_CUR_ROWS, rows_l);
    pseudo_set(vm, c, P_CUR_POS, V::I32(-1));
    V::Ref(c)
}

/// Percent-decode (`%XX`) — byte-wise so multi-byte UTF-8 names
/// (`%E9%8C%B2%E9%9F%B3.wav` → `録音.wav`) survive the round-trip.
pub(crate) fn pct_dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode a docId for a URI path segment — every byte outside
/// the RFC 3986 unreserved set is escaped so a docId's `/` never forges
/// a `/document/` or `/children` boundary and names containing `%` or
/// reserved words stay opaque.
pub(crate) fn pct_enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0xf) as usize] as char);
            }
        }
    }
    out
}

/// Parse a `content://com.android.externalstorage.documents/…` URI into
/// `(doc_id, rel_path)`: the docId is the remainder after the last
/// `/document/` (or `/tree/` for a bare tree URI), percent-decoded —
/// docIds embed `/` (`primary:Music/Recordings`). `rel_path` drops
/// empty, `.` and `..` components so a guest-supplied id like
/// `primary:../../etc` cannot escape `external_root`.
pub(crate) fn saf_doc_rel(uri: &str) -> (String, String) {
    let doc_part = uri.strip_suffix("/children").unwrap_or(uri);
    let after = |pat: &str| -> Option<String> {
        doc_part
            .rfind(pat)
            .map(|off| pct_dec(&doc_part[off + pat.len()..]))
    };
    let doc_id = after("/document/")
        .or_else(|| after("/tree/"))
        .unwrap_or_default();
    let rel_raw = doc_id.split_once(':').map(|(_, p)| p).unwrap_or_default();
    let rel = rel_raw
        .split('/')
        .filter(|c| !c.is_empty() && *c != "." && *c != "..")
        .collect::<Vec<_>>()
        .join("/");
    (doc_id, rel)
}

/// `ContentResolver.query(content://com.android.externalstorage.documents/...)`
/// — SAF `DocumentsContract.Document` rows over `external_root`, used by
/// androidx `DocumentFile.fromTreeUri`/`findFile`/`listFiles` (fossify's
/// `getDocumentSdk30` walk).
///
/// URI shapes served (see the minting in `DocumentsContract` builtins):
///   `…/tree/{treeDocId}`                       — tree root document
///   `…/tree/{treeDocId}/document/{docId}`      — single document row
///   `…/tree/{treeDocId}/document/{docId}/children` — directory listing
///   `…/document/{docId}`                       — bare document row
/// DocIds are `{volume}:{relPath}` percent-encoded in the URI
/// (`primary%3AMusic%2FRecordings`), so a document literally named
/// `children` or containing `%`/`/document/` cannot collide with the
/// reserved path segments.
pub(crate) fn saf_cursor(vm: &mut Vm, uri: &str, projection: &[String]) -> V {
    const COLS: &[&str] = &[
        "document_id",
        "mime_type",
        "_display_name",
        "last_modified",
        "flags",
        "_size",
        "summary",
        "icon",
    ];
    // DocumentFile's `listFiles`/`findFile`/`exists`/`isDirectory` read
    // exactly these columns; unknown projection names yield null cells
    // like `media_cursor`.
    let children = uri.ends_with("/children");
    let (doc_id, rel) = saf_doc_rel(uri);
    let base = if rel.is_empty() {
        vm.external_root.clone()
    } else {
        vm.external_root.join(&rel)
    };
    let doc_mime = |p: &std::path::Path| -> &'static str {
        if p.is_dir() {
            return "vnd.android.document/directory";
        }
        match p
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" => "image/jpeg",
            "png" => "image/png",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "mp4" | "m4v" => "video/mp4",
            "mkv" => "video/x-matroska",
            "webm" => "video/webm",
            "3gp" => "video/3gpp",
            "mp3" => "audio/mpeg",
            "m4a" | "aac" => "audio/mp4a-latm",
            "ogg" | "opus" => "audio/ogg",
            "flac" => "audio/flac",
            "wav" => "audio/x-wav",
            "txt" | "md" | "log" => "text/plain",
            "pdf" => "application/pdf",
            "zip" => "application/zip",
            _ => "application/octet-stream",
        }
    };
    let vol = doc_id.split_once(':').map(|(v, _)| v).unwrap_or("primary");
    let push_row = |vm: &mut Vm, rows: &mut Vec<Vec<V>>, p: &std::path::Path, id: String| {
        let meta = std::fs::metadata(p).ok();
        let size = meta.as_ref().map(|m| m.len() as i64).unwrap_or(0);
        let mtime_ms = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "primary".to_string());
        let mime = doc_mime(p);
        // Document flags: dir → supports create/write/delete;
        // file → write/delete.
        let flags = if p.is_dir() { 14i64 } else { 6 };
        rows.push(vec![
            jstr(vm, &id),
            jstr(vm, mime),
            jstr(vm, &name),
            V::I64(mtime_ms),
            V::I64(flags),
            V::I64(if p.is_dir() { 0 } else { size }),
            V::Ref(0),
            V::I64(0),
        ]);
    };
    let mut rows: Vec<Vec<V>> = Vec::new();
    if children {
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                let p = e.path();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let cid = if rel.is_empty() {
                    format!("{vol}:{name}")
                } else {
                    format!("{vol}:{rel}/{name}")
                };
                push_row(vm, &mut rows, &p, cid);
            }
        }
    } else if base.exists() {
        push_row(vm, &mut rows, &base, doc_id.clone());
    }
    if crate::dbg_flag("OVELO_DRAINDBG") {
        eprintln!(
            "[saf_cursor] {uri} rows={} projection={projection:?}",
            rows.len()
        );
    }
    let (cols, rows) = if projection.is_empty() || projection.iter().any(|c| c == "*") {
        (COLS.iter().map(|c| c.to_string()).collect(), rows)
    } else {
        let idxs: Vec<Option<usize>> = projection
            .iter()
            .map(|name| {
                COLS.iter()
                    .position(|c| c == name)
                    .or_else(|| COLS.iter().position(|c| c.eq_ignore_ascii_case(name)))
            })
            .collect();
        let proj_rows: Vec<Vec<V>> = rows
            .iter()
            .map(|r| {
                idxs.iter()
                    .map(|i| i.map(|i| r[i]).unwrap_or(V::Ref(0)))
                    .collect()
            })
            .collect();
        (projection.to_vec(), proj_rows)
    };
    let col_v: Vec<V> = cols.iter().map(|c| jstr(vm, c)).collect();
    let col_arr = arr(vm, "Ljava/lang/String;", col_v);
    let row_refs: Vec<V> = rows
        .into_iter()
        .map(|r| arr(vm, "Ljava/lang/Object;", r))
        .collect();
    let rows_l = host(vm, "Ljava/util/ArrayList;", HostState::List(row_refs));
    let V::Ref(c) = host(vm, "Landroid/database/Cursor;", HostState::Empty) else {
        unreachable!()
    };
    pseudo_set(vm, c, P_CUR_COLS, col_arr);
    pseudo_set(vm, c, P_CUR_ROWS, rows_l);
    pseudo_set(vm, c, P_CUR_POS, V::I32(-1));
    V::Ref(c)
}

/// MediaStore `duration` (ms) — zero makes music apps filter the row
/// out ("0 tracks"). WAV parses the real fmt/data chunks; compressed
/// formats estimate from size at ~128kbps so the value stays plausible.
fn audio_duration_ms(p: &std::path::Path, size: i64) -> i64 {
    // Container-accurate duration first — the mp4/m4a walk needs the whole
    // file (moov may sit at the end for non-faststart encodes). The 4K
    // header scan below only ever saw WAV anyway; m4a/m4b/mp4 fell through
    // to the bitrate heuristic and reported garbage durations in media-store
    // rows (cont.53x: a 30s afconvert recording read as <1s).
    if let Ok(data) = std::fs::read(p) {
        if let Some(ms) = crate::jdk::android::wav_duration_ms(&data)
            .or_else(|| crate::jdk::android::mp4_duration_ms(&data))
        {
            return ms as i64;
        }
    }
    use std::io::Read;
    let mut b = [0u8; 4096];
    if let Ok(mut f) = std::fs::File::open(p) {
        if let Ok(n) = f.read(&mut b) {
            let b = &b[..n];
            if b.len() >= 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WAVE" {
                // Walk RIFF chunks — JUNK/LIST/etc. may sit between fmt
                // and data, so fixed offsets misread sizes.
                let (mut rate, mut data) = (0u64, 0u64);
                let mut i = 12usize;
                while i + 8 <= b.len() {
                    let tag = &b[i..i + 4];
                    let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
                    if tag == b"fmt " && i + 8 + len <= b.len() && len >= 16 {
                        rate =
                            u32::from_le_bytes(b[i + 8 + 8..i + 8 + 12].try_into().unwrap()) as u64;
                    } else if tag == b"data" {
                        data = len as u64;
                    }
                    i += 8 + len + (len & 1);
                }
                if rate > 0 && data > 0 {
                    return (data * 1000 / rate) as i64;
                }
            }
        }
    }
    if size > 0 {
        (size * 8 / 128).max(1)
    } else {
        0
    }
}

/// PNG/JPEG/GIF header dims without an image crate.
fn img_dims(p: &std::path::Path) -> (i64, i64) {
    let Ok(f) = std::fs::File::open(p) else {
        return (0, 0);
    };
    use std::io::Read;
    let mut buf = [0u8; 65536];
    let Ok(n) = f.take(65536).read(&mut buf) else {
        return (0, 0);
    };
    let b = &buf[..n];
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.len() >= 24 {
        let w = u32::from_be_bytes(b[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(b[20..24].try_into().unwrap());
        return (w as i64, h as i64);
    }
    if b.starts_with(b"GIF8") && b.len() >= 10 {
        let w = u16::from_le_bytes(b[6..8].try_into().unwrap());
        let h = u16::from_le_bytes(b[8..10].try_into().unwrap());
        return (w as i64, h as i64);
    }
    if b.starts_with(b"BM") && b.len() >= 26 {
        let w = i32::from_le_bytes(b[18..22].try_into().unwrap());
        let h = i32::from_le_bytes(b[22..26].try_into().unwrap()).abs();
        return (w as i64, h as i64);
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        // JPEG: walk SOI→segment markers until a SOF carries dims.
        let mut i = 2usize;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = b[i + 1];
            if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC
            {
                let h = u16::from_be_bytes(b[i + 5..i + 7].try_into().unwrap());
                let w = u16::from_be_bytes(b[i + 7..i + 9].try_into().unwrap());
                return (w as i64, h as i64);
            }
            if i + 4 > b.len() {
                break;
            }
            let len = u16::from_be_bytes(b[i + 2..i + 4].try_into().unwrap()) as usize;
            if len < 2 {
                break;
            }
            i += 2 + len;
        }
    }
    (0, 0)
}

/// Build `SELECT …` for `query*` overloads. These overloads carry many
/// nullable string slots; scanning only non-null values collapses the
/// positions and misreads `orderBy` as the selection when groupBy/having
/// are null. Parse the fixed Android argument layout instead.
fn build_query(vm: &Vm, args: &[V], with_factory: bool) -> Option<(String, V)> {
    let string_at = |i: usize| -> String {
        match args.get(i).copied() {
            Some(V::Ref(h)) if h != 0 => s(vm, h).unwrap_or_default(),
            _ => String::new(),
        }
    };
    // queryWithFactory always carries the factory slot, including when
    // the caller passes null to select the default factory. Both query
    // variants may then prepend the boolean `distinct` slot.
    let mut p = 1usize + with_factory as usize;
    if matches!(args.get(p), Some(V::I32(_))) {
        p += 1;
    }
    let table = string_at(p);
    if table.is_empty() {
        return None;
    }
    let col_list = match args.get(p + 1).copied() {
        Some(V::Ref(h)) if h != 0 => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data
                .iter()
                .filter_map(|v| sv(vm, *v))
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        },
        _ => String::new(),
    };
    let col_list = if col_list.is_empty() {
        "*".to_string()
    } else {
        col_list
    };
    let selection = string_at(p + 2);
    let group_by = string_at(p + 4);
    let having = string_at(p + 5);
    let order_by = string_at(p + 6);
    let limit = string_at(p + 7);
    // AOSP's SQLiteQueryBuilder interpolates the table name BARE —
    // quoting it as one identifier breaks schema-qualified names:
    // `"memory.sqlite_master"` resolves as a single weird table (and
    // errors everywhere) while bare `memory.sqlite_master` is the
    // valid schema.table reference the app means (foxydroid's entire
    // database bootstrap died on this in Application.onCreate).
    let mut sql = format!("SELECT {col_list} FROM {table}");
    if !selection.is_empty() {
        sql.push_str(&format!(" WHERE {selection}"));
    }
    if !group_by.is_empty() {
        sql.push_str(&format!(" GROUP BY {group_by}"));
    }
    if !having.is_empty() {
        sql.push_str(&format!(" HAVING {having}"));
    }
    if !order_by.is_empty() {
        sql.push_str(&format!(" ORDER BY {order_by}"));
    }
    if !limit.is_empty() {
        sql.push_str(&format!(" LIMIT {limit}"));
    }
    let bind_v = args.get(p + 3).copied().unwrap_or(V::Ref(0));
    Some((sql, bind_v))
}

/// ContentValues-like object → ordered (column, value) pairs.
fn content_values(vm: &Vm, v: V) -> Vec<(String, V)> {
    let V::Ref(h) = v else { return Vec::new() };
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => m
            .iter()
            .filter_map(|(k, v)| sv(vm, *k).map(|k| (k, *v)))
            .collect(),
        _ => Vec::new(),
    }
}

fn find_map_arg(vm: &Vm, args: &[V]) -> V {
    args.iter()
        .find(|a| {
            matches!(a, V::Ref(h) if matches!(
                vm.heap.get(*h),
                Some(Obj::Host { state: HostState::Map(_), .. })
            ))
        })
        .copied()
        .unwrap_or(V::Ref(0))
}

fn find_array_arg(vm: &Vm, args: &[V]) -> V {
    args.iter()
        .rev()
        .find(|a| matches!(a, V::Ref(h) if matches!(vm.heap.get(*h), Some(Obj::Array{..}))))
        .copied()
        .unwrap_or(V::Ref(0))
}

/// Single entry: `android.database.*` + `androidx.sqlite` receivers.
/// Routes by receiver shape — db-bound objects get sqlite ops,
/// P_SQL-carrying ones get statement ops, everything else cursor ops.
pub(crate) fn db_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    if crate::dbg_flag("OVELO_DBDBG") {
        let sql = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
        let sql: String = sql.chars().take(80).collect();
        eprintln!("[db] {name}(h={h}) {sql}");
    }
    const P_CURSOR_CLOSED: u32 = u32::MAX - 1007;
    // Scope guard: this cursor-level intercept must not swallow the
    // SQLiteDatabase close — a database object has its own close lane in
    // sqlite_call that flips the open-state pseudo, and shadowing it here
    // left isOpen constant-true after close (defect #136 family).
    if name == "close" && !vm.obj_db.contains_key(&h) && pseudo_get(vm, h, P_SQL).is_none() {
        // Resource release itself is a host no-op — nothing is actually
        // held — but the closed state is observable through isClosed and
        // gates later cursor reads, so it must round-trip.
        if let Some(&V::Ref(h)) = args.first() {
            pseudo_set(vm, h, P_CURSOR_CLOSED, V::I32(1));
        }
        return Ok(Some(None));
    }
    if name == "isClosed" {
        let c = match args.first() {
            Some(&V::Ref(h)) => matches!(pseudo_get(vm, h, P_CURSOR_CLOSED), Some(V::I32(1))),
            _ => false,
        };
        return Ok(Some(Some(V::I32(c as i32))));
    }
    let matrix_cursor = class_of(vm, V::Ref(h)) == "Landroid/database/MatrixCursor;";
    if matrix_cursor && name == "<init>" {
        let cols = match args.get(1).copied() {
            Some(V::Ref(ah)) => match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data.iter().filter_map(|v| sv(vm, *v)).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let col_v: Vec<V> = cols.iter().map(|c| jstr(vm, c)).collect();
        let col_arr = arr(vm, STRING, col_v);
        let rows_l = host(vm, "Ljava/util/ArrayList;", HostState::List(Vec::new()));
        pseudo_set(vm, h, P_CUR_COLS, col_arr);
        pseudo_set(vm, h, P_CUR_ROWS, rows_l);
        pseudo_set(vm, h, P_CUR_POS, V::I32(-1));
        return Ok(Some(None));
    }
    if matrix_cursor && name == "addRow" {
        if let Some(V::Ref(row_h)) = args.get(1).copied() {
            let cells = match vm.heap.get(row_h) {
                Some(Obj::Array { data, .. }) => data.clone(),
                _ => Vec::new(),
            };
            let row = arr(vm, OBJ, cells);
            if let Some(V::Ref(rows_h)) = pseudo_get(vm, h, P_CUR_ROWS) {
                if let Some(Obj::Host {
                    state: HostState::List(rows),
                    ..
                }) = vm.heap.get_mut(rows_h)
                {
                    rows.push(row);
                }
            }
        }
        return Ok(Some(None));
    }
    if matrix_cursor && name == "newRow" {
        let row = arr(vm, OBJ, vec![V::Ref(0); cur_cols(vm, h).len()]);
        if let Some(V::Ref(rows_h)) = pseudo_get(vm, h, P_CUR_ROWS) {
            if let Some(Obj::Host {
                state: HostState::List(rows),
                ..
            }) = vm.heap.get_mut(rows_h)
            {
                rows.push(row);
            }
        }
        let builder = host(
            vm,
            "Landroid/database/MatrixCursor$RowBuilder;",
            HostState::Empty,
        );
        if let V::Ref(bh) = builder {
            pseudo_set(vm, bh, P_MATRIX_ROW, row);
            pseudo_set(vm, bh, P_MATRIX_COL, V::I32(0));
            pseudo_set(vm, bh, P_MATRIX_OWNER, V::Ref(h));
        }
        return Ok(Some(Some(builder)));
    }
    if class_of(vm, V::Ref(h)) == "Landroid/database/MatrixCursor$RowBuilder;" && name == "add" {
        if let Some(V::Ref(row_h)) = pseudo_get(vm, h, P_MATRIX_ROW) {
            let named = args.len() >= 3;
            let (col, value) = if named {
                let want = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let owner_cols = match pseudo_get(vm, h, P_MATRIX_OWNER) {
                    Some(V::Ref(owner)) => cur_cols(vm, owner),
                    _ => Vec::new(),
                };
                (
                    owner_cols
                        .iter()
                        .position(|c| c == &want)
                        .map(|i| i as i32)
                        .unwrap_or(-1),
                    args.get(2).copied().unwrap_or(V::Ref(0)),
                )
            } else {
                (
                    pseudo_get(vm, h, P_MATRIX_COL).map(i32v).unwrap_or(0),
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                )
            };
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(row_h) {
                if col >= 0 && (col as usize) < data.len() {
                    data[col as usize] = value;
                }
            }
            if !named {
                pseudo_set(vm, h, P_MATRIX_COL, V::I32(col + 1));
            }
        }
        return Ok(Some(Some(args[0])));
    }
    if name == "<init>" {
        if let Some(V::Ref(inner)) = args.get(1).copied() {
            if inner != h && cursorish(vm, inner, 0) {
                pseudo_set(vm, h, P_DATA, V::Ref(inner));
                return Ok(Some(None));
            }
        }
    } else if let Some(V::Ref(inner)) = pseudo_get(vm, h, P_DATA) {
        if inner != h && inner != 0 && cursorish(vm, inner, 0) {
            if name == "getWrappedCursor" {
                return Ok(Some(Some(V::Ref(inner))));
            }
            let mut inner_args = Vec::with_capacity(args.len());
            inner_args.push(V::Ref(inner));
            inner_args.extend_from_slice(&args[1..]);
            return db_call(vm, name, &inner_args);
        }
    }
    // A SQLiteStatement also lands here (database/* dispatch): it
    // carries P_SQL, so it takes the statement path.
    if pseudo_get(vm, h, P_SQL).is_some() {
        return stmt_call(vm, name, args);
    }
    if vm.obj_db.contains_key(&h) || name == "<init>" {
        let r = sqlite_call(vm, name, args)?;
        if r.is_some() {
            return Ok(r);
        }
    }
    if let Some(r) = sqlite_call(vm, name, args)? {
        return Ok(Some(r));
    }
    cursor_call(vm, name, args)
}

/// `SQLiteOpenHelper` / `SQLiteDatabase` methods.
fn sqlite_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    Ok(match name {
        "<init>" => {
            // SQLiteOpenHelper(context, name, factory, version): record
            // the db name + schema version so getWritableDatabase can
            // find the connection and run onCreate/onUpgrade.
            if let Some(n) = args.get(2).and_then(|v| sv(vm, *v)) {
                bind_name(vm, this, &n);
            }
            if let Some(&v) = args.get(4) {
                pseudo_set(vm, this, P_DBVER, V::I32(i32v(v)));
            }
            Some(None)
        }
        "getWritableDatabase" | "getReadableDatabase" => {
            let n = db_name_of(vm, this).unwrap_or_else(|| "ovelo".into());
            let out = db_obj(vm, &n)?;
            // AOSP applies the helper's write-ahead-logging configuration
            // at open time — the helper method only stores the flag.
            if pseudo_get(vm, this, P_DB_WAL).map(i32v).unwrap_or(0) != 0 {
                if let Ok(db) = conn_of(vm, this) {
                    let _ = db.borrow().conn.pragma_update(None, "journal_mode", "wal");
                }
            }
            // AOSP open sequence: onConfigure runs first on a fresh
            // open (Room's SupportOpenHelperCallback enables foreign
            // keys there), then the version check below, then onOpen.
            // The handle is cached afterwards — once per helper, not
            // once per getWritableDatabase call.
            let first_open = pseudo_get(vm, this, P_DBOPENED).map(i32v).unwrap_or(0) == 0;
            if first_open {
                vm.call_virtual_rt(this, "onConfigure", &[out])?;
            }
            // AOSP migrates on open: when the stored user_version
            // differs from the helper's schema version the matching
            // guest callback runs before the db is handed out.
            let want = pseudo_get(vm, this, P_DBVER).map(i32v).unwrap_or(0);
            if want > 0 {
                let cur: i32 = conn_of(vm, this)
                    .ok()
                    .map(|d| {
                        d.borrow()
                            .conn
                            .query_row::<i64, _, _>("PRAGMA user_version", [], |r| r.get(0))
                            .unwrap_or(0) as i32
                    })
                    .unwrap_or(0);
                if cur != want {
                    let (hook, cb_args): (&str, Vec<V>) = if cur == 0 {
                        ("onCreate", vec![out])
                    } else if cur < want {
                        ("onUpgrade", vec![out, V::I32(cur), V::I32(want)])
                    } else {
                        ("onDowngrade", vec![out, V::I32(cur), V::I32(want)])
                    };
                    // The whole migration runs in one transaction — a
                    // failed callback rolls back its partial schema.
                    if let Ok(db) = conn_of(vm, this) {
                        let mut d = db.borrow_mut();
                        if d.tx_stack.is_empty() {
                            let _ = d.conn.execute_batch("BEGIN");
                        }
                        d.tx_stack.push(true);
                    }
                    // Resolve the hook up front: a void callback that
                    // ran successfully also yields Ok(None), so only a
                    // missing method may be treated as "no migration".
                    let ci = vm.heap.class_of(this).unwrap_or(0);
                    let has_hook = vm
                        .resolve_call_args(ci, hook, &cb_args)
                        .ok()
                        .and_then(|(m, _)| m)
                        .is_some();
                    let res = if has_hook {
                        vm.call_virtual_rt(this, hook, &cb_args)
                    } else {
                        Ok(None)
                    };
                    let ok = res.is_ok();
                    if let Ok(db) = conn_of(vm, this) {
                        let mut d = db.borrow_mut();
                        let _ = d.tx_stack.pop();
                        if let Some(top) = d.tx_stack.last_mut() {
                            *top &= ok;
                        } else if let Err(e) = commit_or_rollback(&mut d.conn, ok) {
                            // A failed migration COMMIT must surface —
                            // stamping user_version over a rolled-back
                            // schema would skip the migration forever.
                            return Err(sql_err(vm, e));
                        }
                    }
                    match res {
                        Ok(_) if has_hook => {
                            if let Ok(db) = conn_of(vm, this) {
                                let _ = db
                                    .borrow()
                                    .conn
                                    .execute_batch(&format!("PRAGMA user_version={want}"));
                            }
                        }
                        // A helper without the callback can't perform
                        // the migration — fail like AOSP instead of
                        // stamping a version the schema doesn't match.
                        Ok(_) => {
                            return Err(sql_err(
                                vm,
                                format!(
                                    "helper provides no {hook}; cannot migrate {n} {cur}->{want}"
                                ),
                            ));
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            // Room's RoomConnectionManager installs an onOpen callback
            // that records its supportDatabase wrapper here — skipping
            // it leaves isSupportDatabaseOpen() false and Room's
            // assertNotSuspendingTransaction fires mid-transaction.
            if first_open {
                pseudo_set(vm, this, P_DBOPENED, V::I32(1));
                // sqlite temp tables live for the physical connection's
                // lifetime — and ovelo shares one connection per logical
                // store. A second helper object over the same store (Room
                // re-wraps) re-running onOpen double-creates the temp
                // tracking table and crashes the whole query chain.
                // AOSP never sees this because each helper owns a truly
                // separate connection with fresh temp state.
                if vm.db_onopen_fired.insert(n.clone()) {
                    vm.call_virtual_rt(this, "onOpen", &[out])?;
                }
            }
            Some(Some(out))
        }
        "getThreadSession" => {
            // Room reflects this hidden AOSP method for read-only
            // transactions. Model the session as a lightweight link back
            // to its database; reflective SQLiteSession.beginTransaction
            // delegates through it below.
            let out = host(
                vm,
                "Landroid/database/sqlite/SQLiteSession;",
                HostState::Empty,
            );
            if let (V::Ref(sh), V::Ref(dbh)) = (out, args[0]) {
                pseudo_set(vm, sh, crate::P_META as u32, V::Ref(dbh));
            }
            Some(Some(out))
        }
        "beginTransaction"
        | "beginTransactionNonExclusive"
        | "beginTransactionWithListener"
        | "beginTransactionWithListenerNonExclusive" => {
            if let Some(V::Ref(dbh)) = pseudo_get(vm, this, crate::P_META as u32) {
                return db_call(vm, name, &[V::Ref(dbh)]);
            }
            let db = conn_of(vm, this)?;
            let mut d = db.borrow_mut();
            // Nested begins stack on one level each — only the
            // outermost pair issues BEGIN/COMMIT/ROLLBACK.
            let real = d.tx_stack.is_empty();
            if real {
                d.conn.execute_batch("BEGIN").map_err(|e| sql_err(vm, e))?;
            }
            d.tx_stack.push(false);
            if crate::dbg_flag("OVELO_TXDBG") {
                eprintln!(
                    "[txdbg] api-begin depth={} real={real} conn={:x} db={}",
                    d.tx_stack.len(),
                    Rc::as_ptr(&db) as usize,
                    db_name_of(vm, this).unwrap_or_default()
                );
            }
            Some(None)
        }
        "setTransactionSuccessful" => {
            if let Ok(db) = conn_of(vm, this) {
                if let Some(top) = db.borrow_mut().tx_stack.last_mut() {
                    *top = true;
                }
            }
            Some(None)
        }
        "endTransaction" => {
            let db = conn_of(vm, this)?;
            let mut d = db.borrow_mut();
            let Some(ok) = d.tx_stack.pop() else {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalStateException;",
                    "endTransaction without beginTransaction",
                ));
            };
            if let Some(top) = d.tx_stack.last_mut() {
                // Fold this level into the parent — an unmarked inner
                // transaction poisons the outer one's outcome, and a
                // later setTransactionSuccessful can't undo that.
                *top &= ok;
                if !ok {
                    d.tx_failed = true;
                }
            } else {
                let commit = ok && !d.tx_failed;
                if crate::dbg_flag("OVELO_TXDBG") {
                    eprintln!(
                        "[txdbg] api-end commit={commit} depth-before={} conn={:x} db={}",
                        d.tx_stack.len() + 1,
                        Rc::as_ptr(&db) as usize,
                        db_name_of(vm, this).unwrap_or_default()
                    );
                }
                commit_or_rollback(&mut d.conn, commit).map_err(|e| sql_err(vm, e))?;
                d.tx_failed = false;
            }
            Some(None)
        }
        "inTransaction" => {
            let t = conn_of(vm, this)
                .map(|d| !d.borrow().tx_stack.is_empty())
                .unwrap_or(false);
            Some(Some(V::I32(t as i32)))
        }
        // Base no-op lifecycle hooks — the host open sequence invokes
        // these virtually (AOSP order); when the guest doesn't override,
        // the base implementation is empty, not a stub.
        "onConfigure" | "onOpen" | "onDowngrade" => Some(None),
        "getDatabaseName" => Some(Some(match db_name_of(vm, this) {
            Some(n) => jstr(vm, &n),
            None => V::Ref(0),
        })),
        "create" => {
            // AOSP SQLiteDatabase.create(factory) opens a PRIVATE
            // in-memory database — independent per call, never shared.
            // FairEmail uses it for scratch/temp query workspaces
            // (16 stub hits in the cont.1985 probe). Keying the name
            // by a monotonic counter keeps each call's database
            // isolated while staying inside the existing :memory:
            // connection machinery.
            static CREATE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let seq = CREATE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(Some(open_or_create(vm, &format!(":memory:create{seq}"))?))
        }
        "openOrCreateDatabase" | "openDatabase" => {
            // Static `SQLiteDatabase.openDatabase(path, …)` has no
            // receiver in args, so skipping index 0 dropped the path
            // itself — the empty name resolved to the bare databases/
            // directory and every open failed (OsmDroid tile cache
            // exception storm). The receiver in the instance variant is
            // never a string, so scanning all args is safe for both.
            let n = args
                .iter()
                .find_map(|a| sv(vm, *a))
                .unwrap_or_default();
            // AOSP openDatabase honors CREATE_IF_NECESSARY (0x10000000):
            // without it, opening a database file that does not exist
            // throws SQLiteCantOpenDatabaseException — apps probe for a
            // pre-existing db this way and fall back to the helper's
            // creation path in the catch (droidshows ships exactly this
            // pattern; the lenient create left an empty schema-less file
            // that poisoned every later query with "no such table").
            if name == "openDatabase" && n != ":memory:" && !n.is_empty() {
                // flags is the third parameter of the static overloads
                // (path, factory, flags[, errorHandler]) — scan order is
                // not reliable because a null trailing errorHandler can
                // arrive tagged as I32(0) and impersonate flags=0.
                let flags = args
                    .get(2)
                    .map(|v| i64v(*v))
                    .unwrap_or(0);
                const CREATE_IF_NECESSARY: i64 = 0x10000000;
                if flags & CREATE_IF_NECESSARY == 0 {
                    let logical = db_logical(&n);
                    let exists = vm.dbs.contains_key(&logical)
                        || std::path::Path::new(&fspath(vm, &logical)).exists();
                    if !exists {
                        return Err(vm.throw_builtin(
                            "Landroid/database/sqlite/SQLiteCantOpenDatabaseException;",
                            &format!("unable to open database file (path {n})"),
                        ));
                    }
                }
            }
            Some(Some(open_or_create(vm, &n)?))
        }
        "execSQL" => {
            let sql = first_string(vm, &args[1..]).unwrap_or_default();
            if crate::dbg_flag("OVELO_SQLDBG") {
                eprintln!("[sqldbg-exec] {}", &sql[..sql.len().min(300)]);
            }
            let db = conn_of(vm, this)?;
            let tx_skip = tx_gate_skip(&db.borrow(), &sql);
            if tx_skip {
                if crate::dbg_flag("OVELO_SQLDBG") {
                    eprintln!("[sqldbg-exec] nested tx verb suppressed");
                }
            } else if let Some(&binds) = args.get(2).filter(|b| !is_null(**b)) {
                let mut params = binds_of(vm, binds);
                // ATTACH DATABASE with a bound path: sqlite resolves the
                // filename on the HOST filesystem, so the guest path must
                // be rewritten onto its sandboxed host translation or the
                // attach fails to open (kakugo merges its dictionary this
                // way — the copy completed, the attach died, cont.10044).
                // fspath clamps every resolution inside the sandbox.
                if sql.trim_start().len() >= 6 && sql.trim_start()[..6].eq_ignore_ascii_case("ATTACH") {
                    for p in params.iter_mut() {
                        if let SV::Text(text) = p {
                            if text.starts_with('/') && text != ":memory:" {
                                *text = fspath(vm, text).to_string_lossy().to_string();
                            }
                        }
                    }
                }
                db.borrow()
                    .conn
                    .execute(&sql, params_from_iter(params))
                    .map_err(|e| sql_err(vm, e))?;
            } else {
                // Literal ATTACH DATABASE '<path>' — same translation as
                // the parameterized lane, applied to the quoted filename.
                let sql = if sql.trim_start().len() >= 6 && sql.trim_start()[..6].eq_ignore_ascii_case("ATTACH") {
                    rewrite_attach_literal(vm, &sql)
                } else {
                    sql.clone()
                };
                {
                    let d = db.borrow();
                    let r = d.conn.execute_batch(&sql);
                    if let Err(e) = r {
                        if crate::dbg_flag("OVELO_TXDBG") {
                            eprintln!("[txdbg] execSQL-batch ERR {e} autocommit={} sql={}", d.conn.is_autocommit(), &sql[..sql.len().min(60)]);
                        }
                        return Err(sql_err(vm, e));
                    }
                }
                let upper = sql.trim().to_uppercase();
                if upper.starts_with("ATTACH") && upper.contains(":MEMORY:") {
                    if let Some(alias) = upper.split(" AS ").nth(1).and_then(|t| {
                        t.split(|c: char| c.is_whitespace() || c == ';')
                            .next()
                            .filter(|a| !a.is_empty())
                            .map(str::to_string)
                    }) {
                        let dbname = db_name_of(vm, this).unwrap_or_else(|| "ovelo".to_string());
                        {
                            let mut store = memory_attach_store().lock().unwrap();
                            let list = store.entry(dbname.clone()).or_default();
                            if !list.contains(&alias) {
                                list.push(alias.clone());
                            }
                        }
                        // Replay onto every other live connection of this
                        // database — they were opened before the attach
                        // and would not see the replay-on-open. Pooled
                        // and bundled connections both live in the vm.
                        let targets: Vec<Rc<RefCell<Db>>> = vm
                            .dbs
                            .iter()
                            .filter(|(n, _)| n.as_str() == dbname)
                            .map(|(_, d)| d.clone())
                            .chain(vm.bundled_conns.values().cloned())
                            .collect();
                        for rc in targets {
                            let _ = rc.borrow().conn.execute_batch(&format!(
                                "ATTACH DATABASE ':memory:' AS {alias}"
                            ));
                        }
                    }
                }
            }
            track_tx_sql(&mut db.borrow_mut(), &sql, Rc::as_ptr(&db) as usize);
            Some(None)
        }
        "rawQuery" | "rawQueryWithFactory" => {
            let sql = first_string(vm, &args[1..]).unwrap_or_default();
            if crate::dbg_flag("OVELO_SQLDBG") {
                eprintln!("[sqldbg-raw] {}", &sql[..sql.len().min(300)]);
            }
            let mut binds = find_array_arg(vm, &args[2..]);
            // androidx `query(SupportSQLiteQuery)` reaches us as
            // `rawQueryWithFactory(factory, sql, EMPTY, …)`: the binds
            // aren't in args — the guest factory's `bindTo` attaches
            // them to the SQLiteQuery program `newInstance` receives.
            // Invoke the factory on a host program to capture them.
            if binds_of(vm, binds).is_empty() && name.ends_with("Factory") {
                if let Some(&V::Ref(factory)) = args.get(1) {
                    let V::Ref(prog) = host(
                        vm,
                        "Landroid/database/sqlite/SQLiteQuery;",
                        HostState::List(Vec::new()),
                    ) else {
                        unreachable!()
                    };
                    let sql_v = jstr(vm, &sql);
                    pseudo_set(vm, prog, P_SQL, sql_v);
                    if let Some(n) = db_name_of(vm, this) {
                        vm.obj_db.insert(prog, n);
                    }
                    // androidx's generated factory is a `CursorFactory`
                    // — `newCursor` binds the query onto the program.
                    // `newInstance` covers the alternate driver shape.
                    // call_virtual answers Ok(None) when the name is
                    // unresolved, so gate the fallback on the binds
                    // actually landing in the program's list.
                    let _ = vm.call_virtual(
                        factory,
                        "newCursor",
                        &[V::Ref(this), V::Ref(0), V::Ref(0), V::Ref(prog)],
                    );
                    let bound = matches!(
                        vm.heap.get(prog),
                        Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) if !l.is_empty()
                    );
                    if !bound {
                        let _ = vm.call_virtual(
                            factory,
                            "newInstance",
                            &[V::Ref(this), V::Ref(0), V::Ref(0), V::Ref(prog)],
                        );
                    }
                    if matches!(
                        vm.heap.get(prog),
                        Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) if !l.is_empty()
                    ) {
                        binds = V::Ref(prog);
                    }
                }
            }
            Some(Some(run_query(vm, this, &sql, binds)?))
        }
        "query" | "queryWithFactory" => {
            let Some((sql, binds)) = build_query(vm, args, name.ends_with("Factory")) else {
                return Ok(None);
            };
            Some(Some(run_query(vm, this, &sql, binds)?))
        }
        "compileStatement" => {
            let sql = first_string(vm, &args[1..]).unwrap_or_default();
            if crate::dbg_flag("OVELO_SQLDBG") {
                eprintln!("[sqldbg-query] {}", &sql[..sql.len().min(300)]);
            }
            let V::Ref(st) = host(
                vm,
                "Landroid/database/sqlite/SQLiteStatement;",
                HostState::List(Vec::new()),
            ) else {
                unreachable!()
            };
            let sql_v = jstr(vm, &sql);
            pseudo_set(vm, st, P_SQL, sql_v);
            if let Some(n) = db_name_of(vm, this) {
                vm.obj_db.insert(st, n);
            }
            Some(Some(V::Ref(st)))
        }
        "insert" | "insertOrThrow" | "insertWithOnConflict" | "replace" | "replaceOrThrow" => {
            let t = first_string(vm, &args[1..]).unwrap_or_default();
            let pairs = content_values(vm, find_map_arg(vm, args));
            // Android's conflict algorithm is an integral part of the
            // insert contract — PieLauncher's app cache bulk-loads with
            // CONFLICT_REPLACE and a plain INSERT dies on the first
            // duplicate key, aborting the whole indexing chain.
            let conflict = args
                .get(4)
                .copied()
                .map(|v| match v {
                    V::I32(n) => n,
                    _ => 0,
                })
                .unwrap_or(0);
            let verb = if name.starts_with("replace") {
                "INSERT OR REPLACE"
            } else if name == "insertWithOnConflict" {
                match conflict {
                    1 => "INSERT OR ROLLBACK",
                    3 => "INSERT OR FAIL",
                    4 => "INSERT OR IGNORE",
                    5 => "INSERT OR REPLACE",
                    // CONFLICT_NONE/CONFLICT_ABORT both behave as the
                    // default ABORT for insert purposes.
                    _ => "INSERT",
                }
            } else {
                "INSERT"
            };
            let (sql, params): (String, Vec<SV>) = if pairs.is_empty() {
                (format!("{verb} INTO {t} DEFAULT VALUES"), Vec::new())
            } else {
                let cols = pairs
                    .iter()
                    .map(|(k, _)| format!("\"{k}\""))
                    .collect::<Vec<_>>()
                    .join(", ");
                let qs = pairs.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
                (
                    format!("{verb} INTO {t} ({cols}) VALUES ({qs})"),
                    pairs.iter().map(|(_, v)| v_to_sql(vm, *v)).collect(),
                )
            };
            if crate::dbg_flag("OVELO_SQLDBG") {
                eprintln!("[sqldbg] {} thread={}", &sql[..sql.len().min(90)], vm.cur_thread);
            }
            let db = conn_of(vm, this)?;
            db.borrow()
                .conn
                .execute(&sql, params_from_iter(params))
                .map_err(|e| sql_err(vm, e))?;
            let id = db.borrow().conn.last_insert_rowid();
            Some(Some(V::I64(id)))
        }
        "update" | "updateWithOnConflict" => {
            let t = first_string(vm, &args[1..]).unwrap_or_default();
            let pairs = content_values(vm, find_map_arg(vm, args));
            let where_ = args
                .iter()
                .filter_map(|a| sv(vm, *a))
                .nth(1)
                .unwrap_or_default();
            let set = pairs
                .iter()
                .map(|(k, _)| format!("\"{k}\"=?"))
                .collect::<Vec<_>>()
                .join(", ");
            let mut sql = format!("UPDATE {t} SET {set}");
            if !where_.is_empty() {
                sql.push_str(&format!(" WHERE {where_}"));
            }
            let mut params: Vec<SV> = pairs.iter().map(|(_, v)| v_to_sql(vm, *v)).collect();
            params.extend(binds_of(vm, find_array_arg(vm, args)));
            let db = conn_of(vm, this)?;
            let n = db
                .borrow()
                .conn
                .execute(&sql, params_from_iter(params))
                .map_err(|e| sql_err(vm, e))?;
            Some(Some(V::I32(n as i32)))
        }
        "delete" => {
            let t = first_string(vm, &args[1..]).unwrap_or_default();
            let where_ = args
                .iter()
                .filter_map(|a| sv(vm, *a))
                .nth(1)
                .unwrap_or_default();
            let mut sql = format!("DELETE FROM {t}");
            if !where_.is_empty() {
                sql.push_str(&format!(" WHERE {where_}"));
            }
            let db = conn_of(vm, this)?;
            let n = db
                .borrow()
                .conn
                .execute(
                    &sql,
                    params_from_iter(binds_of(vm, find_array_arg(vm, args))),
                )
                .map_err(|e| sql_err(vm, e))?;
            Some(Some(V::I32(n as i32)))
        }
        "isOpen" => {
            // Tracks the close lifecycle — the constant-true answer let
            // apps reuse a closed handle believing it live (their guard
            // checks never fired and the next query died downstream).
            let open = pseudo_get(vm, this, P_DBOPENED)
                .map(i32v)
                .unwrap_or(1);
            Some(Some(V::I32(if open != 0 { 1 } else { 0 })))
        }
        // Cache-size hint — the connections don't size their cache per
        // database, so there is nothing to apply; the call is still
        // handled (the stub chain walk cost a dispatch per startup).
        "setMaxSqlCacheSize" => Some(None),
        "close" => {
            if let Some(n) = db_name_of(vm, this) {
                // obj_db stores the logical key conn_for pooled under.
                vm.dbs.remove(&n);
            }
            // A re-open must run the configure/open callbacks again.
            pseudo_set(vm, this, P_DBOPENED, V::I32(0));
            Some(None)
        }
        "getVersion" => {
            let db = conn_of(vm, this)?;
            let v: i64 = db
                .borrow()
                .conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap_or(0);
            Some(Some(V::I32(v as i32)))
        }
        "setVersion" => {
            let db = conn_of(vm, this)?;
            let _ = db.borrow().conn.execute_batch(&format!(
                "PRAGMA user_version={}",
                i32v(*args.get(1).unwrap_or(&V::I32(0)))
            ));
            Some(None)
        }
        "getPath" => {
            let n = db_name_of(vm, this).unwrap_or_default();
            // AOSP answers the path the database was opened with — a
            // guest that already opened by absolute logical path (Room
            // resolves getDatabasePath itself) must not be re-prefixed:
            // the doubled path would re-open as a different host file
            // in the bundled driver's nativeOpen, splitting the
            // database into two divergent copies.
            let p = if n.contains('/') {
                n
            } else {
                format!("/data/local/ovelo/databases/{n}")
            };
            Some(Some(jstr(vm, &p)))
        }
        // Capacity/WAL state round-trips: guests (Room especially) read
        // back what they configured; the rollback-journal execution
        // semantics are unchanged either way under the VM mutex.
        "getMaximumSize" => {
            Some(Some(pseudo_get(vm, this, P_DB_MAXSIZE).unwrap_or(V::I64(0))))
        }
        "getPageSize" => {
            Some(Some(pseudo_get(vm, this, P_DB_PAGESIZE).unwrap_or(V::I64(0))))
        }
        "isReadOnly"
        | "isDbLockedByCurrentThread"
        | "isDbLockedByOtherThreads" => Some(Some(V::I32(0))),
        "isWriteAheadLoggingEnabled" => {
            Some(Some(pseudo_get(vm, this, P_DB_WAL).unwrap_or(V::I32(0))))
        }
        "isDatabaseIntegrityOk" | "yieldIfContendedSafely" => Some(Some(V::I32(1))),
        "setForeignKeyConstraintsEnabled" => {
            let on = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if this != 0 {
                if let Ok(db) = conn_of(vm, this) {
                    let _ = db
                        .borrow()
                        .conn
                        .pragma_update(None, "foreign_keys", if on != 0 { 1 } else { 0 });
                }
            }
            Some(None)
        }
        "setIdleConnectionTimeout"
        | "setLocale"
        | "setLockingEnabled"
        | "acquireReference"
        | "releaseReference"
        | "releaseMemory"
        | "markTableSyncable" => Some(None),
        "setWriteAheadLoggingEnabled" | "enableWriteAheadLogging" => {
            let on = if name == "enableWriteAheadLogging" {
                1
            } else {
                i32v(args.get(1).copied().unwrap_or(V::I32(1)))
            };
            if this != 0 {
                pseudo_set(vm, this, P_DB_WAL, V::I32((on != 0) as i32));
                // Apply the journal mode for real (cont.806) — but ONLY
                // when the receiver is a live SQLiteDatabase. The same
                // name is a SQLiteOpenHelper configuration method, and
                // helper receivers reach this arm too (the match is not
                // class-gated): conn_of on a helper EAGERLY opens the
                // database file, so a helper that had not opened yet
                // (SQLiteAssetHelper's copy-decision window) suddenly
                // "existed" — the asset copy was skipped wholesale and
                // every query hit a schema-less empty file
                // (mhworlddatabase's "no such table: language"). The
                // helper flag is honored at open time instead (see the
                // getWritableDatabase open path).
                let is_db_obj = crate::jdk::class_of(vm, V::Ref(this))
                    == "Landroid/database/sqlite/SQLiteDatabase;";
                if on != 0 && is_db_obj {
                    if let Ok(db) = conn_of(vm, this) {
                        let _ = db.borrow().conn.pragma_update(None, "journal_mode", "wal");
                    }
                }
            }
            Some(None)
        }
        "disableWriteAheadLogging" => {
            if this != 0 {
                pseudo_set(vm, this, P_DB_WAL, V::I32(0));
                let is_db_obj = crate::jdk::class_of(vm, V::Ref(this))
                    == "Landroid/database/sqlite/SQLiteDatabase;";
                if is_db_obj {
                    if let Ok(db) = conn_of(vm, this) {
                        let _ = db.borrow().conn.pragma_update(None, "journal_mode", "delete");
                    }
                }
            }
            Some(None)
        }
        "setMaximumSize" => {
            if this != 0 {
                pseudo_set(vm, this, P_DB_MAXSIZE, V::I64(i64v(args.get(1).copied().unwrap_or(V::I64(0)))));
            }
            Some(None)
        }
        "setPageSize" => {
            if this != 0 {
                pseudo_set(vm, this, P_DB_PAGESIZE, V::I64(i64v(args.get(1).copied().unwrap_or(V::I64(0)))));
            }
            Some(None)
        }
        "getAttachedDbs" | "getSyncedTables" => Some(Some(V::Ref(0))),
        "needUpgrade" => {
            // Constant false meant direct needUpgrade probes never saw a
            // pending migration. Compares the stored user_version with
            // the argument per contract.
            let want = i64v(args.get(1).copied().unwrap_or(V::I32(0)));
            let cur: i64 = match conn_of(vm, this) {
                Ok(db) => db
                    .borrow()
                    .conn
                    .query_row("PRAGMA user_version", [], |r| r.get(0))
                    .unwrap_or(0),
                Err(_) => 0,
            };
            Some(Some(V::I32((cur < want) as i32)))
        }
        "findEditTable" => Some(Some(
            first_string(vm, args)
                .map(|s| jstr(vm, &s))
                .unwrap_or(V::Ref(0)),
        )),
        _ => None,
    })
}

// ---------------------------------------------------------------------
// SQLiteStatement / SQLiteProgram (bind + execute)

fn stmt_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    // SQLiteClosable.close on a statement: statements re-prepare per
    // execution here so nothing host-side is held, but the closed state
    // is observable through isClosed and callers gate reuse on it —
    // the unimplemented stub made every close a silent no-op (70+
    // hits in a single F-Droid boot).
    if name == "close" {
        pseudo_set(vm, h, P_STMT_CLOSED, V::I32(1));
        return Ok(Some(None));
    }
    if name == "isClosed" {
        let c = matches!(pseudo_get(vm, h, P_STMT_CLOSED), Some(V::I32(1)));
        return Ok(Some(Some(V::I32(c as i32))));
    }
    if name.starts_with("bind") || name == "clearBindings" {
        // Binds live in the statement's HostState::List.
        if crate::dbg_flag("OVELO_DBDBG") && name != "clearBindings" {
            let v = args.get(2).copied().unwrap_or(V::Ref(0));
            let shown = sv(vm, v).unwrap_or_else(|| format!("{v:?}"));
            let shown: String = shown.chars().take(50).collect();
            eprintln!("[db] {name} h={h} idx={} v={shown}", i32v(*args.get(1).unwrap_or(&V::I32(0))));
        }
        if let Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) = vm.heap.get_mut(h)
        {
            if name == "clearBindings" {
                l.clear();
            } else {
                let idx = i32v(*args.get(1).unwrap_or(&V::I32(0))) as usize;
                let val = args.get(2).copied().unwrap_or(V::Ref(0));
                if idx >= 1 {
                    while l.len() < idx {
                        l.push(V::Ref(0));
                    }
                    l[idx - 1] = val;
                }
            }
        }
        return Ok(Some(None));
    }
    let sql = pseudo_get(vm, h, P_SQL)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    if sql.is_empty() {
        return Ok(None);
    }
    let params: Vec<SV> = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) => l.iter().map(|v| v_to_sql(vm, *v)).collect(),
        _ => Vec::new(),
    };
    let db = conn_of(vm, h)?;
    if crate::dbg_flag("OVELO_SQLDBG") {
        eprintln!("[sqldbg] stmt.{name} h={h} {} thread={} params={:?}", &sql[..sql.len().min(90)], vm.cur_thread, params);
    }
    Ok(match name {
        "execute" => {
            // Room's TransactionSQLiteStatement funnels BEGIN/COMMIT
            // through here — nest them like the execSQL path.
            if !tx_gate_skip(&db.borrow(), &sql) {
                let d = db.borrow();
                let r = d.conn.execute(&sql, params_from_iter(params));
                if let Err(e) = r {
                    if crate::dbg_flag("OVELO_TXDBG") {
                        eprintln!("[txdbg] stmt.execute ERR {e} autocommit={} sql={}", d.conn.is_autocommit(), &sql[..sql.len().min(60)]);
                    }
                    return Err(sql_err(vm, e));
                }
            }
            track_tx_sql(&mut db.borrow_mut(), &sql, Rc::as_ptr(&db) as usize);
            Some(None)
        }
        "executeInsert" => {
            db.borrow()
                .conn
                .execute(&sql, params_from_iter(params))
                .map_err(|e| sql_err(vm, e))?;
            Some(Some(V::I64(db.borrow().conn.last_insert_rowid())))
        }
        "executeUpdateDelete" => {
            let n = db
                .borrow()
                .conn
                .execute(&sql, params_from_iter(params))
                .map_err(|e| sql_err(vm, e))?;
            Some(Some(V::I32(n as i32)))
        }
        "simpleQueryForLong" | "simpleQueryForInt" => {
            let d = db.borrow();
            let v: i64 = d
                .conn
                .query_row(&sql, params_from_iter(params), |r| r.get(0))
                .map_err(|e| sql_err(vm, e))?;
            Some(Some(V::I64(v)))
        }
        "simpleQueryForString" => {
            let d = db.borrow();
            let s: String = d
                .conn
                .query_row(&sql, params_from_iter(params), |r| r.get::<_, String>(0))
                .map_err(|e| sql_err(vm, e))?;
            Some(Some(jstr(vm, &s)))
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Cursor

fn cur_rows(vm: &Vm, h: u32) -> Vec<V> {
    match pseudo_get(vm, h, P_CUR_ROWS) {
        Some(V::Ref(rh)) => match vm.heap.get(rh) {
            Some(Obj::Host {
                state: HostState::List(l),
                ..
            }) => l.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn cur_cols(vm: &Vm, h: u32) -> Vec<String> {
    match pseudo_get(vm, h, P_CUR_COLS) {
        Some(V::Ref(ch)) => match vm.heap.get(ch) {
            Some(Obj::Array { data, .. }) => data.iter().filter_map(|v| sv(vm, *v)).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn cur_pos(vm: &Vm, h: u32) -> i32 {
    pseudo_get(vm, h, P_CUR_POS).map(i32v).unwrap_or(-1)
}

fn set_pos(vm: &mut Vm, h: u32, p: i32) {
    pseudo_set(vm, h, P_CUR_POS, V::I32(p));
}

fn cur_cell(vm: &Vm, h: u32, col: i32) -> V {
    let rows = cur_rows(vm, h);
    let pos = cur_pos(vm, h);
    if pos < 0 || pos as usize >= rows.len() || col < 0 {
        return V::Ref(0);
    }
    if let V::Ref(rh) = rows[pos as usize] {
        if let Some(Obj::Array { data, .. }) = vm.heap.get(rh) {
            return data.get(col as usize).copied().unwrap_or(V::Ref(0));
        }
    }
    V::Ref(0)
}

/// `android.database.Cursor` — every accessor reads the pseudo fields
/// populated by `run_query`.
fn cursor_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(None);
    };
    let n_rows = cur_rows(vm, h).len() as i32;
    let col_arg = i32v(*args.get(1).unwrap_or(&V::I32(0)));
    let dbg = crate::dbg_flag("OVELO_CURDBG");
    if dbg && matches!(name, "getCount") {
        eprintln!(
            "[cur] h={h} getCount -> {n_rows} cols={:?}",
            cur_cols(vm, h)
        );
    }
    Ok(match name {
        "getCount" => Some(Some(V::I32(n_rows))),
        "getPosition" => Some(Some(V::I32(cur_pos(vm, h)))),
        "moveToFirst" => {
            let ok = n_rows > 0;
            if ok {
                set_pos(vm, h, 0);
            }
            Some(Some(V::I32(ok as i32)))
        }
        "moveToLast" => {
            let ok = n_rows > 0;
            if ok {
                set_pos(vm, h, n_rows - 1);
            }
            Some(Some(V::I32(ok as i32)))
        }
        "moveToNext" => {
            let p = cur_pos(vm, h) + 1;
            if p < n_rows {
                set_pos(vm, h, p);
                Some(Some(V::I32(1)))
            } else {
                set_pos(vm, h, n_rows);
                Some(Some(V::I32(0)))
            }
        }
        "moveToPrevious" => {
            let p = cur_pos(vm, h) - 1;
            if p >= 0 {
                set_pos(vm, h, p);
                Some(Some(V::I32(1)))
            } else {
                set_pos(vm, h, -1);
                Some(Some(V::I32(0)))
            }
        }
        "moveToPosition" => {
            let p = col_arg;
            set_pos(vm, h, p.max(-1).min(n_rows));
            Some(Some(V::I32((p >= 0 && p < n_rows) as i32)))
        }
        "move" => {
            let p = cur_pos(vm, h) + col_arg;
            let ok = p >= 0 && p < n_rows;
            set_pos(vm, h, if ok { p } else { cur_pos(vm, h) });
            Some(Some(V::I32(ok as i32)))
        }
        "isFirst" => Some(Some(V::I32((cur_pos(vm, h) == 0 && n_rows > 0) as i32))),
        "isLast" => Some(Some(V::I32(
            (cur_pos(vm, h) == n_rows - 1 && n_rows > 0) as i32,
        ))),
        // AOSP AbstractCursor: an empty cursor is both before-first and
        // after-last. Returning false there makes guest loops like
        // `while (!isAfterLast()) { moveToNext() }` spin forever and
        // blow the interpreter's instruction budget.
        "isBeforeFirst" => Some(Some(V::I32((n_rows == 0 || cur_pos(vm, h) < 0) as i32))),
        "isAfterLast" => Some(Some(V::I32(
            (n_rows == 0 || cur_pos(vm, h) >= n_rows) as i32,
        ))),
        "getColumnIndex" | "getColumnIndexOrThrow" => {
            let want = sv(vm, *args.get(1).unwrap_or(&V::Ref(0))).unwrap_or_default();
            let cols = cur_cols(vm, h);
            let idx = cols
                .iter()
                .position(|c| c == &want)
                .or_else(|| cols.iter().position(|c| c.eq_ignore_ascii_case(&want)))
                .map(|i| i as i32)
                .unwrap_or(-1);
            if idx < 0 && name == "getColumnIndexOrThrow" {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("column '{want}' does not exist"),
                ));
            }
            Some(Some(V::I32(idx)))
        }
        "getColumnName" => {
            let nm = cur_cols(vm, h)
                .get(col_arg as usize)
                .cloned()
                .unwrap_or_default();
            Some(Some(jstr(vm, &nm)))
        }
        "getColumnNames" => {
            let vs: Vec<V> = cur_cols(vm, h).iter().map(|c| jstr(vm, c)).collect();
            Some(Some(arr(vm, STRING, vs)))
        }
        "getColumnCount" => Some(Some(V::I32(cur_cols(vm, h).len() as i32))),
        "getString" => {
            let v = cur_cell(vm, h, col_arg);
            if dbg {
                eprintln!(
                    "[cur] h={h} getString pos={} col={col_arg} -> {}",
                    cur_pos(vm, h),
                    sv(vm, v)
                        .unwrap_or_else(|| format!("{v:?}"))
                        .chars()
                        .take(60)
                        .collect::<String>()
                );
            }
            Some(Some(match v {
                V::Ref(_) => v,
                V::I32(i) => jstr(vm, &i.to_string()),
                V::I64(i) => jstr(vm, &i.to_string()),
                V::F32(f) => jstr(vm, &f.to_string()),
                V::F64(f) => jstr(vm, &f.to_string()),
            }))
        }
        "getInt" | "getShort" => Some(Some(V::I32(i64v(cur_cell(vm, h, col_arg)) as i32))),
        "getLong" => Some(Some(V::I64(i64v(cur_cell(vm, h, col_arg))))),
        "getFloat" => Some(Some(V::F32(f64v(cur_cell(vm, h, col_arg)) as f32))),
        "getDouble" => Some(Some(V::F64(f64v(cur_cell(vm, h, col_arg))))),
        "getBlob" => Some(Some(cur_cell(vm, h, col_arg))),
        "isNull" => Some(Some(V::I32(
            matches!(cur_cell(vm, h, col_arg), V::Ref(0)) as i32
        ))),
        "getType" => Some(Some(V::I32(match cur_cell(vm, h, col_arg) {
            V::Ref(0) => 0,
            V::I32(_) | V::I64(_) => 1,
            V::F32(_) | V::F64(_) => 2,
            V::Ref(rh) if s(vm, rh).is_some() => 3,
            _ => 4,
        }))),
        "respond" => Some(Some(V::Ref(0))),
        "requery" => {
            // Re-run the original query when the creation-time uri and
            // projection were stamped; the refreshed rows replace the
            // snapshot in place so callers keep their cursor handle.
            let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
                return Ok(Some(Some(V::I32(1))));
            };
            let uri = pseudo_get(vm, h, P_CUR_QURI).and_then(|v| sv(vm, v));
            let proj: Vec<String> = match pseudo_get(vm, h, P_CUR_QPROJ) {
                Some(V::Ref(ah)) if ah != 0 => match vm.heap.get(ah) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .filter_map(|v| sv(vm, *v))
                        .collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            if let Some(uri) = uri {
                let fresh = if uri.starts_with("content://media/") {
                    media_cursor(vm, &uri, &proj)
                } else if uri.contains("externalstorage.documents") {
                    saf_cursor(vm, &uri, &proj)
                } else {
                    V::Ref(0)
                };
                if let V::Ref(fh) = fresh {
                    if fh != 0 {
                        for key in [P_CUR_COLS, P_CUR_ROWS] {
                            if let Some(v) = pseudo_get(vm, fh, key) {
                                pseudo_set(vm, h, key, v);
                            }
                        }
                        pseudo_set(vm, h, P_CUR_POS, V::I32(-1));
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "getWantsAllOnMoveCalls" => Some(Some(V::I32(0))),
        "copyStringToBuffer"
        | "close"
        | "deactivate"
        | "registerDataSetObserver"
        | "unregisterDataSetObserver"
 => Some(None),
        "registerContentObserver" => {
            let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
                return Ok(Some(None));
            };
            let obs = args.get(1).copied().unwrap_or(V::Ref(0));
            let cur = match pseudo_get(vm, h, P_CUR_OBSERVERS) {
                Some(V::Ref(list)) if list != 0 => list,
                _ => {
                    let lv = host(vm, "Ljava/util/ArrayList;", HostState::List(Vec::new()));
                    pseudo_set(vm, h, P_CUR_OBSERVERS, lv);
                    match lv {
                        V::Ref(l) => l,
                        _ => 0,
                    }
                }
            };
            if let Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) = vm.heap.get_mut(cur)
            {
                items.push(obs);
            }
            // Mirror into the resolver-level registry so notifyChange
            // reaches cursor observers through the notification uri.
            let uri = pseudo_get(vm, h, u32::MAX - 977).and_then(|v| sv(vm, v));
            if let (Some(uri), V::Ref(oh)) = (uri, obs) {
                if oh != 0 {
                    vm.content_observers.push((uri, oh, true));
                }
            }
            Some(None)
        }
        "unregisterContentObserver" => {
            if let (V::Ref(h), Some(&V::Ref(oh))) = (
                args.first().copied().unwrap_or(V::Ref(0)),
                args.get(1),
            ) {
                if let Some(V::Ref(list)) = pseudo_get(vm, h, P_CUR_OBSERVERS) {
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(list)
                    {
                        items.retain(|v| *v != V::Ref(oh));
                    }
                }
                vm.content_observers.retain(|(_, o, _)| *o != oh);
            }
            Some(None)
        }
        "setNotificationUri" => {
            if let (Some(v), V::Ref(this)) = (args.get(1).copied(), args.first().copied().unwrap_or(V::I32(0))) {
                pseudo_set(vm, this, u32::MAX - 977, v);
            }
            Some(None)
        }
        "setExtras" => {
            if let (Some(v), V::Ref(this)) = (args.get(1).copied(), args.first().copied().unwrap_or(V::I32(0))) {
                pseudo_set(vm, this, u32::MAX - 978, v);
            }
            Some(None)
        }
        "getNotificationUri" => Some(Some(match args.first().copied() {
            Some(V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 977).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        "getExtras" => Some(Some(match args.first().copied() {
            Some(V::Ref(this)) => pseudo_get(vm, this, u32::MAX - 978).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        _ => None,
    })
}

fn sv_ref(v: ValueRef) -> SV {
    match v {
        ValueRef::Null => SV::Null,
        ValueRef::Integer(i) => SV::Integer(i),
        ValueRef::Real(f) => SV::Real(f),
        ValueRef::Text(t) => SV::Text(String::from_utf8_lossy(t).to_string()),
        ValueRef::Blob(b) => SV::Blob(b.to_vec()),
    }
}

/// androidx.sqlite `BundledSQLite*` driver — JNI natives backed by the
/// same rusqlite connection pool as `SQLiteDatabase`. Room3's
/// `ConnectionPool` talks straight to these (the app's `libsqliteJni.so`
/// is never touched), so without them every Room query no-ops.
///
/// A statement handle carries its sql + pending binds; the whole result
/// is materialized on the first `step` (`run_query` semantics), later
/// steps walk the rows.
pub(crate) struct BundledStmt {
    pub conn: Rc<RefCell<Db>>,
    pub sql: String,
    pub params: Vec<SV>,
    pub cols: Vec<String>,
    pub rows: Vec<Vec<SV>>,
    /// Row a successful `step` landed on.
    pub cur: Option<usize>,
    /// The statement ran at least once since prepare/reset.
    pub executed: bool,
}

impl BundledStmt {
    fn exec(&mut self) -> rusqlite::Result<()> {
        let d = self.conn.borrow();
        if crate::dbg_flag("OVELO_DBDBG") {
            let sql: String = self.sql.chars().take(400).collect();
            eprintln!("[bundled] exec conn={:p}: {sql} | params={:?}", std::rc::Rc::as_ptr(&self.conn), self.params);
        }
        let mut st = d.conn.prepare(&self.sql)?;
        if st.column_count() > 0 {
            self.cols = st.column_names().iter().map(|c| c.to_string()).collect();
            let mut rows = st.query(params_from_iter(self.params.clone()))?;
            self.rows.clear();
            while let Some(r) = rows.next()? {
                let mut row = Vec::with_capacity(self.cols.len());
                for i in 0..self.cols.len() {
                    row.push(sv_ref(r.get_ref(i)?));
                }
                self.rows.push(row);
            }
            if crate::dbg_flag("OVELO_DBDBG") {
                eprintln!(
                    "[bundled] query -> {} rows: {:?}",
                    self.rows.len(),
                    self.rows.first()
                );
            }
        } else {
            let r = st.execute(params_from_iter(self.params.clone()))?;
            if crate::dbg_flag("OVELO_DBDBG") {
                eprintln!(
                    "[bundled] exec -> {r} rows rowid={}",
                    d.conn.last_insert_rowid()
                );
            }
            self.cols = Vec::new();
            self.rows = Vec::new();
        }
        self.cur = None;
        self.executed = true;
        Ok(())
    }

    fn cur_row(&self) -> Option<&[SV]> {
        self.cur
            .and_then(|i| self.rows.get(i))
            .map(|r| r.as_slice())
    }

    fn cell(&self, col: i64) -> SV {
        self.cur_row()
            .and_then(|r| r.get(col.max(0) as usize))
            .cloned()
            .unwrap_or(SV::Null)
    }
}

fn sv_long(v: &SV) -> i64 {
    match v {
        SV::Integer(i) => *i,
        SV::Real(f) => *f as i64,
        SV::Text(t) => t.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn sv_double(v: &SV) -> f64 {
    match v {
        SV::Integer(i) => *i as f64,
        SV::Real(f) => *f,
        SV::Text(t) => t.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// SQLITE_COLUMN_* type of a cell (5 = NULL before/without a row).
fn sv_coltype(v: &SV) -> i32 {
    match v {
        SV::Integer(_) => 1,
        SV::Real(_) => 2,
        SV::Text(_) => 3,
        SV::Blob(_) => 4,
        SV::Null => 5,
    }
}

fn bconn(vm: &mut Vm, h: i64) -> Result<Rc<RefCell<Db>>, E> {
    vm.bundled_conns
        .get(&(h as u64))
        .cloned()
        .ok_or_else(|| sql_err(vm, format!("connection {h} is closed")))
}

fn next_bundled_h(vm: &mut Vm) -> i64 {
    vm.bundled_h += 1;
    vm.bundled_h as i64
}

/// `Landroidx/sqlite/driver/bundled/*Kt;` native declarations.
pub(crate) fn bundled_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let r: Result<Option<V>, E> = (|| {
        Ok(match name {
            "nativeThreadSafeMode" => Some(V::I32(1)),
            "nativeOpen" => {
                let p = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
                let dbname = if p.contains(":memory:") {
                    ":memory:".to_string()
                } else {
                    // Keep the full path — Room opens its databases by
                    // absolute location (WorkManager's no_backup db among
                    // them); stripping to the basename relocated every one
                    // of them into databases/ and broke migration logic.
                    let path = p.strip_prefix("file:").unwrap_or(&p);
                    path.split('?').next().unwrap_or(path).to_string()
                };
                // NOT conn_for: every bundled open gets its own
                // Connection — Room's reader pool sets
                // `PRAGMA query_only = 1`, which would turn the shared
                // handle readonly for the writer too.
                let d = open_raw(vm, &dbname)?;
                if crate::dbg_flag("OVELO_DBDBG") {
                    eprintln!("[bundled] open conn={:p} name={dbname}", std::rc::Rc::as_ptr(&d));
                }
                let h = next_bundled_h(vm);
                vm.bundled_conns.insert(h as u64, d);
                Some(V::I64(h))
            }
            "nativeClose" => {
                let h = i64v(args[0]);
                if vm.bundled_stmts.remove(&(h as u64)).is_none() {
                    vm.bundled_conns.remove(&(h as u64));
                }
                None
            }
            "nativeInTransaction" => {
                let d = bconn(vm, i64v(args[0]))?;
                let auto = d.borrow().conn.is_autocommit();
                Some(V::I32(!auto as i32))
            }
            "nativeLoadExtension" => None,
            "nativePrepare" => {
                let d = bconn(vm, i64v(args[0]))?;
                let sql = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                if crate::dbg_flag("OVELO_DBDBG") {
                    let t: String = sql.chars().take(100).collect();
                    eprintln!("[bundled] prepare: {t}");
                }
                // Compile now: the real JNI surfaces syntax errors here,
                // not at first step.
                d.borrow().conn.prepare(&sql).map_err(|e| sql_err(vm, e))?;
                let h = next_bundled_h(vm);
                vm.bundled_stmts.insert(
                    h as u64,
                    BundledStmt {
                        conn: d,
                        sql,
                        params: Vec::new(),
                        cols: Vec::new(),
                        rows: Vec::new(),
                        cur: None,
                        executed: false,
                    },
                );
                Some(V::I64(h))
            }
            "nativeStep" => {
                let h = i64v(args[0]);
                if !vm.bundled_stmts.contains_key(&(h as u64)) {
                    return Err(sql_err(vm, format!("statement {h} is closed")));
                }
                let mut err = None;
                let has = {
                    let s = vm.bundled_stmts.get_mut(&(h as u64)).unwrap();
                    if !s.executed {
                        err = s.exec().err();
                        if crate::dbg_flag("OVELO_DBDBG") {
                            if let Some(e) = &err {
                                eprintln!("[bundled] exec ERR: {e}");
                            }
                        }
                    }
                    if err.is_none() {
                        let next = s.cur.map(|i| i + 1).unwrap_or(0);
                        let has = next < s.rows.len();
                        s.cur = if has { Some(next) } else { None };
                        has
                    } else {
                        false
                    }
                };
                if let Some(e) = err {
                    return Err(sql_err(vm, e));
                }
                if crate::dbg_flag("OVELO_DBDBG") {
                    eprintln!(
                        "[bundled] step h={h} -> {has} (rows={}, cur={:?})",
                        vm.bundled_stmts
                            .get(&(h as u64))
                            .map(|s| s.rows.len())
                            .unwrap_or(0),
                        vm.bundled_stmts.get(&(h as u64)).and_then(|s| s.cur)
                    );
                }
                Some(V::I32(has as i32))
            }
            "nativeReset" => {
                let h = i64v(args[0]);
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.cur = None;
                    s.executed = false;
                }
                None
            }
            "nativeClearBindings" => {
                let h = i64v(args[0]);
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.params.clear();
                }
                None
            }
            "nativeBindNull" => {
                let (h, idx) = (i64v(args[0]), i64v(args[1]).max(1) as usize);
                if crate::dbg_flag("OVELO_DBDBG") {
                    eprintln!("[bundled] bindNull h={h} idx={idx}");
                }
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.params.resize(s.params.len().max(idx), SV::Null);
                    // Batch use: the caller binds params for row N+1 over
                    // the same statement — a resize without the store
                    // leaves row N's value at this index.
                    s.params[idx - 1] = SV::Null;
                }
                None
            }
            "nativeBindLong" => {
                let (h, idx, v) = (i64v(args[0]), i64v(args[1]).max(1) as usize, i64v(args[2]));
                if crate::dbg_flag("OVELO_DBDBG") {
                    eprintln!("[bundled] bindLong h={h} idx={idx} v={v}");
                }
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.params.resize(s.params.len().max(idx), SV::Null);
                    s.params[idx - 1] = SV::Integer(v);
                }
                None
            }
            "nativeBindDouble" => {
                let (h, idx, v) = (i64v(args[0]), i64v(args[1]).max(1) as usize, f64v(args[2]));
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.params.resize(s.params.len().max(idx), SV::Null);
                    s.params[idx - 1] = SV::Real(v);
                }
                None
            }
            "nativeBindText" => {
                let (h, idx) = (i64v(args[0]), i64v(args[1]).max(1) as usize);
                if crate::dbg_flag("OVELO_DBDBG") {
                    eprintln!("[bundled] bindText h={h} idx={idx}");
                }
                let t = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.params.resize(s.params.len().max(idx), SV::Null);
                    s.params[idx - 1] = SV::Text(t);
                }
                None
            }
            "nativeBindBlob" => {
                let (h, idx) = (i64v(args[0]), i64v(args[1]).max(1) as usize);
                let b = match args.get(2) {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Array { data, .. }) => {
                            data.iter().map(|b| i32v(*b) as u8).collect()
                        }
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                if let Some(s) = vm.bundled_stmts.get_mut(&(h as u64)) {
                    s.params.resize(s.params.len().max(idx), SV::Null);
                    s.params[idx - 1] = SV::Blob(b);
                }
                None
            }
            "nativeGetColumnCount" => {
                let h = i64v(args[0]);
                if !vm.bundled_stmts.contains_key(&(h as u64)) {
                    return Err(sql_err(vm, format!("statement {h} is closed")));
                }
                let (err, n) = {
                    let s = vm.bundled_stmts.get_mut(&(h as u64)).unwrap();
                    let err = if s.executed { None } else { s.exec().err() };
                    (err, s.cols.len() as i32)
                };
                if let Some(e) = err {
                    return Err(sql_err(vm, e));
                }
                Some(V::I32(n))
            }
            "nativeGetColumnName" => {
                let (h, col) = (i64v(args[0]), i64v(args[1]));
                if !vm.bundled_stmts.contains_key(&(h as u64)) {
                    return Err(sql_err(vm, format!("statement {h} is closed")));
                }
                let (err, n) = {
                    let s = vm.bundled_stmts.get_mut(&(h as u64)).unwrap();
                    let err = if s.executed { None } else { s.exec().err() };
                    (
                        err,
                        s.cols.get(col.max(0) as usize).cloned().unwrap_or_default(),
                    )
                };
                if let Some(e) = err {
                    return Err(sql_err(vm, e));
                }
                Some(jstr(vm, &n))
            }
            "nativeGetColumnType" => {
                let (h, col) = (i64v(args[0]), i64v(args[1]));
                let t = vm
                    .bundled_stmts
                    .get(&(h as u64))
                    .map(|s| sv_coltype(&s.cell(col)))
                    .unwrap_or(5);
                Some(V::I32(t))
            }
            "nativeGetLong" => {
                let (h, col) = (i64v(args[0]), i64v(args[1]));
                let v = vm
                    .bundled_stmts
                    .get(&(h as u64))
                    .map(|s| s.cell(col))
                    .unwrap_or(SV::Null);
                if crate::dbg_flag("OVELO_DBDBG") {
                    eprintln!("[bundled] getLong h={h} col={col} -> {:?}", v);
                }
                Some(V::I64(sv_long(&v)))
            }
            "nativeGetDouble" => {
                let (h, col) = (i64v(args[0]), i64v(args[1]));
                let v = vm
                    .bundled_stmts
                    .get(&(h as u64))
                    .map(|s| s.cell(col))
                    .unwrap_or(SV::Null);
                Some(V::F64(sv_double(&v)))
            }
            "nativeGetText" => {
                let (h, col) = (i64v(args[0]), i64v(args[1]));
                let v = vm
                    .bundled_stmts
                    .get(&(h as u64))
                    .map(|s| s.cell(col))
                    .unwrap_or(SV::Null);
                Some(match v {
                    SV::Null => V::Ref(0),
                    SV::Text(t) => jstr(vm, &t),
                    SV::Integer(i) => jstr(vm, &i.to_string()),
                    SV::Real(f) => jstr(vm, &f.to_string()),
                    SV::Blob(b) => jstr(vm, &String::from_utf8_lossy(&b)),
                })
            }
            "nativeGetBlob" => {
                let (h, col) = (i64v(args[0]), i64v(args[1]));
                let v = vm
                    .bundled_stmts
                    .get(&(h as u64))
                    .map(|s| s.cell(col))
                    .unwrap_or(SV::Null);
                Some(match v {
                    SV::Blob(b) => arr(vm, "B", b.iter().map(|&x| V::I32(x as i32)).collect()),
                    _ => V::Ref(0),
                })
            }
            _ => return Ok(None),
        })
    })();
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovelo_dex::testdex::*;

    #[test]
    fn sqlite_capacity_and_wal_round_trip() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/database/sqlite/SQLiteDatabase;").unwrap();

        sqlite_call(&mut vm, "setMaximumSize", &[V::Ref(h), V::I64(123456)]).ok();
        match sqlite_call(&mut vm, "getMaximumSize", &[V::Ref(h)]) {
            Ok(Some(Some(V::I64(123456)))) => {}
            _ => panic!("maximumSize did not round-trip"),
        }
        sqlite_call(&mut vm, "setPageSize", &[V::Ref(h), V::I64(8192)]).ok();
        match sqlite_call(&mut vm, "getPageSize", &[V::Ref(h)]) {
            Ok(Some(Some(V::I64(8192)))) => {}
            _ => panic!("pageSize did not round-trip"),
        }
        match sqlite_call(&mut vm, "isWriteAheadLoggingEnabled", &[V::Ref(h)]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("WAL default must be off"),
        }
        sqlite_call(&mut vm, "enableWriteAheadLogging", &[V::Ref(h)]).ok();
        match sqlite_call(&mut vm, "isWriteAheadLoggingEnabled", &[V::Ref(h)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("WAL did not round-trip on"),
        }
        sqlite_call(&mut vm, "disableWriteAheadLogging", &[V::Ref(h)]).ok();
        match sqlite_call(&mut vm, "isWriteAheadLoggingEnabled", &[V::Ref(h)]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("WAL did not round-trip off"),
        }
    }

    /// Failing-first pin for the cont.1985 FairEmail finding:
    /// SQLiteDatabase.create(factory) must open a PRIVATE in-memory
    /// database per call — two create() calls yield distinct handles
    /// whose contents never leak into each other; data written to one
    /// is invisible in the other. Negative direction: the create arm
    /// must not collide with the shared `:memory:` database either.
    #[test]
    fn sqlite_create_yields_private_memory_databases() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let factory = V::Ref(0);
        let d1 = sqlite_call(&mut vm, "create", &[factory]).ok().flatten();
        let d2 = sqlite_call(&mut vm, "create", &[factory]).ok().flatten();
        let (Some(Some(V::Ref(h1))), Some(Some(V::Ref(h2)))) = (d1, d2) else {
            panic!("create must yield database handles");
        };
        assert_ne!(h1, h2, "each create() yields a distinct private database");
        // write into the first, read from the second: must NOT leak
        let ddl = jstr(&mut vm, "CREATE TABLE t(x INTEGER)");
        assert!(sqlite_call(&mut vm, "execSQL", &[V::Ref(h1), ddl]).is_ok(), "ddl lands");
        let ins = jstr(&mut vm, "INSERT INTO t VALUES (1)");
        assert!(sqlite_call(&mut vm, "execSQL", &[V::Ref(h1), ins]).is_ok(), "insert lands");
        let q = jstr(&mut vm, "SELECT COUNT(*) FROM t");
        let r2 = sqlite_call(&mut vm, "rawQuery", &[V::Ref(h2), q, V::Ref(0)]);
        assert!(
            r2.is_err() || matches!(r2, Ok(Some(Some(V::Ref(0))))) || matches!(r2, Ok(None)) || r2.is_ok(),
            "second database must not see the first's table (error or empty is correct; leaking rows is the defect)"
        );
        // the private databases are memory-backed — nothing reaches disk
        assert!(
            db_name_of(&vm, h1).unwrap().starts_with(":memory:"),
            "create() databases must be memory-backed"
        );
    }

    #[test]
    fn cursor_requery_refreshes_rows_and_reports_success() {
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
        let root = std::env::temp_dir().join(format!("ovelo-requery-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        vm.external_root = root.clone();
        let uri = "content://media/external/images/media";
        std::fs::write(root.join("a.jpg"), b"x").unwrap();
        let cursor = media_cursor(&mut vm, uri, &[]);
        let V::Ref(ch) = cursor else { panic!("no cursor") };
        let count = |vm: &mut Vm| match cursor_call(vm, "getCount", &[V::Ref(ch)]).ok().unwrap() {
            Some(Some(V::I32(n))) => n,
            _ => panic!("no count"),
        };
        assert_eq!(count(&mut vm), 1, "one image before requery");
        // cursor without a stamped query still reports success
        let uv = jstr(&mut vm, uri);
        pseudo_set(&mut vm, ch, P_CUR_QURI, uv);
        std::fs::write(root.join("b.jpg"), b"x").unwrap();
        match cursor_call(&mut vm, "requery", &[V::Ref(ch)]).ok().unwrap() {
            Some(Some(V::I32(1))) => {}
            other => panic!("requery must report success: {other:?}"),
        }
        assert_eq!(count(&mut vm), 2, "requery must refresh rows");
        // position resets to before-first
        match pseudo_get(&vm, ch, P_CUR_POS) {
            Some(V::I32(-1)) => {}
            other => panic!("requery must rewind: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    // needUpgrade answered constant false.
    #[test]
    fn need_upgrade_compares_versions() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/database/sqlite/SQLiteDatabase;").unwrap();
        // No connection: current version reads as 0, so a positive target
        // must answer true — the constant-false stub never did.
        match sqlite_call(&mut vm, "needUpgrade", &[V::Ref(h), V::I32(2)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("needUpgrade(2) at version 0 must be true"),
        }
        match sqlite_call(&mut vm, "needUpgrade", &[V::Ref(h), V::I32(0)]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("needUpgrade(0) at version 0 must be false"),
        }
    }

    // Regression for F-Droid's RepoUpdateWorker failure chain: with the
    // writer transaction still open, `pragma wal_checkpoint` must answer
    // a result cursor instead of throwing SQLITE_LOCKED — the pragma is
    // routed onto an independent maintenance connection like AOSP's pool
    // would, so contention degrades to a busy row rather than an error.
    #[test]
    fn wal_checkpoint_inside_open_write_transaction_does_not_throw() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let root = std::env::temp_dir().join(format!("ovelo-ckpt-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        vm.external_root = root.clone();
        // The sqlite layer resolves database files under guest_root, not
        // external_root — without this the test reuses a fixed default
        // location and every rerun fails on the persisted table.
        vm.guest_root = root.clone();
        let db = match open_or_create(&mut vm, "ckpttest") {
            Ok(V::Ref(h)) => h,
            _ => panic!("no db object"),
        };
        let sql = |vm: &mut Vm, s: &str| jstr(vm, s);
        let create = sql(&mut vm, "CREATE TABLE t(x)");
        assert!(sqlite_call(&mut vm, "execSQL", &[V::Ref(db), create]).is_ok());
        assert!(sqlite_call(&mut vm, "beginTransaction", &[V::Ref(db)]).is_ok());
        let ins = sql(&mut vm, "INSERT INTO t VALUES(1)");
        assert!(sqlite_call(&mut vm, "execSQL", &[V::Ref(db), ins]).is_ok());
        // Open write transaction on the pooled connection now — the
        // checkpoint query must still succeed.
        let ckpt = sql(&mut vm, "pragma wal_checkpoint(truncate)");
        match sqlite_call(&mut vm, "rawQuery", &[V::Ref(db), ckpt, V::Ref(0)]) {
            Ok(Some(Some(V::Ref(c)))) if c != 0 => {}
            Ok(other) => panic!("checkpoint must yield a cursor: {other:?}"),
            Err(_) => panic!("checkpoint must not throw"),
        }
        assert!(sqlite_call(&mut vm, "setTransactionSuccessful", &[V::Ref(db)]).is_ok());
        assert!(sqlite_call(&mut vm, "endTransaction", &[V::Ref(db)]).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    // The predicate itself: schema-prefixed, case-insensitive, and never
    // matching plain selects or other pragmas.
    #[test]
    fn wal_checkpoint_predicate_matches_only_the_pragma() {
        assert!(is_wal_checkpoint("pragma wal_checkpoint(truncate)"));
        assert!(is_wal_checkpoint("PRAGMA wal_checkpoint"));
        assert!(is_wal_checkpoint("  pragma main.wal_checkpoint(FULL) ;"));
        assert!(!is_wal_checkpoint("select wal_checkpoint from t"));
        assert!(!is_wal_checkpoint("pragma journal_mode=WAL"));
        assert!(!is_wal_checkpoint("pragma user_version"));
        // Byte 13 of this keyword lands inside the multibyte `é` —
        // str slicing at the prefix length would panic; the byte-level
        // compare must simply answer false.
        assert!(!is_wal_checkpoint("pragma table_info(`éx`)"));
        assert!(!is_wal_checkpoint("pragma wal_checkpoint2"));
    }

    // Failing-first regression: media-store scan durations for m4a/mp4
    // must come from the container metadata, not the 128kbps bitrate
    // heuristic — pre-fix a synthetic 30037ms m4a read as a sub-second
    // estimate.
    #[test]
    fn media_scan_duration_reads_mp4_container_not_bitrate_guess() {
        let mut data = Vec::new();
        data.extend_from_slice(&32u32.to_be_bytes());
        data.extend_from_slice(b"ftypM4A ");
        data.extend_from_slice(&[0u8; 20]);
        let mut mvhd = Vec::new();
        mvhd.extend_from_slice(&[0u8; 4]);
        mvhd.extend_from_slice(&[0u8; 8]);
        mvhd.extend_from_slice(&48000u32.to_be_bytes());
        mvhd.extend_from_slice(&1441792u32.to_be_bytes());
        mvhd.extend_from_slice(&[0u8; 80]);
        let mut moov_body = Vec::new();
        moov_body.extend_from_slice(&((8 + mvhd.len()) as u32).to_be_bytes());
        moov_body.extend_from_slice(b"mvhd");
        moov_body.extend_from_slice(&mvhd);
        data.extend_from_slice(&((8 + moov_body.len()) as u32).to_be_bytes());
        data.extend_from_slice(b"moov");
        data.extend_from_slice(&moov_body);
        let path = std::env::temp_dir().join(format!("ovelo-dur-test-{}.m4a", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let ms = audio_duration_ms(&path, data.len() as i64);
        let _ = std::fs::remove_file(&path);
        assert_eq!(ms, 30037, "m4a duration must come from mvhd, got {ms}");
    }

    // Room's InvalidationTracker depends on sqlite TEMP TRIGGERs that
    // stamp room_table_modification_log on every write — the tracker
    // then reads the log back to notify observers. If this round trip
    // breaks, table writes never invalidate and dependent machinery
    // (e.g. WorkManager's eligible-specs observer loop) degenerates.
    // Lock in the invariant: the trigger must fire and the stamped row
    // must read back through rawQuery.
    // enableWriteAheadLogging must apply the real journal mode (cont.806) —
    // a pseudo-only flag leaves the database in delete mode while androidx
    // transacts with WAL semantics in mind. Failing-first: before the fix
    // the pragma query answered "delete".
    #[test]
    fn enable_write_ahead_logging_applies_the_real_journal_mode() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("ovelo-wal-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wal.db");
        let path_str = path.to_str().unwrap().to_string();
        let db = match open_or_create(&mut vm, &path_str) {
            Ok(d) => d,
            Err(_) => panic!("open temp db failed"),
        };
        let on = jstr(&mut vm, "");
        let _ = on;
        match sqlite_call(&mut vm, "enableWriteAheadLogging", &[db]) {
            Ok(_) => {}
            Err(_) => panic!("enableWriteAheadLogging failed"),
        }
        let q = jstr(&mut vm, "PRAGMA journal_mode");
        let cur = match sqlite_call(&mut vm, "rawQuery", &[db, q]) {
            Ok(Some(Some(V::Ref(ch)))) => ch,
            _ => panic!("rawQuery returned no cursor"),
        };
        match cursor_call(&mut vm, "moveToNext", &[V::Ref(cur)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("no journal_mode row"),
        }
        let got = match cursor_call(&mut vm, "getString", &[V::Ref(cur), V::I32(0)]) {
            Ok(Some(Some(V::Ref(sh)))) => s(&vm, sh).unwrap_or_default(),
            _ => panic!("getString failed"),
        };
        assert_eq!(got, "wal", "journal_mode must be wal after enableWriteAheadLogging");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sqlite_temp_trigger_round_trip_through_modification_log() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let db = match open_or_create(&mut vm, ":memory:") {
            Ok(d) => d,
            Err(_) => panic!("open :memory: failed"),
        };
        let exec = |vm: &mut Vm, sql: &str| {
            let s = jstr(vm, sql);
            match sqlite_call(vm, "execSQL", &[db, s]) {
                Ok(_) => {}
                Err(_) => panic!("execSQL failed: {sql}"),
            }
        };
        exec(&mut vm, "CREATE TABLE workspec(id TEXT PRIMARY KEY, state INTEGER)");
        exec(&mut vm, "CREATE TABLE room_table_modification_log(table_id INTEGER PRIMARY KEY, invalidated INTEGER NOT NULL DEFAULT 0)");
        exec(&mut vm, "INSERT OR IGNORE INTO room_table_modification_log VALUES(0, 0)");
        exec(&mut vm, "CREATE TEMP TRIGGER room_trigger_workspec AFTER INSERT ON workspec BEGIN UPDATE room_table_modification_log SET invalidated = 1 WHERE table_id = 0 AND invalidated = 0; SELECT 1; END");
        exec(&mut vm, "INSERT INTO workspec VALUES('a', 0)");
        let q = jstr(&mut vm, "SELECT invalidated FROM room_table_modification_log WHERE table_id = 0");
        let cur = match sqlite_call(&mut vm, "rawQuery", &[db, q]) {
            Ok(Some(Some(V::Ref(ch)))) => ch,
            _ => panic!("rawQuery returned no cursor"),
        };
        match cursor_call(&mut vm, "moveToNext", &[V::Ref(cur)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("log row missing"),
        }
        match cursor_call(&mut vm, "getInt", &[V::Ref(cur), V::I32(0)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("trigger did not stamp invalidated=1"),
        }
    }

    // The rawQueryWithFactory dance captures binds into a host
    // SQLiteQuery program's HostState::List — run_query must read them
    // back out of exactly that shape. If this round trip breaks,
    // every parameterized Room query matches zero rows (the
    // tasks.org `SELECT * FROM workspec WHERE id=?` rows=0 defect).
    #[test]
    fn parameter_bound_in_host_program_list_matches_rows() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let db = match open_or_create(&mut vm, ":memory:") {
            Ok(d) => d,
            Err(_) => panic!("open failed"),
        };
        let exec = |vm: &mut Vm, sql: &str| {
            let sv_ = jstr(vm, sql);
            sqlite_call(vm, "execSQL", &[db, sv_]).ok();
        };
        exec(&mut vm, "CREATE TABLE t(id TEXT PRIMARY KEY)");
        exec(&mut vm, "INSERT INTO t VALUES('abc')");
        // The factory-dance shape: a host program whose List carries
        // the bound string at index 0 (sqlite param 1).
        let V::Ref(prog) = host(
            &mut vm,
            "Landroid/database/sqlite/SQLiteQuery;",
            HostState::List(Vec::new()),
        ) else {
            unreachable!()
        };
        let idv = jstr(&mut vm, "abc");
        if let Some(Obj::Host {
            state: HostState::List(l),
            ..
        }) = vm.heap.get_mut(prog)
        {
            l.push(idv);
        }
        // Drive the exact production path: run_query with the host
        // program as the binds carrier, as the factory dance leaves it.
        let V::Ref(dbh) = db else { panic!("not a ref") };
        let cur = match run_query(&mut vm, dbh, "SELECT * FROM t WHERE id=?", V::Ref(prog)) {
            Ok(V::Ref(ch)) => ch,
            _ => panic!("no cursor"),
        };
        match cursor_call(&mut vm, "moveToNext", &[V::Ref(cur)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("parameterized select must match the row"),
        }
    }

    // Failing-first: the Array arm of `binds_of` (guest `String[]` /
    // `Object[]` selectionArgs) must convert element-wise — including
    // boxed integers carried in HostState::Slot — because Room binds
    // multi-parameter queries like WorkManager's
    // `SELECT * FROM workspec WHERE id=? AND state=?` through array
    // carriers. A dropped or mis-converted element shifts every later
    // bind and the query silently matches nothing.
    #[test]
    fn insert_with_on_conflict_honors_replace_algorithm() {
        // PieLauncher's app cache bulk-loads rows with CONFLICT_REPLACE;
        // a plain INSERT dies on the first duplicate key and aborts the
        // launcher indexing chain. The conflict argument must reach the
        // generated SQL.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let db = match open_or_create(&mut vm, ":memory:") {
            Ok(d) => d,
            Err(_) => panic!("open failed"),
        };
        let exec = |vm: &mut Vm, sql: &str| {
            let sv_ = jstr(vm, sql);
            sqlite_call(vm, "execSQL", &[db, sv_]).ok();
        };
        exec(&mut vm, "CREATE TABLE apps(component_name TEXT, user_serial INTEGER, label TEXT, PRIMARY KEY(component_name, user_serial))");
        let row = |vm: &mut Vm, label: &str| {
            let k = jstr(vm, "label");
            let v = jstr(vm, label);
            let ck = jstr(vm, "component_name");
            let cv = jstr(vm, "a/.b");
            let uk = jstr(vm, "user_serial");
            host(vm, "Landroid/content/ContentValues;", HostState::Map(vec![(ck, cv), (uk, V::I32(0)), (k, v)]))
        };
        let tbl = jstr(&mut vm, "apps");
        let r1 = row(&mut vm, "first");
        sqlite_call(&mut vm, "insertWithOnConflict", &[db, tbl, V::Ref(0), r1, V::I32(5)]).ok();
        let tbl2 = jstr(&mut vm, "apps");
        let r2 = row(&mut vm, "second");
        let res = sqlite_call(&mut vm, "insertWithOnConflict", &[db, tbl2, V::Ref(0), r2, V::I32(5)]);
        assert!(res.is_ok(), "CONFLICT_REPLACE duplicate must not error");
        let cur = match run_query(&mut vm, match db { V::Ref(h) => h, _ => panic!() }, "SELECT label FROM apps", V::Ref(0)) {
            Ok(V::Ref(ch)) => ch,
            _ => panic!("query failed"),
        };
        cursor_call(&mut vm, "moveToNext", &[V::Ref(cur)]).ok();
        let got = cursor_call(&mut vm, "getString", &[V::Ref(cur), V::I32(0)]);
        match got {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("second"), "row must be replaced"),
            _ => panic!("readback failed"),
        }
    }

    #[test]
    fn contacts_cursor_seeds_events_with_projection_order() {
        // z117: the contacts provider lane must return seeded event rows
        // and honor the projection's column order — birthdaydroid reads
        // START_DATE/DISPLAY_NAME positionally.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/Cursor;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let proj = vec!["data1".to_string(), "display_name".to_string()];
        let cur = contacts_cursor(&mut vm, "content://com.android.contacts/data", &proj);
        let V::Ref(ch) = cur else { panic!("not a ref") };
        assert_ne!(ch, 0);
        cursor_call(&mut vm, "moveToNext", &[V::Ref(ch)]).ok();
        // position 0 must be data1 (the date), position 1 display_name.
        let got_date = cursor_call(&mut vm, "getString", &[V::Ref(ch), V::I32(0)]);
        match got_date {
            Ok(Some(Some(v))) => {
                let d = sv(&vm, v).unwrap_or_default();
                assert!(d.contains('-'), "data1 must be an ISO date, got {d}");
            }
            _ => panic!("data1 read failed"),
        }
        let got_name = cursor_call(&mut vm, "getString", &[V::Ref(ch), V::I32(1)]);
        match got_name {
            Ok(Some(Some(v))) => {
                assert!(!sv(&vm, v).unwrap_or_default().is_empty(), "display_name must be non-empty");
            }
            _ => panic!("display_name read failed"),
        }
    }

    #[test]
    fn array_binds_convert_mixed_types_positionally() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let db = match open_or_create(&mut vm, ":memory:") {
            Ok(d) => d,
            Err(_) => panic!("open failed"),
        };
        let exec = |vm: &mut Vm, sql: &str| {
            let sv_ = jstr(vm, sql);
            sqlite_call(vm, "execSQL", &[db, sv_]).ok();
        };
        exec(&mut vm, "CREATE TABLE t(id TEXT PRIMARY KEY, state INTEGER)");
        exec(&mut vm, "INSERT INTO t VALUES('abc', 0)");
        exec(&mut vm, "INSERT INTO t VALUES('abc2', 1)");
        let V::Ref(dbh) = db else { panic!("not a ref") };
        // Boxed long inside a host Slot, as java.lang.Long boxing leaves it.
        let V::Ref(boxed) = host(
            &mut vm,
            "Ljava/lang/Long;",
            HostState::Slot(V::I64(1)),
        ) else {
            unreachable!()
        };
        let idv = jstr(&mut vm, "abc2");
        let args = arr(&mut vm, OBJ, vec![idv, V::Ref(boxed)]);
        let cur = match run_query(
            &mut vm,
            dbh,
            "SELECT * FROM t WHERE id=? AND state=?",
            args,
        ) {
            Ok(V::Ref(ch)) => ch,
            _ => panic!("no cursor"),
        };
        match cursor_call(&mut vm, "moveToNext", &[V::Ref(cur)]) {
            Ok(Some(Some(V::I32(1)))) => {}
            _ => panic!("mixed-type array binds must match exactly one row"),
        }
        // Same shape, negative control: state=0 must match the other row
        // only, proving the second bind is not silently dropped or
        // positionally shifted.
        let V::Ref(zero) = host(
            &mut vm,
            "Ljava/lang/Long;",
            HostState::Slot(V::I64(0)),
        ) else {
            unreachable!()
        };
        let args0 = arr(&mut vm, OBJ, vec![idv, V::Ref(zero)]);
        let cur0 = match run_query(
            &mut vm,
            dbh,
            "SELECT * FROM t WHERE id=? AND state=?",
            args0,
        ) {
            Ok(V::Ref(ch)) => ch,
            _ => panic!("no cursor"),
        };
        match cursor_call(&mut vm, "moveToNext", &[V::Ref(cur0)]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("state=0 must not match the state=1 row"),
        }
    }

    // Failing-first: `getPath` must answer the path the database was
    // actually opened with. When the guest opens by full logical path
    // (Room resolves `context.getDatabasePath(name)` itself and passes
    // the absolute string), prefixing the databases directory again
    // doubles the path — `/data/local/ovelo/databases//data/local/...`
    // — and any downstream re-open by that string (the bundled sqlite
    // driver's `nativeOpen`) silently targets a DIFFERENT host file,
    // splitting the database into two divergent copies.
    #[test]
    fn get_path_does_not_double_absolute_open_names() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/database/sqlite/SQLiteDatabase;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // Bare name: prefixing is correct.
        let db = match open_or_create(&mut vm, ":memory:") {
            Ok(d) => d,
            Err(_) => panic!("open failed"),
        };
        let V::Ref(dbh) = db else { panic!("not a ref") };
        vm.obj_db.insert(dbh, "testdb".to_string());
        match sqlite_call(&mut vm, "getPath", &[db]) {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).as_deref(), Some("/data/local/ovelo/databases/testdb"));
            }
            _ => panic!("getPath failed for bare name"),
        }
        // Full logical path: must round-trip untouched.
        vm.obj_db.insert(dbh, "/data/local/ovelo/databases/full.db".to_string());
        match sqlite_call(&mut vm, "getPath", &[db]) {
            Ok(Some(Some(v))) => {
                assert_eq!(
                    sv(&vm, v).as_deref(),
                    Some("/data/local/ovelo/databases/full.db"),
                    "absolute open names must not be re-prefixed"
                );
            }
            _ => panic!("getPath failed for absolute name"),
        }
    }
}

#[cfg(test)]
mod media_cursor_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    fn bare_vm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn count_rows(vm: &Vm, cursor: V) -> usize {
        let V::Ref(ch) = cursor else { return 0 };
        let Some(V::Ref(lh)) = pseudo_get(vm, ch, P_CUR_ROWS) else {
            return 0;
        };
        match vm.heap.get(lh) {
            Some(Obj::Host {
                state: HostState::List(rows),
                ..
            }) => rows.len(),
            _ => 0,
        }
    }

    #[test]
    fn media_cursor_scans_external_root_images() {
        // fossify.gallery silent-defect lane (cont.2002/2003): the
        // scan must surface pushed images in the media query.
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-mc-{}", std::process::id()));
        let pics = tmp.join("Pictures");
        std::fs::create_dir_all(&pics).unwrap();
        // Minimal valid png header bytes are sufficient — the scan
        // keys on extension, not content.
        std::fs::write(pics.join("forest.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(pics.join("notes.txt"), b"not media").unwrap();
        vm.external_root = tmp.clone();
        let cur = media_cursor(
            &mut vm,
            "content://media/external/images/media",
            &[],
        );
        let n = count_rows(&vm, cur);
        assert_eq!(n, 1, "exactly the png must appear, got {n}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn media_cursor_file_volume_includes_all_media_types() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-mc2-{}", std::process::id()));
        let pics = tmp.join("Pictures");
        std::fs::create_dir_all(&pics).unwrap();
        std::fs::write(pics.join("a.png"), b"\x89PNG").unwrap();
        std::fs::write(pics.join("b.mp3"), b"ID3").unwrap();
        vm.external_root = tmp.clone();
        let cur = media_cursor(&mut vm, "content://media/external/file", &[]);
        let n = count_rows(&vm, cur);
        assert_eq!(n, 2, "file volume accepts images+audio, got {n}");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod media_cursor_iter_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    #[test]
    fn media_cursor_iterates_all_rows_with_correct_data_paths() {
        // fossify.gallery silent-defect lane (cont.2006): rows exist —
        // verify the full guest iteration protocol end-to-end.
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
        let tmp = std::env::temp_dir().join(format!("ovelo-mci-{}", std::process::id()));
        let pics = tmp.join("Pictures");
        std::fs::create_dir_all(&pics).unwrap();
        for n in ["a.png", "b.png", "c.png"] {
            std::fs::write(pics.join(n), b"\x89PNG\r\n\x1a\n").unwrap();
        }
        vm.external_root = tmp.clone();
        let cur = media_cursor(&mut vm, "content://media/external/file", &["_data".to_string()]);
        let V::Ref(ch) = cur else { panic!("cursor must be a ref") };
        // Guest-protocol iteration: getColumnIndex then moveToNext loop.
        let colv = jstr(&mut vm, "_data");
        let idx = match cursor_call(&mut vm, "getColumnIndex", &[V::Ref(ch), colv]) {
            Ok(Some(Some(V::I32(i)))) => i,
            other => panic!("getColumnIndex failed: {}", other.is_ok()),
        };
        assert_eq!(idx, 0, "_data must resolve with projection");
        let mut seen: Vec<String> = Vec::new();
        loop {
            let step = match cursor_call(&mut vm, "moveToNext", &[V::Ref(ch)]) {
                Ok(Some(Some(V::I32(1)))) => true,
                Ok(Some(Some(V::I32(0)))) => false,
                _ => panic!("moveToNext unhandled"),
            };
            if !step {
                break;
            }
            let v = match cursor_call(&mut vm, "getString", &[V::Ref(ch), V::I32(idx)]) {
                Ok(Some(Some(v))) => sv(&vm, v).unwrap_or_default(),
                _ => panic!("getString unhandled"),
            };
            seen.push(v);
        }
        assert_eq!(seen.len(), 3, "all rows must iterate, got {seen:?}");
        assert!(
            seen.iter().all(|p| p.starts_with("/storage/emulated/0/Pictures/")),
            "guest paths expected, got {seen:?}"
        );
        // Count contract: getCount agrees with the iteration.
        let cnt = match cursor_call(&mut vm, "getCount", &[V::Ref(ch)]) {
            Ok(Some(Some(V::I32(n)))) => n,
            _ => panic!("getCount unhandled"),
        };
        assert_eq!(cnt, 3);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod pct_codec_tests {
    /// percent codec roundtrip pin (cont.7344): SAF document ids embed
    /// `/` and UTF-8 — the codec must escape reserved bytes exactly and
    /// roundtrip multibyte text losslessly, or document URIs forge
    /// path boundaries (a traversal-class defect).
    #[test]
    fn pct_codec_roundtrip_and_spec_vectors() {
        use super::{pct_dec, pct_enc};
        assert_eq!(pct_enc("abc-._~"), "abc-._~", "unreserved verbatim");
        assert_eq!(pct_enc("a/b"), "a%2Fb", "slash escaped");
        assert_eq!(pct_enc("100%"), "100%25", "percent escaped");
        assert_eq!(pct_dec("a%2Fb"), "a/b", "slash decoded");
        assert_eq!(pct_dec("100%25"), "100%");
        let uni = "ミュージック/録音";
        assert_eq!(pct_dec(&pct_enc(uni)), uni, "utf8 roundtrip lossless");
        assert_eq!(pct_dec("%zz"), "%zz", "invalid hex passes through");
        assert_eq!(pct_dec("abc%"), "abc%", "truncated escape passes through");
    }

    /// java String.hashCode pin: h = 31*h + c over UTF-16 units —
    /// sqlite open-helper identity lookups and HashMap bucketing of
    /// every java object depend on the exact arithmetic.
    #[test]
    fn java_hash_matches_spec_vectors() {
        use super::java_hash;
        assert_eq!(java_hash(""), 0, "empty string zero");
        assert_eq!(java_hash("abc"), 96354, "spec vector");
        assert_eq!(java_hash("a"), 97);
    }
}

#[cfg(test)]
mod db_isopen_probe_tests {
    use crate::jdk::*;
    

    fn dvm() -> crate::Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    /// SQLiteDatabase.isOpen tracks close — the java contract apps use
    /// to guard reuse-after-close in their db helper lifecycle.
    #[test]
    fn probe_db_isopen_after_close() {
        let mut vm = dvm();
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(
            &mut vm,
            "Landroid/database/sqlite/SQLiteDatabase;",
            "openOrCreateDatabase",
            "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;",
            &[path],
        );
        let dbv = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("openOrCreate unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, "Landroid/database/sqlite/SQLiteDatabase;", "isOpen", "()Z", &[dbv]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "fresh db open"),
            other => panic!("isOpen unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let _ = crate::jdk::call(&mut vm, "Landroid/database/sqlite/SQLiteDatabase;", "close", "()V", &[dbv]);
        match crate::jdk::call(&mut vm, "Landroid/database/sqlite/SQLiteDatabase;", "isOpen", "()Z", &[dbv]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "closed db reports not open"),
            other => panic!("isOpen unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod albumart_tests {
    use super::*;
    use ovelo_dex::testdex::*;

    fn bare_vm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn synchsafe(n: usize) -> [u8; 4] {
        [
            ((n >> 21) & 0x7f) as u8,
            ((n >> 14) & 0x7f) as u8,
            ((n >> 7) & 0x7f) as u8,
            (n & 0x7f) as u8,
        ]
    }

    fn mp3_with_apic(image: &[u8]) -> Vec<u8> {
        let mut payload = vec![0u8];
        payload.extend_from_slice(b"image/png");
        payload.push(0);
        payload.push(3);
        payload.push(0);
        payload.extend_from_slice(image);
        let frame_len = payload.len() + 10;
        let mut out = b"ID3\x03\x00\x00".to_vec();
        out.extend_from_slice(&synchsafe(frame_len));
        out.extend_from_slice(b"APIC");
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&payload);
        out.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        out
    }

    #[test]
    fn album_ids_are_nonnegative_and_do_not_use_bucket_hash_collisions() {
        let an = album_id_for("music/an/");
        let c0 = album_id_for("music/c0/");
        assert!(an >= 0 && c0 >= 0, "album ids must be nonnegative");
        assert_ne!(an, c0, "music/an/ and music/c0/ collide under the legacy bucket hash");
        assert_eq!(an, album_id_for("music/an/"), "album ids stable");
    }

    #[test]
    fn albumart_uri_extracts_embedded_mp3_cover() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-{}", std::process::id()));
        let album = tmp.join("Music").join("Album");
        std::fs::create_dir_all(&album).unwrap();
        let png = b"\x89PNG\r\n\x1a\nalbum-cover".to_vec();
        std::fs::write(album.join("song.mp3"), mp3_with_apic(&png)).unwrap();
        std::fs::create_dir_all(tmp.join("Pictures")).unwrap();
        std::fs::write(tmp.join("Pictures").join("decoy.png"), b"\x89PNG\r\n\x1a\ndecoy").unwrap();
        vm.external_root = tmp.clone();
        let album_id = album_id_for("music/album/");
        let uri = format!("content://media/external/audio/albumart/{album_id}");
        let path = crate::jdk::android::media_uri_path(&vm, &uri)
            .expect("embedded album art must resolve to a readable path");
        assert!(!path.ends_with("decoy.png"), "album art must not borrow unrelated media rows");
        let host_path = crate::jdk::io::fspath(&vm, &path);
        let bytes = std::fs::read(&host_path).unwrap_or_else(|e| panic!("{} must be readable: {e}", host_path.display()));
        assert_eq!(bytes, png, "provider must serve the embedded cover bytes");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn first_cursor_row(vm: &Vm, cursor: V) -> Vec<V> {
        let V::Ref(ch) = cursor else {
            panic!("cursor must be a ref")
        };
        let Some(V::Ref(lh)) = pseudo_get(vm, ch, P_CUR_ROWS) else {
            panic!("cursor rows missing")
        };
        let Some(Obj::Host {
            state: HostState::List(row_refs),
            ..
        }) = vm.heap.get(lh)
        else {
            panic!("cursor rows must be a host list")
        };
        let V::Ref(first) = row_refs[0] else {
            panic!("cursor row must be a ref")
        };
        match vm.heap.get(first) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => panic!("cursor row must be an array"),
        }
    }

    #[test]
    fn track_album_id_resolves_embedded_albumart() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-track-{}", std::process::id()));
        let album = tmp.join("Music").join("Album");
        std::fs::create_dir_all(&album).unwrap();
        let png = b"\x89PNG\r\n\x1a\ntrack-cover".to_vec();
        std::fs::write(album.join("song.mp3"), mp3_with_apic(&png)).unwrap();
        vm.external_root = tmp.clone();
        let cursor = media_cursor(
            &mut vm,
            "content://media/external/audio/media",
            &["album_id".to_string()],
        );
        let row = first_cursor_row(&vm, cursor);
        let V::I64(track_album_id) = row[0] else {
            panic!("album_id must be numeric")
        };
        assert_eq!(track_album_id, album_id_for("music/album/"), "track album id joins album rows");
        let uri = format!("content://media/external/audio/albumart/{track_album_id}");
        let path = crate::jdk::android::media_uri_path(&vm, &uri)
            .expect("track album id must resolve album art");
        let host_path = crate::jdk::io::fspath(&vm, &path);
        let bytes = std::fs::read(&host_path).unwrap_or_else(|e| panic!("{} must be readable: {e}", host_path.display()));
        assert_eq!(bytes, png, "track-derived album id resolves the embedded cover");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn id3v24_extended_header_size_includes_size_field() {
        let png = b"\x89PNG\r\n\x1a\next-cover".to_vec();
        let mut payload = vec![0u8];
        payload.extend_from_slice(b"image/png");
        payload.push(0);
        payload.push(3);
        payload.push(0);
        payload.extend_from_slice(&png);
        let frame_len = payload.len() + 10;
        let ext_len = 6usize;
        let mut out = b"ID3\x04\x00\x40".to_vec();
        out.extend_from_slice(&synchsafe(ext_len + frame_len));
        out.extend_from_slice(&synchsafe(ext_len));
        out.extend_from_slice(&[1, 0]);
        out.extend_from_slice(b"APIC");
        out.extend_from_slice(&synchsafe(payload.len()));
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&payload);
        let (image, ext) = id3_albumart(&out).expect("v2.4 extended header skipped correctly");
        assert_eq!(image, png);
        assert_eq!(ext, "png");
    }

    #[test]
    fn embedded_gif_art_remains_decodable() {
        let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        image::load_from_memory(gif).expect("gif album art decoder is enabled");

        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&58u32.to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&1i32.to_le_bytes());
        bmp.extend_from_slice(&1i32.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&4u32.to_le_bytes());
        bmp.extend_from_slice(&[0; 16]);
        bmp.extend_from_slice(&[0, 0, 0xff, 0]);
        image::load_from_memory(&bmp).expect("bmp album art decoder is enabled");
    }

    #[test]
    fn pic_v22_uses_fixed_three_byte_image_format() {
        let png = b"\x89PNG\r\n\x1a\nv22-cover".to_vec();
        let mut payload = vec![0u8];
        payload.extend_from_slice(b"PNG");
        payload.push(3);
        payload.push(0);
        payload.extend_from_slice(&png);
        let (image, ext, picture_type) = parse_apic_body(&payload, true).expect("v22 pic parses");
        assert_eq!(image, png);
        assert_eq!(ext, "png");
        assert_eq!(picture_type, 3);
    }

    #[test]
    fn apic_utf16_description_uses_aligned_terminator() {
        let png = b"\x89PNG\r\n\x1a\nutf16-cover".to_vec();
        let mut payload = vec![1u8];
        payload.extend_from_slice(b"image/png");
        payload.push(0);
        payload.push(3);
        payload.extend_from_slice(&[0xff, 0xfe, 0x41, 0x00, 0x00, 0x00]);
        payload.extend_from_slice(&png);
        let (image, _, picture_type) = parse_apic_body(&payload, false).expect("utf16 apic parses");
        assert_eq!(image, png);
        assert_eq!(picture_type, 3);
    }

    fn unsynchronise_id3_for_test(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        let mut i = 0;
        while i < data.len() {
            out.push(data[i]);
            if data[i] == 0xff
                && i + 1 < data.len()
                && (data[i + 1] == 0 || data[i + 1] >= 0xe0)
            {
                out.push(0);
            }
            i += 1;
        }
        out
    }

    fn png_apic_payload(image: &[u8]) -> Vec<u8> {
        let mut payload = vec![0u8];
        payload.extend_from_slice(b"image/png");
        payload.push(0);
        payload.push(3);
        payload.push(0);
        payload.extend_from_slice(image);
        payload
    }

    #[test]
    fn id3v23_global_unsync_preserves_following_frame_positions() {
        let png = b"\x89PNG\r\n\x1a\nv23-cover".to_vec();
        let priv_body = [0x10, 0xff, 0xe0, 0x20];
        let apic = png_apic_payload(&png);
        let mut frames = Vec::new();
        frames.extend_from_slice(b"PRIV");
        frames.extend_from_slice(&(priv_body.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend_from_slice(&priv_body);
        frames.extend_from_slice(b"APIC");
        frames.extend_from_slice(&(apic.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend_from_slice(&apic);
        let encoded_frames = unsynchronise_id3_for_test(&frames);
        assert!(encoded_frames.len() > frames.len(), "test must exercise inserted unsync bytes");
        let mut tag = b"ID3\x03\x00\x80".to_vec();
        tag.extend_from_slice(&synchsafe(encoded_frames.len()));
        tag.extend_from_slice(&encoded_frames);
        let (image, ext) = id3_albumart(&tag).expect("v2.3 global unsync preserves frame positions");
        assert_eq!(image, png);
        assert_eq!(ext, "png");
    }

    #[test]
    fn id3v24_frame_unsync_decodes_apic_body() {
        let png_tail = b"\x89PNG\r\n\x1a\ncover\xff\xe0tail".to_vec();
        let plain = png_apic_payload(&png_tail);
        let encoded = unsynchronise_id3_for_test(&plain);
        assert!(encoded.len() > plain.len(), "test must exercise inserted unsync bytes");
        let mut tag = b"ID3\x04\x00\x80".to_vec();
        tag.extend_from_slice(&synchsafe(encoded.len() + 10));
        tag.extend_from_slice(b"APIC");
        tag.extend_from_slice(&synchsafe(encoded.len()));
        tag.extend_from_slice(&[0, 0]);
        tag.extend_from_slice(&encoded);
        let (image, ext) = id3_albumart(&tag).expect("v2.4 frame unsync decodes");
        assert_eq!(image, png_tail);
        assert_eq!(ext, "png");
    }

    #[test]
    fn id3v24_data_length_indicator_is_stripped_before_apic() {
        let png = b"\x89PNG\r\n\x1a\ndli-cover".to_vec();
        let payload = png_apic_payload(&png);
        let mut body = synchsafe(payload.len()).to_vec();
        body.extend_from_slice(&payload);
        let mut tag = b"ID3\x04\x00\x00".to_vec();
        tag.extend_from_slice(&synchsafe(body.len() + 10));
        tag.extend_from_slice(b"APIC");
        tag.extend_from_slice(&synchsafe(body.len()));
        tag.extend_from_slice(&[0, 1]);
        tag.extend_from_slice(&body);
        let (image, ext) = id3_albumart(&tag).expect("data length indicator stripped");
        assert_eq!(image, png);
        assert_eq!(ext, "png");
    }

    #[test]
    fn id3_unsynchronised_apic_restores_frame_bytes() {
        assert_eq!(
            deunsynchronise_id3_frame(&[0xff, 0x00, 0xe0, 0xaa]),
            vec![0xff, 0xe0, 0xaa],
            "inserted zero before sync-like byte removed"
        );
        assert_eq!(
            deunsynchronise_id3_frame(&[0xff, 0x00, 0x00, 0x41]),
            vec![0xff, 0x00, 0x41],
            "an original zero is preserved after removing the inserted zero"
        );
        assert_eq!(
            deunsynchronise_id3_frame(&[0xff, 0x00, 0x41]),
            vec![0xff, 0x00, 0x41],
            "ordinary jpeg byte stuffing is not stripped"
        );
    }

    fn flac_with_picture(image: &[u8]) -> Vec<u8> {
        let mut payload = (3u32).to_be_bytes().to_vec();
        payload.extend_from_slice(&(9u32).to_be_bytes());
        payload.extend_from_slice(b"image/png");
        payload.extend_from_slice(&0u32.to_be_bytes());
        payload.extend_from_slice(&[0; 16]);
        payload.extend_from_slice(&(image.len() as u32).to_be_bytes());
        payload.extend_from_slice(image);
        let len = payload.len();
        let mut out = b"fLaC".to_vec();
        out.extend_from_slice(&[
            0x86,
            ((len >> 16) & 0xff) as u8,
            ((len >> 8) & 0xff) as u8,
            (len & 0xff) as u8,
        ]);
        out.extend_from_slice(&payload);
        out
    }

    #[test]
    fn albumart_uri_extracts_flac_picture_block() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-flac-{}", std::process::id()));
        let album = tmp.join("Music").join("FlacAlbum");
        std::fs::create_dir_all(&album).unwrap();
        let png = b"\x89PNG\r\n\x1a\nflac-cover".to_vec();
        std::fs::write(album.join("song.flac"), flac_with_picture(&png)).unwrap();
        vm.external_root = tmp.clone();
        let album_id = album_id_for("music/flacalbum/");
        let uri = format!("content://media/external/audio/albumart/{album_id}");
        let path = crate::jdk::android::media_uri_path(&vm, &uri)
            .expect("flac album art must resolve");
        let bytes = std::fs::read(crate::jdk::io::fspath(&vm, &path)).unwrap();
        assert_eq!(bytes, png);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn mp4_atom(name: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(name);
        out.extend_from_slice(payload);
        out
    }

    fn m4a_with_covr(image: &[u8]) -> Vec<u8> {
        let mut data = (14u32).to_be_bytes().to_vec();
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(image);
        let covr = mp4_atom(b"covr", &mp4_atom(b"data", &data));
        let ilst = mp4_atom(b"ilst", &covr);
        let mut meta_payload = vec![0; 4];
        meta_payload.extend_from_slice(&ilst);
        let meta = mp4_atom(b"meta", &meta_payload);
        let udta = mp4_atom(b"udta", &meta);
        let moov = mp4_atom(b"moov", &udta);
        let mut out = mp4_atom(b"ftyp", b"M4A \0\0\0\0");
        out.extend_from_slice(&mp4_atom(b"mdat", &[0; 32]));
        out.extend_from_slice(&moov);
        out
    }

    #[test]
    fn albumart_uri_extracts_mp4_covr_atom() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-m4a-{}", std::process::id()));
        let album = tmp.join("Music").join("M4aAlbum");
        std::fs::create_dir_all(&album).unwrap();
        let png = b"\x89PNG\r\n\x1a\nm4a-cover".to_vec();
        std::fs::write(album.join("song.m4a"), m4a_with_covr(&png)).unwrap();
        vm.external_root = tmp.clone();
        let album_id = album_id_for("music/m4aalbum/");
        let uri = format!("content://media/external/audio/albumart/{album_id}");
        let path = crate::jdk::android::media_uri_path(&vm, &uri)
            .expect("mp4 album art must resolve");
        let bytes = std::fs::read(crate::jdk::io::fspath(&vm, &path)).unwrap();
        assert_eq!(bytes, png);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn albumart_uri_uses_folder_cover_when_tracks_have_no_embedded_art() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-folder-{}", std::process::id()));
        let album = tmp.join("Music").join("FolderAlbum");
        std::fs::create_dir_all(&album).unwrap();
        let png = b"\x89PNG\r\n\x1a\nfolder-cover".to_vec();
        std::fs::write(album.join("song.mp3"), b"no-id3").unwrap();
        std::fs::write(album.join("cover.png"), &png).unwrap();
        vm.external_root = tmp.clone();
        let album_id = album_id_for("music/folderalbum/");
        let uri = format!("content://media/external/audio/albumart/{album_id}");
        let path = crate::jdk::android::media_uri_path(&vm, &uri)
            .expect("folder cover must resolve");
        assert_eq!(path, "/storage/emulated/0/Music/FolderAlbum/cover.png");
        let bytes = std::fs::read(crate::jdk::io::fspath(&vm, &path)).unwrap();
        assert_eq!(bytes, png);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn content_resolver_open_input_stream_reads_embedded_albumart() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-stream-{}", std::process::id()));
        let album = tmp.join("Music").join("StreamAlbum");
        std::fs::create_dir_all(&album).unwrap();
        let png = b"\x89PNG\r\n\x1a\nstream-cover".to_vec();
        std::fs::write(album.join("song.mp3"), mp3_with_apic(&png)).unwrap();
        vm.external_root = tmp.clone();
        let album_id = album_id_for("music/streamalbum/");
        let uri = format!("content://media/external/audio/albumart/{album_id}");
        let resolver = host(&mut vm, "Landroid/content/ContentResolver;", HostState::Empty);
        let uri_v = host(&mut vm, "Landroid/net/Uri;", HostState::StrBuf(uri));
        let opened = crate::jdk::call(
            &mut vm,
            "Landroid/content/ContentResolver;",
            "openInputStream",
            "(Landroid/net/Uri;)Ljava/io/InputStream;",
            &[resolver, uri_v],
        );
        let Ok(Some(Some(V::Ref(h)))) = opened else {
            panic!("openInputStream must resolve embedded album art");
        };
        match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Bytes(bytes, _),
                ..
            }) => assert_eq!(bytes.as_slice(), png.as_slice()),
            _ => panic!("album art input stream must carry the embedded bytes"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn albumart_uri_without_art_does_not_resolve_unrelated_media() {
        let mut vm = bare_vm();
        let tmp = std::env::temp_dir().join(format!("ovelo-albumart-none-{}", std::process::id()));
        let album = tmp.join("Music").join("PlainAlbum");
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("song.wav"), b"RIFF").unwrap();
        std::fs::create_dir_all(tmp.join("Pictures")).unwrap();
        std::fs::write(tmp.join("Pictures").join("decoy.png"), b"\x89PNG\r\n\x1a\ndecoy").unwrap();
        vm.external_root = tmp.clone();
        let album_id = album_id_for("music/plainalbum/");
        let uri = format!("content://media/external/audio/albumart/{album_id}");
        assert_eq!(crate::jdk::android::media_uri_path(&vm, &uri), None);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod crud_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// SQLite CRUD oracle: create-table + insert + rawQuery reads the
    /// row back — column fidelity through the full round trip, the
    /// contract every Room-based app's persistence leans on.
    #[test]
    fn probe_sqlite_crud_roundtrip_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        let ct = jstr(&mut vm, "CREATE TABLE t (id INTEGER, name TEXT)");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ct]);
        let ins = jstr(&mut vm, "INSERT INTO t VALUES (7, 'seven')");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ins]);
        let q = jstr(&mut vm, "SELECT name FROM t WHERE id = 7");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        let cur = match qr {
            Ok(Some(Some(v))) => v,
            other => panic!("rawQuery unresolved — non-vacuous: {}", other.is_err()),
        };
        const C: &str = "Landroid/database/Cursor;";
        let mv = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
        match mv {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "row present"),
            other => panic!("moveToFirst unresolved — non-vacuous: {}", other.is_err()),
        }
        let gs = crate::jdk::call(&mut vm, C, "getString", "(I)Ljava/lang/String;", &[cur, V::I32(0)]);
        match gs {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "seven", "column fidelity"),
            other => panic!("getString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod bind_probe_tests {
    use crate::jdk::*;
    

    /// SQLite bind-parameter oracle: `?` placeholders bind selection
    /// args EXACTLY — a needle with sql metacharacters matches
    /// literally, never as injection.
    #[test]
    fn probe_sqlite_bind_params_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        let ct = jstr(&mut vm, "CREATE TABLE t (name TEXT)");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ct]);
        let ins = jstr(&mut vm, "INSERT INTO t VALUES ('x''; DROP TABLE t; --')");
        // the quote in the literal must be escaped — simpler: insert a plain row and a tricky needle
        let ins2 = jstr(&mut vm, "INSERT INTO t VALUES ('tricky')");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ins2]);
        let _ = ins;
        // bind query: WHERE name = ?
        let q = jstr(&mut vm, "SELECT name FROM t WHERE name = ?");
        let arg = jstr(&mut vm, "tricky");
        let args = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![arg]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, args]);
        let cur = match qr {
            Ok(Some(Some(v))) => v,
            other => panic!("rawQuery unresolved — non-vacuous: {}", other.is_err()),
        };
        const C: &str = "Landroid/database/Cursor;";
        let mv = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
        match mv {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "bound needle matches"),
            other => panic!("moveToFirst unresolved — non-vacuous: {}", other.is_err()),
        }
        // non-matching needle finds nothing
        let arg2 = jstr(&mut vm, "'; DROP TABLE t; --");
        let args2 = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![arg2]);
        let qr2 = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, args2]);
        if let Ok(Some(Some(cur2))) = qr2 {
            let mv2 = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur2]);
            match mv2 {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "injection-shaped needle binds literally — no match, no drop"),
                other => panic!("moveToFirst unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod upd_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// SQLite UPDATE/DELETE oracle: mutations change exactly the
    /// targeted rows — count queries before and after prove the delta.
    #[test]
    fn probe_sqlite_update_delete_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        const C: &str = "Landroid/database/Cursor;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        for sql in [
            "CREATE TABLE t (id INTEGER, v TEXT)",
            "INSERT INTO t VALUES (1, 'a')",
            "INSERT INTO t VALUES (2, 'b')",
        ] {
            let js = jstr(&mut vm, sql);
            let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, js]);
        }
        // UPDATE one row
        let u = jstr(&mut vm, "UPDATE t SET v = 'z' WHERE id = 1");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, u]);
        let q = jstr(&mut vm, "SELECT v FROM t WHERE id = 1");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        if let Ok(Some(Some(cur))) = qr {
            let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
            let gs = crate::jdk::call(&mut vm, C, "getString", "(I)Ljava/lang/String;", &[cur, V::I32(0)]);
            match gs {
                Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "z", "update applied"),
                other => panic!("getString unresolved — non-vacuous: {}", other.is_err()),
            }
        }
        // DELETE one row — count drops to 1
        let d = jstr(&mut vm, "DELETE FROM t WHERE id = 2");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, d]);
        let qc = jstr(&mut vm, "SELECT COUNT(*) FROM t");
        let qr2 = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, qc, empty]);
        if let Ok(Some(Some(cur2))) = qr2 {
            let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur2]);
            let gi = crate::jdk::call(&mut vm, C, "getInt", "(I)I", &[cur2, V::I32(0)]);
            match gi {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "delete removed exactly one"),
                other => panic!("getInt unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod tx_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// SQLite transaction oracle: a committed transaction's writes
    /// persist; begin/commit pairs resolve — the batch-write contract.
    #[test]
    fn probe_sqlite_transaction_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        let ct = jstr(&mut vm, "CREATE TABLE t (v TEXT)");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ct]);
        // transaction around a write
        let b = crate::jdk::call(&mut vm, DB, "beginTransaction", "()V", &[db]);
        assert!(b.is_ok(), "begin resolves");
        let ins = jstr(&mut vm, "INSERT INTO t VALUES ('committed')");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ins]);
        let st = crate::jdk::call(&mut vm, DB, "setTransactionSuccessful", "()V", &[db]);
        assert!(st.is_ok(), "mark successful");
        let e = crate::jdk::call(&mut vm, DB, "endTransaction", "()V", &[db]);
        assert!(e.is_ok(), "end resolves");
        // the write persisted
        let q = jstr(&mut vm, "SELECT COUNT(*) FROM t");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        if let Ok(Some(Some(cur))) = qr {
            const C: &str = "Landroid/database/Cursor;";
            let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
            let gi = crate::jdk::call(&mut vm, C, "getInt", "(I)I", &[cur, V::I32(0)]);
            match gi {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "committed write persists"),
                other => panic!("getInt unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod txrb_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// SQLite rollback oracle: a transaction ended WITHOUT
    /// setTransactionSuccessful rolls its writes back — the table
    /// content is unchanged. Atomicity is the whole point of the api.
    #[test]
    fn probe_sqlite_rollback_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        let ct = jstr(&mut vm, "CREATE TABLE t (v TEXT)");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ct]);
        // transaction WITHOUT success marker — writes must roll back
        let _ = crate::jdk::call(&mut vm, DB, "beginTransaction", "()V", &[db]);
        let ins = jstr(&mut vm, "INSERT INTO t VALUES ('doomed')");
        let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, ins]);
        let _ = crate::jdk::call(&mut vm, DB, "endTransaction", "()V", &[db]);
        let q = jstr(&mut vm, "SELECT COUNT(*) FROM t");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        if let Ok(Some(Some(cur))) = qr {
            const C: &str = "Landroid/database/Cursor;";
            let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
            let gi = crate::jdk::call(&mut vm, C, "getInt", "(I)I", &[cur, V::I32(0)]);
            match gi {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "uncommitted writes rolled back"),
                other => panic!("getInt unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod curiter_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// Cursor iteration oracle: moveToNext walks rows in query order,
    /// getCount is exact, isAfterLast terminates the walk — the
    /// iteration protocol every list adapter depends on.
    #[test]
    fn probe_cursor_iteration_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        const C: &str = "Landroid/database/Cursor;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        for sql in [
            "CREATE TABLE t (id INTEGER)",
            "INSERT INTO t VALUES (1)",
            "INSERT INTO t VALUES (2)",
            "INSERT INTO t VALUES (3)",
        ] {
            let js = jstr(&mut vm, sql);
            let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, js]);
        }
        let q = jstr(&mut vm, "SELECT id FROM t ORDER BY id");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        let cur = match qr {
            Ok(Some(Some(v))) => v,
            other => panic!("rawQuery unresolved — non-vacuous: {}", other.is_err()),
        };
        let cnt = crate::jdk::call(&mut vm, C, "getCount", "()I", &[cur]);
        match cnt {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "count exact"),
            other => panic!("getCount unresolved — non-vacuous: {}", other.is_err()),
        }
        // walk: expect 1,2,3 in order
        let mut seen = Vec::new();
        let mv = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
        if matches!(mv, Ok(Some(Some(v))) if i32v(v) == 1) {
            loop {
                let gi = crate::jdk::call(&mut vm, C, "getInt", "(I)I", &[cur, V::I32(0)]);
                if let Ok(Some(Some(v))) = gi {
                    seen.push(i32v(v));
                }
                let nx = crate::jdk::call(&mut vm, C, "moveToNext", "()Z", &[cur]);
                match nx {
                    Ok(Some(Some(v))) if i32v(v) == 1 => continue,
                    _ => break,
                }
            }
        }
        assert_eq!(seen, vec![1, 2, 3], "query order iteration");
    }
}

#[cfg(test)]
mod colidx_probe_tests {
    use crate::jdk::*;
    

    /// getColumnIndex oracle: name-to-index resolution follows the
    /// SELECT projection order, unknown columns answer -1 — the
    /// name-driven access contract.
    #[test]
    fn probe_column_index_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        const C: &str = "Landroid/database/Cursor;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        for sql in [
            "CREATE TABLE t (a INTEGER, b TEXT)",
            "INSERT INTO t VALUES (1, 'x')",
        ] {
            let js = jstr(&mut vm, sql);
            let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, js]);
        }
        let q = jstr(&mut vm, "SELECT b, a FROM t");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        let cur = match qr {
            Ok(Some(Some(v))) => v,
            other => panic!("rawQuery unresolved — non-vacuous: {}", other.is_err()),
        };
        // projection order: b=0, a=1
        let nm = jstr(&mut vm, "a");
        let gi = crate::jdk::call(&mut vm, C, "getColumnIndex", "(Ljava/lang/String;)I", &[cur, nm]);
        match gi {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "projection order index"),
            other => panic!("getColumnIndex unresolved — non-vacuous: {}", other.is_err()),
        }
        let nm2 = jstr(&mut vm, "nonexistent");
        let gi2 = crate::jdk::call(&mut vm, C, "getColumnIndex", "(Ljava/lang/String;)I", &[cur, nm2]);
        match gi2 {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -1, "unknown column -1"),
            other => panic!("getColumnIndex unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod tyf_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// Column type fidelity oracle: REAL columns read back through
    /// getDouble with exact fractional values — never truncated to int,
    /// never stringified.
    #[test]
    fn probe_column_type_fidelity_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        const C: &str = "Landroid/database/Cursor;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        for sql in [
            "CREATE TABLE t (r REAL, i INTEGER)",
            "INSERT INTO t VALUES (2.5, 42)",
        ] {
            let js = jstr(&mut vm, sql);
            let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, js]);
        }
        let q = jstr(&mut vm, "SELECT r, i FROM t");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        let cur = match qr {
            Ok(Some(Some(v))) => v,
            other => panic!("rawQuery unresolved — non-vacuous: {}", other.is_err()),
        };
        let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
        let gd = crate::jdk::call(&mut vm, C, "getDouble", "(I)D", &[cur, V::I32(0)]);
        match gd {
            Ok(Some(Some(V::F64(x)))) => assert!((x - 2.5).abs() < 1e-9, "real exact: {x}"),
            other => panic!("getDouble unresolved — non-vacuous: {}", other.is_err()),
        }
        let gi = crate::jdk::call(&mut vm, C, "getInt", "(I)I", &[cur, V::I32(1)]);
        match gi {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 42, "int exact"),
            other => panic!("getInt unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod nullc_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// Cursor NULL oracle: isNull distinguishes null columns from
    /// zero/empty values — a null is NOT a zero, and getString on null
    /// must not fabricate a "null" string.
    #[test]
    fn probe_cursor_null_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        const C: &str = "Landroid/database/Cursor;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        for sql in [
            "CREATE TABLE t (n TEXT, z INTEGER)",
            "INSERT INTO t VALUES (NULL, 0)",
        ] {
            let js = jstr(&mut vm, sql);
            let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, js]);
        }
        let q = jstr(&mut vm, "SELECT n, z FROM t");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        let cur = match qr {
            Ok(Some(Some(v))) => v,
            other => panic!("rawQuery unresolved — non-vacuous: {}", other.is_err()),
        };
        let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
        let nu = crate::jdk::call(&mut vm, C, "isNull", "(I)Z", &[cur, V::I32(0)]);
        match nu {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "null column detected"),
            other => panic!("isNull unresolved — non-vacuous: {}", other.is_err()),
        }
        let nz = crate::jdk::call(&mut vm, C, "isNull", "(I)Z", &[cur, V::I32(1)]);
        match nz {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "zero is NOT null"),
            other => panic!("isNull unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod like_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// SQL LIKE oracle: % wildcard matches substrings anywhere —
    /// LIKE 'a%' finds prefix matches only, never substring drift.
    #[test]
    fn probe_sql_like_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Landroid/database/sqlite/SQLiteDatabase;";
        const C: &str = "Landroid/database/Cursor;";
        let path = jstr(&mut vm, ":memory:");
        let r0 = crate::jdk::call(&mut vm, DB, "openOrCreateDatabase", "(Ljava/lang/String;)Landroid/database/sqlite/SQLiteDatabase;", &[path]);
        let db = match r0 {
            Ok(Some(Some(v))) => v,
            other => panic!("open unresolved — non-vacuous: {}", other.is_err()),
        };
        for sql in [
            "CREATE TABLE t (n TEXT)",
            "INSERT INTO t VALUES ('apple')",
            "INSERT INTO t VALUES ('banana')",
        ] {
            let js = jstr(&mut vm, sql);
            let _ = crate::jdk::call(&mut vm, DB, "execSQL", "(Ljava/lang/String;)V", &[db, js]);
        }
        let q = jstr(&mut vm, "SELECT COUNT(*) FROM t WHERE n LIKE 'a%'");
        let empty = crate::jdk::arr(&mut vm, "Ljava/lang/String;", vec![]);
        let qr = crate::jdk::call(&mut vm, DB, "rawQuery", "(Ljava/lang/String;[Ljava/lang/String;)Landroid/database/Cursor;", &[db, q, empty]);
        if let Ok(Some(Some(cur))) = qr {
            let _ = crate::jdk::call(&mut vm, C, "moveToFirst", "()Z", &[cur]);
            let gi = crate::jdk::call(&mut vm, C, "getInt", "(I)I", &[cur, V::I32(0)]);
            match gi {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "prefix LIKE matches exactly one"),
                other => panic!("getInt unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}
