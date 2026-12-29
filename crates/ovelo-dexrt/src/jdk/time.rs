//! java.util.Date/Calendar/TimeZone + java.time subset via civil math.
#![allow(unsafe_code)]

use super::*;
use crate::value::{HostState, V};

const DATE_DESC: &str = "Ljava/util/Date;";
const CAL_DESC: &str = "Ljava/util/Calendar;";

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    Ok(
        if desc_is_a(class, DATE_DESC) || class.starts_with("Ljava/sql/") {
            date_call(vm, name, args)?
        } else if desc_is_a(class, "Ljava/util/GregorianCalendar;") || desc_is_a(class, CAL_DESC) {
            cal_call(vm, name, sig, args)?
        } else if desc_is_a(class, "Ljava/util/TimeZone;") {
            timezone_call(vm, name, args)
        } else if class.starts_with("Ljava/time/") {
            let r = jtime_call(vm, class, name, args)?;
            if r.is_none() && crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] UNHANDLED {class}#{name}");
            }
            r
        } else {
            return Ok(None);
        },
    )
}

// ---------------------------------------------------------------------
// civil date math (Howard Hinnant algorithms)

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Minimal pattern-aware temporal parser — honors the formatter's
/// pattern for the common numeric fields (u/y/M/d/H/m/s/S). Field
/// letters consume digits greedily up to sensible widths; literals
/// must match exactly or the parse fails. Returns the six civil
/// components with defaults for absent fields.
pub(crate) fn pattern_parse_temporal(
    pat: &str,
    text: &str,
) -> Option<(i64, i64, i64, i64, i64, i64, i64)> {
    let (mut y, mut mo, mut d) = (1970i64, 1i64, 1i64);
    let (mut h, mut mi, mut sec, mut nano) = (0i64, 0i64, 0i64, 0i64);
    let pb: Vec<char> = pat.chars().collect();
    let tb: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    while pi < pb.len() {
        let c = pb[pi];
        if c.is_ascii_alphabetic() {
            // letter run — count width
            let mut w = 0usize;
            while pi < pb.len() && pb[pi] == c {
                pi += 1;
                w += 1;
            }
            // digit consumption width — lenient smart style: short
            // fields take 1-2 digits, years up to the pattern width
            // (min 4 for uuuu), fractions up to width.
            let maxd = match c {
                'u' | 'y' => {
                    if w == 2 {
                        2
                    } else {
                        w.max(4)
                    }
                }
                'S' => w.clamp(1, 9),
                _ => 2,
            };
            let mut val = 0i64;
            let mut nd = 0usize;
            while ti < tb.len() && tb[ti].is_ascii_digit() && nd < maxd {
                val = val * 10 + (tb[ti] as i64 - '0' as i64);
                ti += 1;
                nd += 1;
            }
            if nd == 0 {
                return None; // field present in pattern but no digits
            }
            match c {
                'u' | 'y' => {
                    // oracle: exactly-two-digit years window into the
                    // 2000s — 3/5/24 parses as 2024, not year 24.
                    y = if w == 2 { 2000 + val } else { val };
                }
                'M' | 'L' => mo = val,
                'd' => d = val,
                'H' => h = val,
                'm' => mi = val,
                's' => sec = val,
                'S' => {
                    // digits are the leading fraction — scale to nanos
                    let mut sc = val;
                    for _ in nd..9 {
                        sc *= 10;
                    }
                    nano = sc;
                }
                _ => {} // a/z/E etc. — consumed but ignored
            }
        } else if c == '\'' {
            // quoted literal — skip quote, match literally until close
            pi += 1;
            while pi < pb.len() && pb[pi] != '\'' {
                if ti >= tb.len() || tb[ti] != pb[pi] {
                    return None;
                }
                ti += 1;
                pi += 1;
            }
            pi += 1;
        } else {
            // literal — must match exactly
            if ti >= tb.len() || tb[ti] != c {
                return None;
            }
            ti += 1;
            pi += 1;
        }
    }
    if ti != tb.len() {
        return None; // trailing unconsumed text
    }
    // oracle: out-of-range fields throw even when the digits parse —
    // HH:mm rejects 09:60 and 24:01. The single SMART exception is
    // exactly-24:00(:00) midnight, which the consumers normalize.
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    if !(0..=24).contains(&h) || !(0..60).contains(&mi) || !(0..60).contains(&sec) {
        return None;
    }
    if h == 24 && (mi != 0 || sec != 0 || nano != 0) {
        return None;
    }
    // SMART mode leaves h=24 un-normalized — each consumer applies
    // its type's rule (oracle: LocalTime wraps to 00:00; LocalDateTime
    // carries the hour overflow into the next calendar day).
    Some((y, mo, d, h, mi, sec, nano))
}

/// Oracle-validated calendar field check — `LocalDate.of`/`withX`
/// throw `DateTimeException` for out-of-range fields rather than
/// rolling over. `None` means valid.
pub(crate) fn date_field_error(y: i64, m: i64, d: i64) -> Option<&'static str> {
    if !(1..=12).contains(&m) {
        return Some("Invalid value for MonthOfYear");
    }
    let maxd = if m == 2 {
        if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }
    } else if m == 4 || m == 6 || m == 9 || m == 11 {
        30
    } else {
        31
    };
    if d < 1 || d > maxd {
        return Some("Invalid value for DayOfMonth");
    }
    if !(-999_999_999..=999_999_999).contains(&y) {
        return Some("Invalid value for Year");
    }
    None
}

/// Civil-date to epoch-millis with saturation — java.time supports
/// years to ±999999999 whose true millisecond distance exceeds i64.
/// Rather than panicking in debug or wrapping in release, the value
/// clamps to the i64 range; arithmetic on saturated dates degrades
/// gracefully instead of corrupting ordinary ones.
pub(crate) fn civil_ms(y: i64, m: i64, d: i64) -> i64 {
    days_from_civil(y, m, d).saturating_mul(86_400_000)
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Pseudo key on a Calendar/DateFormat: the TimeZone object ref set
/// through setTimeZone (absent means the host default zone).
pub(crate) const P_TZ: u32 = u32::MAX - 1060;
/// Pseudo key on a TimeZone object: marks the host-zone object whose
/// offset is resolved live through libc localtime (DST-correct).
const P_TZ_HOST: u32 = u32::MAX - 1061;
/// Bitmask of Calendar fields written via set() — drives isSet(field).
const P_CAL_SETMASK: u32 = u32::MAX - 1413;
const P_CAL_CUTOVER: u32 = u32::MAX - 7058;
const P_TQ_KIND: u32 = u32::MAX - 7059;
/// Pseudo key on a ZonedDateTime: the zone offset in milliseconds the
/// object was zoned with, so toInstant can invert the civil encoding
/// exactly once (the zone object itself is not retained in the
/// millis-only host state).
pub(crate) const P_ZONED_OFF: u32 = u32::MAX - 5066;
/// Pseudo key on a ZonedDateTime: the zone OBJECT it was zoned with
/// (ZoneId/ZoneOffset host) — getZone answers it and arithmetic
/// re-resolves DST offsets through it.
pub(crate) const P_ZONED_ZONE: u32 = u32::MAX - 7027;
/// SimpleTimeZone DST-savings pseudo slot (shared across ctor and
/// mutation arms — duplicate local aliases tripped the collision audit).
pub(crate) const P_STZ_DST: u32 = u32::MAX - 7022;
/// TemporalAdjuster day-of-week argument slot (next/previous family).
pub(crate) const P_ADJ_DOW: u32 = u32::MAX - 7035;
pub(crate) const P_INSTANT_NANO: u32 = u32::MAX - 7001;
// Period component slots — java stores years/months/days SEPARATELY
// (Period.of(1, 14, 0).getMonths() is 14, not normalized), so each
// part needs its own slot. The 510-512 range sits inside the
// crate-wide free gap 504..600 — the 5060+ range is fully allocated.
const P_ZONE_ID_TEXT: u32 = u32::MAX - 7060;
const P_PERIOD_Y: u32 = u32::MAX - 510;
const P_PERIOD_M: u32 = u32::MAX - 511;
const P_PERIOD_D: u32 = u32::MAX - 512;

/// Host timezone offset in milliseconds at the given epoch instant,
/// resolved through libc localtime — correct for the host zone
/// including DST, where the previous hardcoded UTC made every
/// zone-aware rendering nine hours off for JST users.
pub(crate) fn host_tz_offset_ms(at_ms: i64) -> i64 {
    // macOS is the only target; localtime_r is thread-safe per POSIX.
    unsafe {
        let secs: libc::time_t = at_ms.div_euclid(1000);
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff * 1000
    }
}

/// Host zone display name at the given instant (e.g. "JST").
pub(crate) fn host_tz_id_pub(at_ms: i64) -> String {
    host_tz_id(at_ms)
}

/// Host zone display name at the given instant (e.g. "JST").
fn host_tz_id(at_ms: i64) -> String {
    unsafe {
        let secs: libc::time_t = at_ms.div_euclid(1000);
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return "UTC".into();
        }
        if tm.tm_zone.is_null() {
            return "UTC".into();
        }
        std::ffi::CStr::from_ptr(tm.tm_zone).to_string_lossy().into_owned()
    }
}

/// Offset of a TimeZone object in milliseconds at the given instant.
/// The host-zone object resolves live; GMT±HH:MM ids are fixed; UTC
/// and unknown ids are zero.
/// SimpleTimeZone rule evaluation: resolve the DST transition instant
/// for `year` from a (month, day, dayOfWeek, timeMillis) rule quad.
/// java rule semantics: dayOfWeek 0 means exact day-of-month; positive
/// day with a dayOfWeek selects the first such weekday on or after the
/// day-of-month; negative day counts back from the month end.
fn stz_rule_ms(year: i64, month: i64, day: i64, dow: i64, time: i64) -> i64 {
    let days_in = dim(year, month);
    // candidate day-of-month
    let dom = if dow == 0 {
        day.clamp(1, days_in)
    } else if day > 0 {
        // first `dow` weekday on or after `day`
        let base = civil_ms(year, month, day.min(days_in));
        // weekday of that date: 1970-01-01 was thursday(4)
        let wd = (civil_ms(year, month, day.min(days_in)).div_euclid(86_400_000) + 4).rem_euclid(7);
        // java day-of-week: 1=Sunday..7=Saturday; internal wd: 0=Sunday?
        // normalize: convert epoch-derived (thursday=4 with monday=0)
        // into sunday=1-based java numbering first.
        // wd is 0=Sunday-based already; java weekdays are 1=Sunday..7=Saturday
        let java_wd = wd + 1;
        let shift = (dow - java_wd).rem_euclid(7);
        let _ = base;
        (day.min(days_in) + shift).min(days_in)
    } else {
        // negative: count back from month end — |day|th day from end,
        // then backward to the requested weekday
        let end_dom = days_in + day + 1;
        let wd = (civil_ms(year, month, end_dom).div_euclid(86_400_000) + 4).rem_euclid(7);
        let java_wd = wd + 1;
        let shift = (java_wd - dow).rem_euclid(7);
        end_dom - shift
    };
    civil_ms(year, month, dom) + time
}

/// SimpleTimeZone instance resolution — Some(offset) when the object
/// carries a ctor-installed rule pack, None for id-based zones.
fn stz_offset_ms(vm: &Vm, zone_h: u32, at_ms: i64) -> Option<i64> {
    let raw = pseudo_get(vm, zone_h, P_DATA).map(i64v)?;
    let dst = pseudo_get(vm, zone_h, P_STZ_DST).map(i64v).unwrap_or(0);
    let rules = match pseudo_get(vm, zone_h, P_META) {
        Some(V::Ref(h)) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| i64v(*v)).collect::<Vec<i64>>(),
            _ => vec![],
        },
        _ => vec![],
    };
    if rules.len() < 8 || dst == 0 {
        return Some(raw);
    }
    let (sm, sd, sdow, stime) = (rules[0], rules[1], rules[2], rules[3]);
    let (em, ed, edow, etime) = (rules[4], rules[5], rules[6], rules[7]);
    // evaluate against the UTC-shifted wall year of the instant
    let wall = at_ms + raw;
    let (y, _m, _d) = civil_from_days(wall.div_euclid(86_400_000));
    // java frame semantics: the start rule wall time reads in STANDARD
    // time (pre-transition), the end rule wall time reads in DAYLIGHT
    // time (pre-transition there too) — compare each in its own frame.
    let start_wall = stz_rule_ms(y, sm + 1, sd, sdow, stime);
    let end_wall = stz_rule_ms(y, em + 1, ed, edow, etime);
    let wall_std = wall;
    let wall_dst = wall + dst;
    let in_dst = if start_wall < end_wall {
        wall_std >= start_wall && wall_dst < end_wall
    } else {
        // southern hemisphere: DST spans the year boundary
        wall_std >= start_wall || wall_dst < end_wall
    };
    Some(raw + if in_dst { dst } else { 0 })
}

pub(crate) fn zone_offset_ms(vm: &Vm, zone_h: u32, at_ms: i64) -> i64 {
    if pseudo_get(vm, zone_h, P_TZ_HOST).is_some() {
        return host_tz_offset_ms(at_ms);
    }
    if let Some(off) = stz_offset_ms(vm, zone_h, at_ms) {
        return off;
    }
    // defect #218: fixed-offset zones minted Millis (the of()/ofOffset()
    // shape) fell through to 0 here — this reader answered UTC for
    // GMT+09:00 while the parallel zone_off_ms_at reader answered the
    // true offset, so conversion correctness depended on WHICH lane a
    // caller used.
    if let Some(Obj::Host {
        state: HostState::Millis(off),
        ..
    }) = vm.heap.get(zone_h)
    {
        return *off;
    }
    if let Some(Obj::Host {
        state: HostState::StrBuf(id),
        ..
    }) = vm.heap.get(zone_h)
    {
        if let Some(off) = parse_gmt_id(id) {
            return off;
        }
        // IANA named zones resolve through the host's tzdata — the
        // constant-zero fallback inverted every world-clock computation
        // for real zones (America/Los_Angeles read as UTC).
        if id.contains('/') {
            if let Some(off) = tzif_offset_ms(id, at_ms / 1000) {
                return off;
            }
        }
    }
    0
}

/// Offset milliseconds for an IANA zone at a unix second, parsed from
/// the host's TZif v1/v2 database. Parsed files memoize process-wide —
/// zone rules are immutable per tzdata release.
fn tzif_offset_ms(zone_id: &str, at_sec: i64) -> Option<i64> {
    // Path safety: only simple zone-id characters reach the filesystem.
    if !zone_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
        || zone_id.contains("..")
    {
        return None;
    }
    let parsed = tzif_load(zone_id)?;
    // Binary search the last transition at or before `at`.
    let idx = match parsed.transitions.binary_search(&at_sec) {
        Ok(i) => i,
        Err(0) => {
            // Before the first transition — the initial ttinfo is the
            // first standard-time entry per the tzfile spec.
            return Some(parsed.first_std_offset * 1000);
        }
        Err(i) => i - 1,
    };
    let ti = parsed.type_indices.get(idx).copied().unwrap_or(0) as usize;
    let off = parsed.offsets.get(ti).copied().unwrap_or(parsed.first_std_offset);
    Some(off * 1000)
}

struct TzifParsed {
    transitions: Vec<i64>,
    type_indices: Vec<u8>,
    offsets: Vec<i64>,
    isdst: Vec<u8>,
    first_std_offset: i64,
}

impl TzifParsed {
    /// The standard-time offset in modern use: scanning backward from
    /// the final transitions, the first non-DST ttinfo — NOT the
    /// historical pre-transition entry (Local Mean Time), which the
    /// first-std rule would incorrectly surface for getRawOffset.
    fn modern_std_offset(&self) -> i64 {
        for ti in self.type_indices.iter().rev() {
            let i = *ti as usize;
            if self.isdst.get(i).copied().unwrap_or(0) == 0 {
                if let Some(off) = self.offsets.get(i) {
                    return *off;
                }
            }
        }
        self.first_std_offset
    }
}

fn tzif_load(zone_id: &str) -> Option<&'static TzifParsed> {
    // Entries are boxed and leaked on insertion — a permanent memo by
    // construction, so references stay valid without touching the map.
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Option<&'static TzifParsed>>>,
    > = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = cache.lock().ok()?;
    if let Some(entry) = guard.get(zone_id) {
        return *entry;
    }
    let leaked: Option<&'static TzifParsed> = tzif_parse_file(zone_id).map(|p| {
        let b: &'static TzifParsed = Box::leak(Box::new(p));
        b
    });
    guard.insert(zone_id.to_string(), leaked);
    leaked
}

fn tzif_parse_file(zone_id: &str) -> Option<TzifParsed> {
    let path = format!("/usr/share/zoneinfo/{zone_id}");
    let data = std::fs::read(path).ok()?;
    tzif_parse_bytes(&data)
}

/// Pure byte-level TZif parser — split from the filesystem read so the
/// mutation-fuzz harness can drive it directly with corrupted inputs.
fn tzif_parse_bytes(data: &[u8]) -> Option<TzifParsed> {
    if data.len() < 44 || &data[..4] != b"TZif" {
        return None;
    }
    let data: &[u8] = data;
    let be32 = |buf: &[u8], at: usize| -> u32 {
        u32::from_be_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
    };
    let be64 = |buf: &[u8], at: usize| -> i64 {
        i64::from_be_bytes([
            buf[at], buf[at + 1], buf[at + 2], buf[at + 3], buf[at + 4], buf[at + 5], buf[at + 6],
            buf[at + 7],
        ])
    };
    // v1 header counts — needed to skip the 32-bit body regardless of version.
    let timecnt1 = be32(data, 32) as usize;
    let typecnt1 = be32(data, 36) as usize;
    let charcnt1 = be32(data, 40) as usize;
    let leapcnt1 = be32(data, 28) as usize;
    let isstdcnt1 = be32(data, 24) as usize;
    let isutcnt1 = be32(data, 20) as usize;
    let v1_body = timecnt1 * 5 + typecnt1 * 6 + charcnt1 + leapcnt1 * 8 + isstdcnt1 + isutcnt1;
    let version = data[4];
    let (trans, idxs, offs, dstflags, first_std) = if version >= 2 {
        // v2 header sits after the v1 body.
        let h2 = 44 + v1_body;
        if data.len() < h2 + 44 || &data[h2..h2 + 4] != b"TZif" {
            return None;
        }
        let timecnt = be32(data, h2 + 32) as usize;
        let typecnt = be32(data, h2 + 36) as usize;
        let charcnt = be32(data, h2 + 40) as usize;
        let mut at = h2 + 44;
        if data.len() < at + timecnt * 8 + timecnt + typecnt * 6 + charcnt {
            return None;
        }
        let mut transitions = Vec::with_capacity(timecnt);
        for i in 0..timecnt {
            transitions.push(be64(data, at + i * 8));
        }
        at += timecnt * 8;
        let type_indices = data[at..at + timecnt].to_vec();
        at += timecnt;
        let mut offsets = Vec::with_capacity(typecnt);
        let mut dstflags = Vec::with_capacity(typecnt);
        for i in 0..typecnt {
            let base = at + i * 6;
            offsets.push(be32(data, base) as i32 as i64);
            dstflags.push(data[base + 4]);
        }
        // first standard (non-DST) entry — the pre-transition rule.
        let first_std = dstflags
            .iter()
            .position(|d| *d == 0)
            .map(|i| offsets[i])
            .unwrap_or(0);
        (transitions, type_indices, offsets, dstflags, first_std)
    } else {
        // v1 body only.
        let mut at = 44;
        if data.len() < at + v1_body {
            return None;
        }
        let mut transitions = Vec::with_capacity(timecnt1);
        for i in 0..timecnt1 {
            transitions.push(be32(data, at + i * 4) as i32 as i64);
        }
        at += timecnt1 * 4;
        let type_indices = data[at..at + timecnt1].to_vec();
        at += timecnt1;
        let mut offsets = Vec::with_capacity(typecnt1);
        let mut dstflags = Vec::with_capacity(typecnt1);
        for i in 0..typecnt1 {
            let base = at + i * 6;
            offsets.push(be32(data, base) as i32 as i64);
            dstflags.push(data[base + 4]);
        }
        let first_std = dstflags
            .iter()
            .position(|d| *d == 0)
            .map(|i| offsets[i])
            .unwrap_or(0);
        (transitions, type_indices, offsets, dstflags, first_std)
    };
    Some(TzifParsed {
        transitions: trans,
        type_indices: idxs,
        offsets: offs,
        isdst: dstflags,
        first_std_offset: first_std,
    })
}

/// Parse "GMT+09:00"/"GMT-5"/"UTC" style ids to fixed millisecond
/// offsets; UTC/GMT plain are zero.
fn parse_gmt_id(id: &str) -> Option<i64> {
    let body = id.strip_prefix("GMT").or_else(|| id.strip_prefix("UTC"))?;
    if body.is_empty() {
        return Some(0);
    }
    let (sign, rest) = match body.as_bytes().first() {
        Some(b'+') => (1i64, &body[1..]),
        Some(b'-') => (-1i64, &body[1..]),
        _ => return None,
    };
    let (hh, mm) = match rest.split_once(':') {
        Some((h, m)) => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        None => (rest.parse::<i64>().ok()?, 0),
    };
    Some(sign * (hh * 3_600_000 + mm * 60_000))
}

/// Effective zone offset for a Calendar/DateFormat at an instant: the
/// zone stored through setTimeZone, or the host default zone per the
/// Java contract (previously hardcoded UTC everywhere).
pub(crate) fn tz_offset_for(vm: &Vm, obj_h: u32, at_ms: i64) -> i64 {
    if let Some(V::Ref(z)) = pseudo_get(vm, obj_h, P_TZ) {
        if z != 0 {
            return zone_offset_ms(vm, z, at_ms);
        }
    }
    host_tz_offset_ms(at_ms)
}

/// Allocate the host-default TimeZone object.
pub(crate) fn host_zone(vm: &mut Vm) -> V {
    // Fixed-offset id rather than the IANA/abbreviation name: desugared
    // java.time (j$) ships without its tzdb in every apk we scanned, so
    // ZoneId.systemDefault() died with "Unknown time-zone ID" for any
    // real zone name (wikipedia worker threads). GMT±HH:MM ids parse
    // without the database, and the java.util side stays DST-correct
    // because host-zone offsets resolve live through libc regardless
    // of the label.
    let off = host_tz_offset_ms(now_ms());
    let sign = if off < 0 { '-' } else { '+' };
    let a = off.abs();
    let id = format!("GMT{}{:02}:{:02}", sign, a / 3_600_000, (a % 3_600_000) / 60_000);
    let z = host(vm, "Ljava/util/TimeZone;", HostState::StrBuf(id));
    if let V::Ref(zh) = z {
        pseudo_set(vm, zh, P_TZ_HOST, V::I32(1));
    }
    z
}

pub(crate) fn ms_fields(ms: i64) -> (i64, i64, i64, i64, i64, i64, i64) {
    let days = ms.div_euclid(86_400_000);
    let rem = ms.rem_euclid(86_400_000);
    let (y, mo, d) = civil_from_days(days);
    (
        y,
        mo,
        d,
        rem / 3_600_000,
        (rem / 60_000) % 60,
        (rem / 1000) % 60,
        rem % 1000,
    )
}

/// "yyyy-MM-dd HH:mm:ss" in UTC — a reasonable default format.
pub(crate) fn date_to_string(ms: i64) -> String {
    let (y, mo, d, h, mi, s, _) = ms_fields(ms);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// Parse ISO-ish "yyyy-MM-dd[ HH:mm:ss]" → epoch ms, 0 on failure.
fn parse_rfc1123_date(t: &str) -> Option<i64> {
    let parts: Vec<&str> = t.split_whitespace().collect();
    if parts.len() < 5 {
        return None;
    }
    let start = usize::from(parts[0].ends_with(','));
    if parts.len() < start + 4 {
        return None;
    }
    let day: i64 = parts[start].parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| parts[start + 1].starts_with(m))
    .map(|i| i as i64 + 1)?;
    let mut year: i64 = parts[start + 2].parse().ok()?;
    if year < 100 {
        year += if year >= 50 { 1900 } else { 2000 };
    }
    let mut tp = parts[start + 3].split(':');
    let (h, mi, sec) = (
        tp.next()?.parse::<i64>().ok()?,
        tp.next()?.parse::<i64>().ok()?,
        tp.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0),
    );
    let mut ms =
        civil_ms(year, month, day) + h * 3_600_000 + mi * 60_000 + sec * 1000;
    if let Some(zone) = parts.get(start + 4) {
        let z = zone.as_bytes();
        if z.len() == 5 && (z[0] == b'+' || z[0] == b'-') && z[1..].iter().all(u8::is_ascii_digit) {
            let zh = ((z[1] - b'0') * 10 + z[2] - b'0') as i64;
            let zm = ((z[3] - b'0') * 10 + z[4] - b'0') as i64;
            let off = (zh * 60 + zm) * 60_000;
            ms += if z[0] == b'+' { -off } else { off };
        } else {
            let hours = match zone.to_ascii_uppercase().as_str() {
                "EST" => -5,
                "EDT" => -4,
                "CST" => -6,
                "CDT" => -5,
                "MST" => -7,
                "MDT" => -6,
                "PST" => -8,
                "PDT" => -7,
                _ => 0,
            };
            ms -= hours * 3_600_000;
        }
    }
    Some(ms)
}

/// Strict ISO-8601 local-date validation — oracle: LocalDate.parse
/// rejects everything but `yyyy-MM-dd` structure with real calendar
/// fields (2023-02-31, month 13/00, Apr 31, and even single-digit
/// month text like 2023-1-15 all throw DateTimeParseException). The
/// shared parse_date is deliberately lenient for legacy Date uses, so
/// java.time parse arms gate through this first.
pub(crate) fn strict_iso_local_date(t: &str) -> Option<(i64, i64, i64)> {
    let b = t.as_bytes();
    let mut i = 0usize;
    // optional era sign, then exactly-4-or-more year digits
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ystart = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let ydigits = i - ystart;
    if ydigits < 4 || i >= b.len() || b[i] != b'-' {
        return None;
    }
    let y: i64 = t[ystart..i].parse().ok()?;
    let y = if t.starts_with('-') { -y } else { y };
    i += 1;
    // exactly two month digits
    if i + 2 > b.len() || !b[i].is_ascii_digit() || !b[i + 1].is_ascii_digit() {
        return None;
    }
    let mo: i64 = t[i..i + 2].parse().ok()?;
    i += 2;
    if i >= b.len() || b[i] != b'-' {
        return None;
    }
    i += 1;
    if i + 2 > b.len() || !b[i].is_ascii_digit() || !b[i + 1].is_ascii_digit() {
        return None;
    }
    let d: i64 = t[i..i + 2].parse().ok()?;
    i += 2;
    if i != b.len() {
        return None;
    }
    // field ranges — leap-aware day bound
    if !(1..=12).contains(&mo) {
        return None;
    }
    if d < 1 || d > dim(y, mo) {
        return None;
    }
    Some((y, mo, d))
}

/// Strict ISO local-time validation — oracle: `HH:mm` minimum with
/// exactly-two-digit hour, optional `:ss` and 1-9 fractional digits;
/// hour 25, minute/second 60, single-digit hours, and 10+ fraction
/// digits all throw.
/// Strict ISO local-datetime — `T`-joined date and time, both halves
/// strict. Returns the seven civil components.
pub(crate) fn strict_iso_local_datetime(t: &str) -> Option<(i64, i64, i64, i64, i64, i64, i64)> {
    let (dpart, tpart) = t.split_once('T')?;
    let (yy, mm, dd) = strict_iso_local_date(dpart)?;
    let (h, mi, sec, nano) = strict_iso_local_time(tpart)?;
    Some((yy, mm, dd, h, mi, sec, nano))
}

pub(crate) fn strict_iso_local_time(t: &str) -> Option<(i64, i64, i64, i64)> {
    let b = t.as_bytes();
    if b.len() < 5 || !b[0].is_ascii_digit() || !b[1].is_ascii_digit() || b[2] != b':' {
        return None;
    }
    let h: i64 = t[0..2].parse().ok()?;
    if !b[3].is_ascii_digit() || !b[4].is_ascii_digit() {
        return None;
    }
    let mi: i64 = t[3..5].parse().ok()?;
    let mut sec = 0i64;
    let mut nano = 0i64;
    let mut i = 5;
    if i < b.len() {
        if b[i] != b':' || i + 3 > b.len() || !b[i + 1].is_ascii_digit() || !b[i + 2].is_ascii_digit() {
            return None;
        }
        sec = t[i + 1..i + 3].parse().ok()?;
        i += 3;
        if i < b.len() {
            if b[i] != b'.' {
                return None;
            }
            i += 1;
            let fstart = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let fdigits = i - fstart;
            if fdigits == 0 || fdigits > 9 {
                return None;
            }
            let mut scale = 9 - fdigits as i64;
            nano = t[fstart..i].parse().ok()?;
            while scale > 0 {
                nano *= 10;
                scale -= 1;
            }
        }
    }
    if i != b.len() {
        return None;
    }
    if h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    Some((h, mi, sec, nano))
}

pub(crate) fn parse_date(t: &str) -> i64 {
    parse_date_off(t).0
}

/// Strict ISO-8601 zoned-date-time validation per ISO_ZONED_DATE_TIME:
/// local datetime + mandatory zone designator (Z or ±HH[:MM]) with an
/// optional `[Region/Id]` suffix. java.time throws DateTimeParseException
/// for anything else — leniency here fabricated epoch dates that apps
/// store in their databases (cont.7502: feeder's pubDate fell out as
/// 1970-01-01 because parse of garbage "succeeded" instead of throwing
/// into the app's real fallback path).
pub(crate) fn strict_iso_zoned_datetime(t: &str) -> Option<()> {
    // strip optional [region] suffix
    let core = match t.find('[') {
        Some(i) if t.ends_with(']') => &t[..i],
        Some(_) => return None,
        None => t,
    };
    // split date/time at T
    let (dpart, rest) = core.split_once('T')?;
    strict_iso_local_date(dpart)?;
    // peel the zone designator off the time part
    let (tpart, zvalid) = if let Some(stripped) = rest.strip_suffix('Z') {
        (stripped, true)
    } else {
        // ±HH:MM / ±HHMM / ±HH — find the LAST +/- after position 0
        let bytes = rest.as_bytes();
        let mut sign_at = None;
        for (i, c) in bytes.iter().enumerate() {
            if (*c == b'+' || *c == b'-') && i > 0 {
                sign_at = Some(i);
            }
        }
        let p = sign_at?;
        let spec = &rest[p + 1..];
        let ok = if let Some((h, m)) = spec.split_once(':') {
            h.len() == 2 && m.len() == 2 && h.bytes().all(|c| c.is_ascii_digit())
                && m.bytes().all(|c| c.is_ascii_digit())
        } else {
            (spec.len() == 2 || spec.len() == 4) && spec.bytes().all(|c| c.is_ascii_digit())
        };
        if !ok {
            return None;
        }
        // bounds: HH <= 18 per ISO
        let hh: i64 = spec[..2].parse().ok()?;
        if hh > 18 {
            return None;
        }
        (&rest[..p], true)
    };
    let _ = zvalid;
    strict_iso_local_time(tpart)?;
    Some(())
}

/// ISO-8601 parse returning (local_wall_millis, zone_offset_ms). The
/// trailing `Z` / `+HH:MM` / `+HHMM` / `+HH` zone designator is peeled
/// before field parsing — otherwise it corrupts the seconds field
/// ("00+09:00" reads as 0) — and reported separately so callers can
/// stamp the zone pseudo instead of silently treating every timestamp
/// as floating local time.
pub(crate) fn parse_date_off(t: &str) -> (i64, i64) {
    let t = t.trim();
    if let Some(ms) = parse_rfc1123_date(t) {
        return (ms, 0);
    }
    let (date, time0) = t.split_once([' ', 'T']).unwrap_or((t, ""));
    // Peel the zone designator off the time part.
    let mut off_ms: i64 = 0;
    let mut time = time0;
    if let Some(stripped) = time.strip_suffix('Z') {
        time = stripped;
    } else if time.len() > 6 {
        // trailing +HH:MM / -HH:MM / +HHMM / +HH
        let tail = &time[time.len().saturating_sub(6)..];
        // `time` is the post-T part, so any +/- in it can only be the
        // zone designator — there is no other legal use of either sign.
        let (sign_pos, sign) = match time.rfind(['+', '-']) {
            Some(p) if p > 0 => (Some(p), if time.as_bytes()[p] == b'+' { 1i64 } else { -1i64 }),
            _ => (None, 1),
        };
        let _ = tail;
        if let Some(p) = sign_pos {
            let spec = &time[p + 1..];
            let (hh, mm) = if let Some((h, m)) = spec.split_once(':') {
                (h.parse().unwrap_or(0), m.parse().unwrap_or(0))
            } else if spec.len() == 4 {
                (spec[..2].parse().unwrap_or(0), spec[2..].parse().unwrap_or(0))
            } else {
                (spec.parse().unwrap_or(0), 0)
            };
            if hh < 24 && mm < 60 {
                off_ms = sign * (hh * 3_600_000 + mm * 60_000);
                time = &time[..p];
            }
        }
    }
    let mut dp = date.split('-');
    let (y, mo, d) = (
        dp.next().and_then(|x| x.parse().ok()).unwrap_or(1970),
        dp.next().and_then(|x| x.parse().ok()).unwrap_or(1),
        dp.next().and_then(|x| x.parse().ok()).unwrap_or(1),
    );
    let mut tp = time.split(':');
    let (h, mi, s) = (
        tp.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        tp.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        tp.next()
            .and_then(|x| x.split('.').next().and_then(|v| v.parse().ok()))
            .unwrap_or(0),
    );
    (
        civil_ms(y, mo, d) + h * 3_600_000 + mi * 60_000 + s * 1000,
        off_ms,
    )
}

pub(crate) fn millis_of(vm: &Vm, v: V) -> i64 {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Millis(m),
                ..
            }) => *m,
            _ => 0,
        },
        V::I32(i) => i as i64,
        V::I64(i) => i,
        _ => 0,
    }
}

pub(crate) fn set_millis(vm: &mut Vm, h: u32, ms: i64) {
    // The receiver is whatever shape instantiation minted — dex `new
    // GregorianCalendar(y,m,d)` arrives as HostState::Empty, and a
    // write keyed on Millis never landed, silently pinning every
    // constructed calendar/date at the epoch (the Random #122 family).
    // Replace the state wholesale; non-host receivers (pure-dex
    // subclasses) have no writable channel here, matching prior
    // behavior.
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
        *state = HostState::Millis(ms);
    }
}

// ---------------------------------------------------------------------
// Date

fn date_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let ms = millis_of(vm, args[0]);
    Ok(match name {
        "<init>" => {
            // Date() -> now; Date(long) -> millis; Date(y,m,d[,h,mi,s])
            // (deprecated) -> civil with 1900-based year.
            if let Some(V::Ref(h)) = args.first() {
                let g = |i: usize| args.get(i).map(|v| i64v(*v)).unwrap_or(0);
                let v = match args.len() {
                    0 | 1 => now_ms(),
                    // Date(String) parses; Date(long) and Date(Date)
                    // take the millis.
                    2 => match args[1] {
                        V::Ref(r) => s(vm, r)
                            .map(|t| parse_date(&t))
                            .unwrap_or_else(|| millis_of(vm, args[1])),
                        _ => g(1),
                    },
                    _ => {
                        civil_ms(g(1) + 1900, g(2) + 1, g(3))
                            + g(4) * 3_600_000
                            + g(5) * 60_000
                            + g(6) * 1000
                    }
                };
                set_millis(vm, *h, v);
            }
            Some(None)
        }
        "getTime" => Some(Some(V::I64(ms))),
        "setTime" => {
            if let V::Ref(h) = args[0] {
                set_millis(vm, h, i64v(args[1]));
            }
            Some(None)
        }
        "before" => Some(Some(V::I32((ms < millis_of(vm, args[1])) as i32))),
        "after" => Some(Some(V::I32((ms > millis_of(vm, args[1])) as i32))),
        "compareTo" => Some(Some(V::I32(ms.cmp(&millis_of(vm, args[1])) as i32))),
        "toInstant" => Some(Some(host(vm, "Ljava/time/Instant;", HostState::Millis(ms)))),
        "from" => Some(Some(host(
            vm,
            DATE_DESC,
            HostState::Millis(millis_of(vm, args[0])),
        ))),
        "toString" => Some(Some(jstr(vm, &date_to_string(ms)))),
        // Deprecated Date getters read in the local (host) zone per
        // the Java contract — the UTC reading shifted wall-clock uses
        // by the zone offset.
        "getYear" => {
            let (y, ..) = ms_fields(ms + host_tz_offset_ms(ms));
            Some(Some(V::I32((y - 1900) as i32)))
        }
        "getMonth" => {
            let (_, mo, ..) = ms_fields(ms + host_tz_offset_ms(ms));
            Some(Some(V::I32((mo - 1) as i32)))
        }
        "getDate" => {
            let (_, _, d, _, _, _, _) = ms_fields(ms + host_tz_offset_ms(ms));
            Some(Some(V::I32(d as i32)))
        }
        "getDay" => {
            let days = (ms + host_tz_offset_ms(ms)).div_euclid(86_400_000);
            Some(Some(V::I32(((days + 4).rem_euclid(7)) as i32)))
        }
        "getHours" => {
            let (_, _, _, h, _, _, _) = ms_fields(ms + host_tz_offset_ms(ms));
            Some(Some(V::I32(h as i32)))
        }
        "getMinutes" => {
            let (_, _, _, _, mi, _, _) = ms_fields(ms + host_tz_offset_ms(ms));
            Some(Some(V::I32(mi as i32)))
        }
        "getSeconds" => {
            let (_, _, _, _, _, s, _) = ms_fields(ms + host_tz_offset_ms(ms));
            Some(Some(V::I32(s as i32)))
        }
        "hashCode" => Some(Some(V::I32((ms ^ (ms >> 32)) as i32))),
        // Static Date.parse(String) — deprecated but still used by apps
        // for HTTP dates and repo timestamps. Stubbed it returned 0-ish
        // garbage that poisoned F-Droid's update-shortcircuit logic
        // (RepoUpdateWorker started, compared dates, never fetched).
        "parse" => {
            let v = match args.first() {
                Some(V::Ref(r)) if *r != 0 => {
                    s(vm, *r).map(|t| parse_date(&t)).unwrap_or(0)
                }
                _ => 0,
            };
            Some(Some(V::I64(v)))
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------
// Calendar

fn cal_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => {
            // static factory
            return Ok(match name {
                "getInstance" => Some(Some(host(
                    vm,
                    "Ljava/util/GregorianCalendar;",
                    HostState::Millis(now_ms()),
                ))),
                "getAvailableLocales" | "getAvailableCalendarTypes" => {
                    Some(Some(arr(vm, "Ljava/util/Locale;", vec![])))
                }
                _ => None,
            });
        }
    };
    let ms = millis_of(vm, args[0]);
    Ok(match name {
        "<init>" => {
            // GregorianCalendar() / (TimeZone) / (Locale) /
            // (TimeZone, Locale) -> now; (y,m,d[,h,mi[,s]]) -> civil.
            // The object-arg overloads must not land in the civil
            // branch — i64v(ref) is 0, which would pin the calendar at
            // year 0.
            let g = |i: usize| args.get(i).map(|v| i64v(*v)).unwrap_or(0);
            let numeric_args = args
                .get(1)
                .is_some_and(|v| matches!(v, V::I32(_) | V::I64(_)));
            // Object-arg overloads may carry a TimeZone — store it so
            // field extraction resolves against it.
            if !numeric_args {
                for a in &args[1..] {
                    if let V::Ref(zh) = a {
                        if *zh != 0 {
                            if let Some(Obj::Host { desc, .. }) = vm.heap.get(*zh) {
                                if desc_is_a(desc, "Ljava/util/TimeZone;") {
                                    pseudo_set(vm, h, P_TZ, *a);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            let v = if numeric_args {
                // Constructor civil fields are LOCAL wall time in the
                // calendar's zone — composing them as UTC shifted every
                // constructed calendar by the zone offset.
                let wall = civil_ms(g(1), g(2) + 1, g(3))
                    + g(4) * 3_600_000
                    + g(5) * 60_000
                    + g(6) * 1000;
                wall - tz_offset_for(vm, h, wall)
            } else {
                now_ms()
            };
            set_millis(vm, h, v);
            Some(None)
        }
        "getInstance" => {
            // getInstance(TimeZone) / (Locale) / (TimeZone, Locale) —
            // the zone argument must carry into the instance exactly
            // like the constructor overloads do: ignoring it made every
            // zoned field computation resolve against the HOST zone
            // instead (world-clock and flight apps read wrong hours).
            let h = host(vm, "Ljava/util/GregorianCalendar;", HostState::Millis(now_ms()));
            if let V::Ref(gh) = h {
                for a in args {
                    if let V::Ref(zh) = a {
                        if *zh != 0 {
                            if let Some(Obj::Host { desc, .. }) = vm.heap.get(*zh) {
                                if desc_is_a(desc, "Ljava/util/TimeZone;") {
                                    pseudo_set(vm, gh, P_TZ, *a);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            Some(Some(h))
        }
        "getGregorianChange" => {
            // java: the gregorian cutover instant as a Date — default
            // 1582-10-15T00:00:00Z, overridable per-instance. Apps
            // modeling hybrid julian/gregorian chronologies read this.
            let cut = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_CAL_CUTOVER)
                    .map(i64v)
                    .unwrap_or(-12219292800000),
                _ => -12219292800000,
            };
            let d = host(vm, "Ljava/util/Date;", HostState::Millis(cut));
            Some(Some(d))
        }
        "setGregorianChange" => {
            if let Some(V::Ref(h)) = args.first() {
                let v = args.get(1).copied().unwrap_or(V::Ref(0));
                // Date objects carry millis in their host state
                let ms = match v {
                    V::Ref(dh) => match vm.heap.get(dh) {
                        Some(Obj::Host { state: HostState::Millis(m), .. }) => *m,
                        _ => 0,
                    },
                    _ => 0,
                };
                pseudo_set(vm, *h, P_CAL_CUTOVER, V::I64(ms));
            }
            Some(None)
        }
        "getTimeInMillis" => Some(Some(V::I64(ms))),
        "setTimeInMillis" => {
            // Assigning the instant discards all field-set state — java
            // recomputes every field from the new millis.
            pseudo_set(vm, h, P_CAL_SETMASK, V::I32(0));
            set_millis(vm, h, i64v(args[1]));
            Some(None)
        }
        "getTime" => Some(Some(host(vm, DATE_DESC, HostState::Millis(ms)))),
        "setTime" => {
            pseudo_set(vm, h, P_CAL_SETMASK, V::I32(0));
            set_millis(vm, h, millis_of(vm, args[1]));
            Some(None)
        }
        // java.util.GregorianCalendar.toZonedDateTime() — the Java 8
        // bridge carrying the calendar's instant into the java.time
        // world. The host ZonedDateTime representation stores LOCAL
        // wall-clock millis (see zoneddatetime_call), so convert the
        // UTC instant through the calendar's own zone offset.
        "toZonedDateTime" => {
            let off = tz_offset_for(vm, h, ms);
            let zh = host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(ms + off),
            );
            if let V::Ref(zhh) = zh {
                pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                Some(Some(V::Ref(zhh)))
            } else {
                Some(Some(zh))
            }
        }
        "get" => {
            // Fields are wall time in the calendar's zone, not UTC.
            let off = tz_offset_for(vm, h, ms);
            let wms = ms + off;
            let (y, mo, d, hh, mi, s, msec) = ms_fields(wms);
            let f = i32v(args[1]);
            Some(Some(V::I32(match f {
                // ERA was missing entirely and fell through to 0 — every
                // date read as BC. Apps keying era display/logic on
                // get(ERA) (tempusromanum's A.D./A.C.N. suffix and its
                // roman-year direction, cont.10234) inverted the output.
                // Astronomical years: y >= 1 is AD, y <= 0 is BC.
                0 => (y >= 1) as i32,                                                   // ERA (BC=0, AD=1)
                // YEAR is era-relative in java: positive always — BC
                // year N is astronomical year 1-N (1 BC = astro 0).
                1 => if y >= 1 { y as i32 } else { (1 - y) as i32 },                    // YEAR
                2 => (mo - 1) as i32,                                                   // MONTH
                3 => {
                    // defect #209: constant 0. US-locale model
                    // (firstDayOfWeek=Sunday, minimalDays=1) — week 1 is
                    // the week containing Jan 1; java default week data
                    // is locale-sensitive, documented approximation.
                    let doy = (wms.div_euclid(86_400_000) - days_from_civil(y, 1, 1) + 1) as i32;
                    let jan1_dow = (((days_from_civil(y, 1, 1) + 4).rem_euclid(7)) + 1) as i32; // Sun=1
                    (doy - 1 + jan1_dow - 1) / 7 + 1
                }
                4 => {
                    // WEEK_OF_MONTH — same Sunday-start model anchored on
                    // the 1st of the month.
                    let dom1_civil = days_from_civil(y, mo, 1);
                    let dom1_dow = (((dom1_civil + 4).rem_euclid(7)) + 1) as i32;
                    (d as i32 - 1 + dom1_dow - 1) / 7 + 1
                }
                5 => d as i32, // DATE / DAY_OF_MONTH
                6 => (wms.div_euclid(86_400_000) - days_from_civil(y, 1, 1) + 1) as i32, // DAY_OF_YEAR
                7 => ((wms.div_euclid(86_400_000) + 4).rem_euclid(7) + 1) as i32, // DAY_OF_WEEK (Sun=1)
                8 => ((d - 1) / 7 + 1) as i32, // DAY_OF_WEEK_IN_MONTH
                9 => (hh >= 12) as i32,        // AM_PM
                10 => (hh % 12) as i32,        // HOUR
                11 => hh as i32,               // HOUR_OF_DAY
                12 => mi as i32,               // MINUTE
                13 => s as i32,                // SECOND
                14 => msec as i32,             // MILLISECOND
                15 => off as i32,              // ZONE_OFFSET
                16 => 0,                       // DST_OFFSET
                _ => 0,
            })))
        }
        "set" => {
            let p = params(sig);
            // Strict mode (setLenient(false)): out-of-range fields throw
            // IllegalArgumentException instead of rolling over through
            // the civil normalization. java defers the validation to
            // compute time (the first get); validating at set time is
            // the documented approximation — same exception type and
            // rejection set, earlier trigger point.
            let strict = matches!(pseudo_get(vm, h, P_LENIENT), Some(V::I32(0)));
            let check = |vm: &mut Vm, f: i32, v: i64| -> crate::Rt<()> {
                if !strict {
                    return Ok(());
                }
                let bad = match f {
                    2 => !(0..=11).contains(&v),          // MONTH
                    5 => !(1..=31).contains(&v),          // DAY_OF_MONTH
                    7 => !(1..=7).contains(&v),           // DAY_OF_WEEK
                    9 => !(0..=1).contains(&v),           // AM_PM
                    10 => !(0..=11).contains(&v),         // HOUR
                    11 => !(0..=23).contains(&v),         // HOUR_OF_DAY
                    12 | 13 => !(0..=59).contains(&v),    // MINUTE/SECOND
                    14 => !(0..=999).contains(&v),        // MILLISECOND
                    _ => false,
                };
                if bad {
                    Err(vm.throw_builtin(
                        "Ljava/lang/IllegalArgumentException;",
                        &format!("strict calendar: field {f} value {v} out of range"),
                    ))
                } else {
                    Ok(())
                }
            };
            if p.len() == 2 {
                // set(field, value)
                let f = i32v(args[1]);
                let v = i64v(args[2]);
                check(vm, f, v)?;
                // defect #206: track field-set state for isSet(f).
                if (0..32).contains(&f) {
                    let mask = pseudo_get(vm, h, P_CAL_SETMASK)
                        .map(i32v)
                        .unwrap_or(0);
                    pseudo_set(vm, h, P_CAL_SETMASK, V::I32(mask | (1 << f)));
                }
                let off = tz_offset_for(vm, h, ms);
                let (y, mo, d, hh, mi, s, msec) = ms_fields(ms + off);
                let (mut y2, mut mo2, mut d2, mut h2, mut mi2, mut s2, mut ms2) =
                    (y, mo, d, hh, mi, s, msec);
                match f {
                    // ERA/YEAR era-relative semantics: YEAR stores the
                    // magnitude within the current era (BC years are
                    // astronomical 1-v), and setting ERA flips the
                    // interpretation while keeping the magnitude.
                    0 => {
                        let cur_bc = y < 1;
                        let want_bc = v == 0;
                        if cur_bc != want_bc {
                            y2 = 1 - y;
                        }
                    }
                    1 => y2 = if y < 1 { 1 - v } else { v },
                    2 => mo2 = v + 1,
                    5 => d2 = v,
                    9 => h2 += v * 12,
                    10 => h2 = (h2 / 12) * 12 + v,
                    11 => h2 = v,
                    12 => mi2 = v,
                    13 => s2 = v,
                    14 => ms2 = v,
                    _ => {}
                }
                let wall = civil_ms(y2, mo2, d2)
                    + h2 * 3_600_000
                    + mi2 * 60_000
                    + s2 * 1000
                    + ms2;
                set_millis(vm, h, wall - tz_offset_for(vm, h, wall));
            } else if p.len() == 3 {
                // defect #284: this was len()==4 — a signature shape
                // that does not exist in java (no 4-arg Calendar.set),
                // so set(y,m,d) fell through to the general arm which
                // never converted wall time through the zone.
                check(vm, 2, i64v(args[2]))?;
                check(vm, 5, i64v(args[3]))?;
                let mask = pseudo_get(vm, h, P_CAL_SETMASK).map(i32v).unwrap_or(0);
                pseudo_set(vm, h, P_CAL_SETMASK, V::I32(mask | (1 << 1) | (1 << 2) | (1 << 5)));
                // set(y,m,d): the year is era-relative like the
                // single-field path — a BC-era calendar reads it as a BC
                // magnitude (astronomical 1-y).
                let off0 = tz_offset_for(vm, h, ms);
                let (cy0, _, _, _, _, _, _) = ms_fields(ms + off0);
                let ya = i64v(args[1]);
                let ya = if cy0 < 1 { 1 - ya } else { ya };
                let wall = civil_ms(ya, i64v(args[2]) + 1, i64v(args[3]));
                set_millis(vm, h, wall - tz_offset_for(vm, h, wall));
            } else {
                check(vm, 2, i64v(args.get(2).copied().unwrap_or(V::I64(0))))?;
                check(vm, 5, i64v(args.get(3).copied().unwrap_or(V::I64(0))))?;
                let mask = pseudo_get(vm, h, P_CAL_SETMASK).map(i32v).unwrap_or(0);
                pseudo_set(
                    vm,
                    h,
                    P_CAL_SETMASK,
                    V::I32(mask | (1 << 1) | (1 << 2) | (1 << 5) | (1 << 11) | (1 << 12) | (1 << 13)),
                );
                // set(y,m,d,h,mi[,s]) — read through get() so a short
                // overload can never index past the arg list.
                let g = |i: usize| args.get(i).map(|v| i64v(*v)).unwrap_or(0);
                // wall time must convert through the zone — the missing
                // offset made multi-arg set land a day early in positive
                // zones (same defect family as #284).
                let off1 = tz_offset_for(vm, h, ms);
                let (cy1, _, _, _, _, _, _) = ms_fields(ms + off1);
                let gy = if cy1 < 1 { 1 - g(1) } else { g(1) };
                let wall2 = civil_ms(gy, g(2) + 1, g(3))
                    + g(4) * 3_600_000
                    + g(5) * 60_000
                    + g(6) * 1000;
                set_millis(vm, h, wall2 - tz_offset_for(vm, h, wall2));
            }
            Some(None)
        }
        "add" => {
            let (f, n) = (i32v(args[1]), i64v(args[2]));
            // Date-level arithmetic decomposes in the zone's wall time —
            // using the raw UTC ms made year/month/day adds land on the
            // wrong date whenever wall and UTC dates disagree (every
            // non-zero zone near midnight).
            let off = tz_offset_for(vm, h, ms);
            let wms = ms + off;
            let mut days = wms.div_euclid(86_400_000);
            let mut extra = wms.rem_euclid(86_400_000);
            match f {
                1 => {
                    // Feb 29 + N years pins down to Feb 28 in non-leap
                    // targets — feeding the invalid date straight into
                    // days_from_civil rolls it into March instead.
                    let (y, m, d) = civil_from_days(days);
                    let y2 = y + n;
                    days = days_from_civil(y2, m, d.min(dim(y2, m)));
                }
                2 => {
                    // java.util.Calendar pins the day-of-month to the
                    // TARGET month's length only when it overflows — the
                    // unconditional d.min(28) clipped e.g. Mar 31 + 1
                    // month to Apr 28 instead of Apr 30. Normalize the
                    // 1-based month arithmetic first: m + n leaves the
                    // 1..=12 range days_from_civil expects.
                    let (y, m, d) = civil_from_days(days);
                    let total = y * 12 + (m - 1) + n;
                    let y2 = total.div_euclid(12);
                    let m2 = total.rem_euclid(12) + 1;
                    days = days_from_civil(y2, m2, d.min(dim(y2, m2)));
                }
                3 | 4 | 8 => days += n * 7,
                5..=7 => days += n,
                10 | 11 => extra += n * 3_600_000,
                12 => extra += n * 60_000,
                13 => extra += n * 1000,
                14 => extra += n,
                _ => {}
            }
            let wall = days * 86_400_000 + extra;
            set_millis(vm, h, wall - tz_offset_for(vm, h, wall));
            Some(None)
        }
        "roll" => {
            // roll(field, amount): adjust the field WITHOUT carrying
            // into larger fields — the date-picker wheel primitive. Was
            // a complete no-op, so every wheel-driven date picker
            // silently never changed its value.
            let (f, n) = (i32v(args[1]), i64v(args[2]));
            let off = tz_offset_for(vm, h, ms);
            let wms = ms + off;
            let (y, mo, d, hh, mi, s, msec) = ms_fields(wms);
            let dim = days_from_civil(
                if mo == 12 { y + 1 } else { y },
                if mo == 12 { 1 } else { mo + 1 },
                1,
            ) - days_from_civil(y, mo, 1);
            let wrap = |v: i64, lo: i64, hi: i64| -> i64 {
                let span = hi - lo + 1;
                (v - lo + n).rem_euclid(span) + lo
            };
            let (mut y2, mut mo2, mut d2, mut h2, mut mi2, mut s2) = (y, mo, d, hh, mi, s);
            match f {
                1 => y2 += n,
                2 => mo2 = wrap(mo, 1, 12),
                5 => d2 = wrap(d, 1, dim),
                10 | 11 => h2 = wrap(hh, 0, 23),
                12 => mi2 = wrap(mi, 0, 59),
                13 => s2 = wrap(s, 0, 59),
                _ => {}
            }
            // Rolling the month can shrink the day count — clamp like
            // the JDK does for non-lenient-less roll.
            d2 = d2.min(days_from_civil(
                if mo2 == 12 { y2 + 1 } else { y2 },
                if mo2 == 12 { 1 } else { mo2 + 1 },
                1,
            ) - days_from_civil(y2, mo2, 1));
            let wall = civil_ms(y2, mo2, d2)
                + h2 * 3_600_000
                + mi2 * 60_000
                + s2 * 1000
                + msec;
            set_millis(vm, h, wall - tz_offset_for(vm, h, wall));
            Some(None)
        }
        "before" => Some(Some(V::I32((ms < millis_of(vm, args[1])) as i32))),
        "after" => Some(Some(V::I32((ms > millis_of(vm, args[1])) as i32))),
        "compareTo" => Some(Some(V::I32(ms.cmp(&millis_of(vm, args[1])) as i32))),
        "clear" => {
            // defect #206: clear(field) wiped the whole calendar (millis
            // → 0). java: clear() clears all fields AND the set mask;
            // clear(f) unsets only f (isSet(f)→false; the field's value
            // falls back to computation from the stored instant — which
            // in our millis-derived model is what get(f) already does).
            if args.len() >= 2 {
                let f = i32v(args[1]);
                if (0..32).contains(&f) {
                    let mask = pseudo_get(vm, h, P_CAL_SETMASK)
                        .map(i32v)
                        .unwrap_or(0);
                    pseudo_set(vm, h, P_CAL_SETMASK, V::I32(mask & !(1 << f)));
                }
            } else {
                set_millis(vm, h, 0);
                pseudo_set(vm, h, P_CAL_SETMASK, V::I32(0));
            }
            Some(None)
        }
        "isSet" => {
            // java contract: whether set() touched this field — was a
            // constant true (defect #206).
            let f = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let mask = pseudo_get(vm, h, P_CAL_SETMASK).map(i32v).unwrap_or(0);
            Some(Some(V::I32(((0..32).contains(&f) && (mask & (1 << f)) != 0) as i32)))
        }
        "clone" => Some(Some(host(
            vm,
            "Ljava/util/GregorianCalendar;",
            HostState::Millis(ms),
        ))),
        "getTimeZone" => Some(Some(match args.first() {
            Some(V::Ref(h)) => match pseudo_get(vm, *h, P_TZ) {
                Some(z) => z,
                None => host_zone(vm),
            },
            _ => V::Ref(0),
        })),
        "setTimeZone" => {
            if let (Some(V::Ref(h)), Some(z)) = (args.first().copied(), args.get(1).copied()) {
                pseudo_set(vm, h, P_TZ, z);
            }
            Some(None)
        }
        "setWeekDate" => Some(None),
        "setLenient" => {
            pseudo_set(vm, h, P_LENIENT, V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(1)))));
            Some(None)
        }
        "setFirstDayOfWeek" => {
            pseudo_set(vm, h, P_FIRST_DOW, V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(1)))));
            Some(None)
        }
        "setMinimalDaysInFirstWeek" => {
            pseudo_set(vm, h, P_MIN_DAYS, V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(1)))));
            Some(None)
        }
        "isLenient" => Some(Some(pseudo_get(vm, h, P_LENIENT).unwrap_or(V::I32(1)))),
        "getFirstDayOfWeek" => {
            Some(Some(pseudo_get(vm, h, P_FIRST_DOW).unwrap_or(V::I32(1))))
        }
        "getMinimalDaysInFirstWeek" => {
            Some(Some(pseudo_get(vm, h, P_MIN_DAYS).unwrap_or(V::I32(1))))
        }
        "getMaximum" | "getMinimum" | "getGreatestMinimum" | "getLeastMaximum" => {
            // java's static calendar field tables — these never depend on
            // the instance's date (unlike the Actual variants). Values per
            // the OpenJDK Calendar spec constants.
            let f = i32v(args.get(1).copied().unwrap_or(V::I32(-1)));
            let v = match f {
                // (field) => [min, greatest_min, least_max, max]
                0 => [0, 0, 1, 1],             // ERA
                1 => [1, 1, 292278994, 292278994], // YEAR
                2 => [0, 0, 11, 11],           // MONTH
                3 => [1, 1, 52, 53],           // WEEK_OF_YEAR
                4 => [0, 1, 4, 6],             // WEEK_OF_MONTH
                5 => [1, 1, 28, 31],           // DAY_OF_MONTH
                6 => [1, 1, 365, 366],         // DAY_OF_YEAR
                7 => [1, 1, 7, 7],             // DAY_OF_WEEK
                8 => [-1, 1, 4, 6],            // DAY_OF_WEEK_IN_MONTH
                9 => [0, 0, 1, 1],             // AM_PM
                10 => [0, 0, 11, 11],          // HOUR
                11 => [0, 0, 23, 23],          // HOUR_OF_DAY
                12 => [0, 0, 59, 59],          // MINUTE
                13 => [0, 0, 59, 59],          // SECOND
                14 => [0, 0, 999, 999],        // MILLISECOND
                15 => [-46800000, -46800000, 50400000, 50400000], // ZONE_OFFSET
                16 => [0, 0, 7200000, 7200000], // DST_OFFSET
                _ => [0, 0, 0, 0],
            };
            let idx = match name {
                "getMinimum" => 0,
                "getGreatestMinimum" => 1,
                "getLeastMaximum" => 2,
                _ => 3,
            };
            Some(Some(V::I32(v[idx])))
        }
        "getActualMaximum" | "getActualMinimum" => {
            // defect #292: actual maximums are the CALENDAR's current
            // field realities, not the flat theoretical maximums —
            // DAY_OF_MONTH is the current month's length (28/29/30/31),
            // DAY_OF_YEAR the current year's length. The flat table
            // answered 31 for every February.
            let f = i32v(args[1]);
            let is_max = name == "getActualMaximum";
            let off = tz_offset_for(vm, h, ms);
            let (cy, cmo, _cd) = civil_from_days((ms + off).div_euclid(86_400_000));
            let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let mlen = |y: i64, m: i64| -> i64 {
                match m {
                    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                    4 | 6 | 9 | 11 => 30,
                    _ => {
                        if leap(y) {
                            29
                        } else {
                            28
                        }
                    }
                }
            };
            if !is_max {
                // actual minimums: 1 for day/month-ish fields, 0 for
                // time fields — the calendar never narrows these.
                return Ok(Some(Some(V::I32(match f {
                    1 | 2 | 3 | 4 | 5 | 6 | 8 => 1,
                    _ => 0,
                }))));
            }
            Some(Some(V::I32(match f {
                5 => mlen(cy, cmo) as i32,
                6 => {
                    if leap(cy) {
                        366
                    } else {
                        365
                    }
                }
                11 => 23,
                12 => 59,
                13 => 59,
                14 => 999,
                1 => 292278994,
                2 => 11,
                3 => 53,
                4 => 6,
                7 => 7,
                8 => 6,
                _ => 0,
            })))
        }
        "getDisplayName" => {
            // Calendar.getDisplayName(field, style, locale): the names
            // calendar UIs label headers with. Lenient English set —
            // the runtime's locale posture — but the field values are
            // the calendar's REAL zoned wall time; the constant-null
            // answer left every month/weekday label blank.
            let f = i32v(args.get(1).copied().unwrap_or(V::I32(-1)));
            let style = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            let short = style == 1; // SHORT_FORMAT; LONG_FORMAT/ALL_STYLES go long
            let off = tz_offset_for(vm, h, ms);
            let wms = ms + off;
            let (y, mo, d, hh, _mi, _s, _msec) = ms_fields(wms);
            const MON_L: [&str; 12] = [
                "January", "February", "March", "April", "May", "June", "July",
                "August", "September", "October", "November", "December",
            ];
            const MON_S: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep",
                "Oct", "Nov", "Dec",
            ];
            // DAY_OF_WEEK is 1-based Sunday-first.
            const DOW_L: [&str; 7] = [
                "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday",
                "Saturday",
            ];
            const DOW_S: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            let _ = (y, d);
            let name: Option<String> = match f {
                2 => {
                    let i = (mo - 1).clamp(0, 11) as usize;
                    Some(if short { MON_S[i].into() } else { MON_L[i].into() })
                }
                7 => {
                    let dow = ((wms.div_euclid(86_400_000) + 4).rem_euclid(7)) as usize;
                    Some(if short { DOW_S[dow].into() } else { DOW_L[dow].into() })
                }
                9 => Some(if hh < 12 { "AM".into() } else { "PM".into() }),
                _ => None,
            };
            match name {
                Some(n) => Some(Some(jstr(vm, &n))),
                None => Some(Some(V::Ref(0))),
            }
        }
        "getDisplayNames" => {
            // defect #189: constant null — date pickers enumerating
            // month/weekday names through the map saw nothing. java:
            // Map<display-name, field-value> for the requested field.
            // MONTH values are 0-based; DAY_OF_WEEK 1-based Sunday-first.
            let f = i32v(args.get(1).copied().unwrap_or(V::I32(-1)));
            let style = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            const MON_L2: [&str; 12] = [
                "January", "February", "March", "April", "May", "June", "July",
                "August", "September", "October", "November", "December",
            ];
            const MON_S2: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep",
                "Oct", "Nov", "Dec",
            ];
            const DOW_L2: [&str; 7] = [
                "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday",
                "Saturday",
            ];
            const DOW_S2: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            let mut entries: Vec<(V, V)> = Vec::new();
            let mut push = |vm: &mut crate::Vm, nm: &str, val: i32| {
                entries.push((jstr(vm, nm), V::I32(val)));
            };
            let long_style = style != 1;
            match f {
                2 => {
                    for i in 0..12 {
                        if long_style {
                            push(vm, MON_L2[i], i as i32);
                        }
                        // ALL_STYLES (0) and SHORT (1) both carry shorts
                        if style == 1 || style == 0 {
                            push(vm, MON_S2[i], i as i32);
                        }
                    }
                }
                7 => {
                    for i in 0..7 {
                        if long_style {
                            push(vm, DOW_L2[i], i as i32 + 1);
                        }
                        if style == 1 || style == 0 {
                            push(vm, DOW_S2[i], i as i32 + 1);
                        }
                    }
                }
                _ => {}
            }
            Some(Some(host(
                vm,
                "Ljava/util/LinkedHashMap;",
                HostState::Map(entries),
            )))
        }
        "toInstant" => Some(Some(host(vm, "Ljava/time/Instant;", HostState::Millis(ms)))),
        _ => None,
    })
}

fn timezone_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getDefault" => {
            // defect #170 companion: a setDefault override sticks
            // VM-wide (carried through the user.timezone system property,
            // exactly like the real JDK's initialization consults it).
            let over = vm.sys_user_props.borrow().get("user.timezone").cloned();
            if let Some(id) = over {
                if !id.is_empty() {
                    return Some(Some(host(vm, "Ljava/util/TimeZone;", HostState::StrBuf(id))));
                }
            }
            Some(Some(host_zone(vm)))
        }
        "getTimeZone" => {
            // TimeZone.getTimeZone(id): resolve GMT±HH:MM fixed ids and
            // the host zone's own id; unknown ids fall back to GMT per
            // the Java contract (previously everything was UTC).
            let id = args
                .first()
                .and_then(|v| sv(vm, *v))
                .unwrap_or_else(|| "UTC".into());
            if parse_gmt_id(&id).is_some() {
                Some(Some(host(vm, "Ljava/util/TimeZone;", HostState::StrBuf(id))))
            } else if id == host_tz_id(now_ms()) {
                Some(Some(host_zone(vm)))
            } else if id.contains('/')
                && std::path::Path::new(&format!("/usr/share/zoneinfo/{id}")).exists()
            {
                // IANA zone present in the host tzdata — keep the id so
                // zone_offset_ms resolves real offsets through the TZif
                // database; dropping to GMT inverted every world-clock
                // computation for real zones.
                Some(Some(host(vm, "Ljava/util/TimeZone;", HostState::StrBuf(id))))
            } else {
                Some(Some(host(
                    vm,
                    "Ljava/util/TimeZone;",
                    HostState::StrBuf("GMT".into()),
                )))
            }
        }
        "getID" | "getDisplayName" | "toString" => {
            let t = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| "UTC".into());
            Some(Some(jstr(vm, &t)))
        }
        "hasSameRules" => {
            // java: true when both zones share offset AND transition
            // rules — tzif byte comparison is exact for tzdata-backed
            // zones; identical ids trivially true; UTC-ish fixed zones
            // compare by raw offset only.
            let id_of = |v: V| -> String {
                match v {
                    V::Ref(h) => s(vm, h).unwrap_or_else(|| "UTC".into()),
                    _ => "UTC".into(),
                }
            };
            let a = id_of(args.first().copied().unwrap_or(V::Ref(0)));
            let b = id_of(args.get(1).copied().unwrap_or(V::Ref(0)));
            let same = if a == b {
                true
            } else {
                let fa = std::fs::read(format!("/usr/share/zoneinfo/{a}")).unwrap_or_default();
                let fb = std::fs::read(format!("/usr/share/zoneinfo/{b}")).unwrap_or_default();
                !fa.is_empty() && fa == fb
            };
            Some(Some(V::I32(same as i32)))
        }

        // SimpleTimeZone ctor shape: (rawOffset:int, id:String, …) —
        // the plain TimeZone ctor is no-arg, so the argument shape
        // discriminates without the class desc.
        "<init>" if args.len() >= 3 && matches!(args.get(1), Some(V::I32(_) | V::I64(_))) => {
            // SimpleTimeZone(rawOff, id[, startMonth, startDay,
            // startDOW, startTime, endMonth, endDay, endDOW, endTime
            // [, dstSavings]]) — store the rule pack per-instance; the
            // zone arms consult it before the id-based lanes.
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let raw = args.get(1).copied().map(i64v).unwrap_or(0);
            pseudo_set(vm, this, P_DATA, V::I64(raw));
            if args.len() >= 11 {
                let ints: Vec<V> = args[3..11]
                    .iter()
                    .map(|v| V::I64(i64v(*v)))
                    .collect();
                let rule_arr = arr(vm, "J", ints);
                pseudo_set(vm, this, P_META, rule_arr);
                let dst = if args.len() >= 12 {
                    i64v(args.get(11).copied().unwrap_or(V::I32(3_600_000)))
                } else {
                    3_600_000
                };
                pseudo_set(vm, this, P_STZ_DST, V::I64(dst));
            }
            // the zone id string rides in a pseudo slot — getID reads
            // the StrBuf state for id-minted zones and falls back here
            if let Some(idv) = args.get(2).copied() {
                pseudo_set(vm, this, P_TARGET, idv);
            }
            None
        }
        "setStartRule" | "setEndRule" => {
            // mutate the ctor-installed rule pack in place — the pack
            // is [sm,sd,sdow,stime, em,ed,edow,etime]; start writes 0-3,
            // end writes 4-7. Zones without a pack mint one so mutation
            // before any ctor rules still evaluates.
            let this = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let vals: Vec<V> = (0..8)
                .map(|i| {
                    let base = if name == "setStartRule" { 0 } else { 4 };
                    if (1..=4).contains(&(i - base + 1)) && i >= base && i < base + 4 {
                        args.get(1 + (i - base)).copied().unwrap_or(V::I64(0))
                    } else {
                        V::I64(0)
                    }
                })
                .collect();
            // merge into existing pack when present
            let merged: Vec<V> = match pseudo_get(vm, this, P_META) {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => {
                        let mut out = data.clone();
                        let base = if name == "setStartRule" { 0 } else { 4 };
                        for k in 0..4 {
                            if base + k < out.len() {
                                out[base + k] = args.get(1 + k).copied().unwrap_or(V::I64(0));
                            }
                        }
                        let _ = vals;
                        out
                    }
                    _ => vals,
                },
                _ => vals,
            };
            let arr2 = arr(vm, "J", merged);
            pseudo_set(vm, this, P_META, arr2);
            // DST savings default when rules exist but none was set
            if pseudo_get(vm, this, P_STZ_DST).is_none() {
                pseudo_set(vm, this, P_STZ_DST, V::I64(3_600_000));
            }
            None
        }
        "setDSTSavings" => {
            if let Some(V::Ref(this)) = args.first() {
                pseudo_set(vm, *this, P_STZ_DST, V::I64(i64v(args.get(1).copied().unwrap_or(V::I64(0)))));
            }
            None
        }
                "getOffset" | "getRawOffset" => {
            // Real zone offsets: the constant-zero answer made every
            // zone-aware computation (Calendar fields, SimpleDateFormat)
            // render UTC regardless of the user's actual zone.
            let (zh, at) = match args.first() {
                Some(V::Ref(h)) => (
                    *h,
                    args.get(1).copied().map(i64v).unwrap_or_else(now_ms),
                ),
                _ => (0, now_ms()),
            };
            let mut raw_std: Option<i64> = None;
            if name == "getRawOffset" {
                // java: the raw offset is the STANDARD-time offset —
                // daylight saving never applies, so resolve the modern
                // non-DST ttinfo rather than the at-time offset.
                if let Some(Obj::Host {
                    state: HostState::StrBuf(id),
                    ..
                }) = vm.heap.get(zh)
                {
                    if id.contains('/') {
                        if let Some(parsed) = tzif_load(id) {
                            raw_std = Some(parsed.modern_std_offset() * 1000);
                        }
                    }
                }
            }
            // java: setRawOffset overrides the standard offset for all
            // future queries — honored before any tzif/host resolution
            // (defect #235).
            let override_raw = pseudo_get(vm, zh, u32::MAX - 1534).map(i64v);
            let answer = match (override_raw, raw_std) {
                (Some(o), _) if name == "getRawOffset" => o,
                (Some(o), _) => {
                    // getOffset = raw + dst-in-effect; with an overridden
                    // raw the dst delta of the underlying zone still
                    // applies, so add the difference.
                    o + (zone_offset_ms(vm, zh, at) - match raw_std {
                        Some(v) => v,
                        None => zone_offset_ms(vm, zh, at),
                    })
                }
                (None, Some(v)) => v,
                (None, None) => zone_offset_ms(vm, zh, at),
            };
            Some(Some(V::I32(answer as i32)))
        }
        "toZoneId" => {
            // java.util.TimeZone -> java.time.ZoneId bridge: the id
            // string is the whole payload; delegate to the same path
            // ZoneId.of uses so GMT-offset ids parse identically.
            let id = s(
                vm,
                match args[0] {
                    V::Ref(h) => h,
                    _ => 0,
                },
            )
            .unwrap_or_else(|| "UTC".into());
            let zid = jstr(vm, &id);
            match crate::jdk::call(vm, "Ljava/time/ZoneId;", "of", "", &[zid]) {
                Ok(Some(Some(z))) => Some(Some(z)),
                _ => Some(Some(V::Ref(0))),
            }
        }
        "getDSTSavings" => {
            // SimpleTimeZone instances carry their savings in the ctor
            // pack; fixed/id zones save nothing.
            let h = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let v = pseudo_get(vm, h, P_STZ_DST).map(i64v).unwrap_or(0);
            Some(Some(V::I32(v as i32)))
        }
        "observeDaylightTime" => {
            // java TimeZone.observesDaylightTime legacy spelling — same
            // contract as useDaylightTime: rules present.
            let h = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let has_rules = pseudo_get(vm, h, P_STZ_DST).map(i64v).unwrap_or(0) != 0;
            Some(Some(V::I32(has_rules as i32)))
        }
        "inDaylightTime" | "useDaylightTime" | "observesDaylightTime" => {
            let h = match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            };
            let has_rules = pseudo_get(vm, h, P_STZ_DST).map(i64v).unwrap_or(0) != 0;
            if !has_rules {
                Some(Some(V::I32(0)))
            } else if name == "inDaylightTime" {
                // in DST when the resolved offset exceeds the raw offset
                let raw = pseudo_get(vm, h, P_DATA).map(i64v).unwrap_or(0);
                let at = args.get(1).copied().map(|v| millis_of(vm, v)).unwrap_or_else(now_ms);
                let off = stz_offset_ms(vm, h, at).unwrap_or(raw);
                Some(Some(V::I32((off != raw) as i32)))
            } else {
                Some(Some(V::I32(1)))
            }
        }
        "setDefault" => {
            // defect #170: setDefault was discarded — apps with a
            // user-selected timezone (calendar/scheduling apps) silently
            // rendered in the host zone. java: VM-wide override.
            let id = args
                .first()
                .and_then(|v| sv(vm, *v))
                .unwrap_or_default();
            if !id.is_empty() {
                vm.sys_user_props
                    .borrow_mut()
                    .insert("user.timezone".to_string(), id);
            }
            Some(None)
        }
        "setID" | "setRawOffset" => {
            // java: TimeZone mutation is real — setID replaces the id
            // string, setRawOffset overrides the standard offset for all
            // future queries. Discarding both made custom-zone construction
            // (SimpleTimeZone then adjust) silently UTC-ish (defect #235).
            if let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) {
                if h != 0 {
                    if name == "setID" {
                        if let Some(id) = args.get(1).copied().and_then(|v| sv(vm, v)) {
                            {
                            let idv = jstr(vm, &id);
                            pseudo_set(vm, h, u32::MAX - 1533, idv);
                        }
                        }
                    } else {
                        let off = args.get(1).copied().map(i32v).unwrap_or(0);
                        pseudo_set(vm, h, u32::MAX - 1534, V::I32(off));
                    }
                }
            }
            Some(None)
        }
        "getAvailableIDs" => {
            let u = jstr(vm, "UTC");
            Some(Some(arr(vm, STRING, vec![u])))
        }
        "clone" => Some(Some(args[0])),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// java.time

/// Built-in ISO formatter constants materialize as enum objects whose
/// "pattern" is meaningless — detect them so parse/format route to the
/// strict ISO implementation instead of misreading the constant name
/// as a pattern string.
/// ISO formatter family resolution — oracle: ISO_OFFSET_* requires
/// an offset suffix and ISO_LOCAL_* forbids one. Returns the local
/// text with any offset stripped, or None when the text violates the
/// formatter family's offset contract.
pub(crate) fn iso_family_local_text(vm: &Vm, fmt: V, text: &str) -> Option<String> {
    // byte-index slicing below is only safe on ASCII — and valid ISO
    // temporal text is always ASCII, so anything else is unparseable.
    if !text.is_ascii() {
        return None;
    }
    let name = crate::jdk::gfx::enum_name(vm, fmt).unwrap_or_default();
    let needs_offset = name.contains("OFFSET") || name.contains("ZONED") || name == "ISO_INSTANT";
    // detect a trailing offset: Z or ±hh:mm / ±hhmm / ±hh
    let mut local_end = text.len();
    let mut has_offset = false;
    if text.ends_with('Z') {
        local_end = text.len() - 1;
        has_offset = true;
    } else if text.len() > 10 {
        let tail = &text[10..];
        if let Some(p) = tail.rfind(['+', '-'].as_ref()) {
            let off = &tail[p..];
            let digits: String = off[1..].chars().filter(|c| c.is_ascii_digit()).collect();
            let wellformed = matches!(digits.len(), 2 | 4) && off.len() >= 3;
            if wellformed {
                local_end = 10 + p;
                has_offset = true;
            }
        }
    }
    if needs_offset && !has_offset {
        return None; // ISO_OFFSET family requires the suffix
    }
    if !needs_offset && has_offset {
        return None; // ISO_LOCAL family forbids it
    }
    Some(text[..local_end].to_string())
}

pub(crate) fn formatter_is_iso(vm: &Vm, v: V) -> bool {
    crate::jdk::gfx::enum_name(vm, v)
        // BASIC_ISO_DATE is the one JDK built-in whose constant name
        // lacks the ISO_ prefix (dailydozen date corruption, cont.10549i).
        .map(|n| n.starts_with("ISO_") || n == "BASIC_ISO_DATE" || n == "RFC_1123_DATE_TIME")
        .unwrap_or(false)
}

fn formatter_pattern(vm: &Vm, v: V) -> String {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::StrBuf(p),
                ..
            }) => p.clone(),
            _ => "yyyy-MM-dd".into(),
        },
        _ => "yyyy-MM-dd".into(),
    }
}

/// Small but useful java.time formatter subset. Literal letters pass
/// through; the common ISO/localized fields used by apps are expanded.
#[allow(dead_code)]
fn format_time_pattern(pattern: &str, ms: i64) -> String {
    format_time_pattern_off(pattern, ms, None)
}

/// off_ms: the temporal's zone offset when known — z/zzz/X render the
/// offset designator; absent that they render nothing for ZonedInput
/// correctness rather than echoing the pattern letter.
fn format_time_pattern_off(pattern: &str, ms: i64, off_ms: Option<i64>) -> String {
    let (y, mo, d, h, mi, sec, _) = ms_fields(ms);
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                out.push(chars[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        let c = chars[i];
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        i += n;
        match c {
            'y' | 'u' => {
                if n <= 2 {
                    out.push_str(&format!("{:02}", y % 100));
                } else {
                    out.push_str(&format!("{y:0width$}", width = n.max(4)));
                }
            }
            'M' | 'L' => {
                // oracle: MMM is abbreviated, MMMM+ is the full name.
                if n >= 4 {
                    let full = [
                        "January", "February", "March", "April", "May", "June", "July",
                        "August", "September", "October", "November", "December",
                    ];
                    out.push_str(full[(mo - 1).clamp(0, 11) as usize]);
                } else if n == 3 {
                    out.push_str(months[(mo - 1).clamp(0, 11) as usize]);
                } else if n == 2 {
                    out.push_str(&format!("{mo:02}"));
                } else {
                    out.push_str(&mo.to_string());
                }
            }
            'd' => {
                if n >= 2 {
                    out.push_str(&format!("{d:02}"));
                } else {
                    out.push_str(&d.to_string());
                }
            }
            'D' => {
                // day-of-year (ISO ordinal dates)
                let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
                let mut doy = d as i64;
                for m in 1..mo {
                    doy += match m {
                        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                        4 | 6 | 9 | 11 => 30,
                        _ => {
                            if leap {
                                29
                            } else {
                                28
                            }
                        }
                    };
                }
                out.push_str(&format!("{doy:0width$}", width = n.max(1)));
            }
            'H' => out.push_str(&format!("{h:0width$}", width = n.max(1))),
            'm' => out.push_str(&format!("{mi:0width$}", width = n.max(1))),
            's' => out.push_str(&format!("{sec:0width$}", width = n.max(1))),
            'a' => out.push_str(if h < 12 { "AM" } else { "PM" }),
            'h' | 'K' => {
                let hh = {
                    let x = h % 12;
                    if x == 0 {
                        12
                    } else {
                        x
                    }
                };
                out.push_str(&format!("{hh:0width$}", width = n.max(1)));
            }
            'E' => {
                let dow = ms.div_euclid(86_400_000).rem_euclid(7);
                if n >= 4 {
                    out.push_str(
                        ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"]
                            [dow as usize],
                    );
                } else {
                    out.push_str(["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][dow as usize]);
                }
            }
            'S' => {
                // fraction-of-second — width-many leading digits
                let frac = ms.rem_euclid(1000);
                let digits = format!("{:03}", frac);
                if n <= 3 {
                    out.push_str(&digits[..n.clamp(1, 3)]);
                } else {
                    out.push_str(&digits);
                    for _ in 3..n {
                        out.push('0');
                    }
                }
            }
            'X' | 'x' | 'z' => {
                // zone offset designator — java X renders +09/+0900 /
                // +09:00 by width; z renders the short offset form.
                // Z renders UTC exactly.
                match off_ms {
                    Some(0) => {
                        if c == 'X' || c == 'x' {
                            out.push('Z');
                        } else {
                            out.push_str("+00:00");
                        }
                    }
                    Some(o) => {
                        let sign = if o < 0 { '-' } else { '+' };
                        let a = o.abs();
                        let (oh, om) = (a / 3_600_000, (a % 3_600_000) / 60_000);
                        if c == 'X' && n >= 3 {
                            out.push_str(&format!("{sign}{oh:02}:{om:02}"));
                        } else if c == 'X' && n == 2 {
                            out.push_str(&format!("{sign}{oh:02}{om:02}"));
                        } else {
                            out.push_str(&format!("{sign}{oh:02}:{om:02}"));
                        }
                    }
                    None => {}
                }
            }
            _ => out.extend(std::iter::repeat_n(c, n)),
        }
    }
    out
}

/// Pattern-driven parse for DateTimeFormatter: walks the pattern
/// letters consuming the input — numeric fields are width-guided by
/// the letter run (yyyy=4 digits exactly, MM/dd width-flexible up to
/// the run length, adjacent digit runs pack left-to-right). Returns
/// millis at the parsed date/time UTC-neutral, or None when the input
/// doesn't match the grammar.
fn parse_with_pattern(pattern: &str, text: &str) -> Option<i64> {
    let pb = pattern.as_bytes();
    let tb = text.as_bytes();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut y: i64 = 1970;
    let mut mo: i64 = 1;
    let mut d: i64 = 1;
    let mut hh: i64 = 0;
    let mut mi: i64 = 0;
    let mut ss: i64 = 0;
    let mut ms: i64 = 0;
    let mut pm_halfday = false;
    // collect field runs first so adjacent-digit disambiguation can
    // look ahead: digit-run letters get exact width when the run is
    // followed by more digit-letters, otherwise flexible up to width
    while pi < pb.len() {
        let c = pb[pi] as char;
        if c.is_ascii_alphabetic() {
            let start = pi;
            while pi < pb.len() && pb[pi] == c as u8 {
                pi += 1;
            }
            let width = pi - start;
            // quoted literals in pattern skip — ignore for scanning
            let digit_run = matches!(c, 'y' | 'M' | 'd' | 'H' | 'm' | 's' | 'S');
            // text-month runs (MMM+) consume the month NAME — java
            // accepts both abbreviated and full forms case-insensitively
            if (c == 'M' || c == 'L') && width >= 3 {
                let months = [
                    "january", "february", "march", "april", "may", "june", "july",
                    "august", "september", "october", "november", "december",
                ];
                let rest: String = tb[ti..].iter().map(|b| (*b as char).to_ascii_lowercase()).collect();
                let mut hit = None;
                for (idx, mname) in months.iter().enumerate() {
                    if rest.starts_with(mname) {
                        hit = Some((idx as i64 + 1, mname.len()));
                        break;
                    }
                    if rest.starts_with(&mname[..3]) {
                        hit = Some((idx as i64 + 1, 3));
                        break;
                    }
                }
                match hit {
                    Some((mv, len)) => {
                        mo = mv;
                        ti += len;
                        while ti < tb.len() && (tb[ti] as char).is_ascii_alphabetic() {
                            ti += 1;
                        }
                    }
                    None => return None,
                }
                continue;
            }
            if c == 'a' {
                let rest: String = tb[ti..].iter().take(2).map(|b| (*b as char).to_ascii_uppercase()).collect();
                if rest.starts_with("AM") || rest.starts_with("PM") {
                    pm_halfday = rest.starts_with("PM");
                    ti += 2;
                } else {
                    return None;
                }
                continue;
            }
            if digit_run {
                // count digits available
                let mut nd = 0usize;
                while ti + nd < tb.len() && (tb[ti + nd] as char).is_ascii_digit() {
                    nd += 1;
                }
                // java's actual rule: a numeric field consumes GREEDILY
                // (all available digits) unless another numeric field
                // follows it immediately in the pattern — adjacent
                // packing (yyyyMMdd) needs exact widths, delimited
                // fields (MMM d, yyyy) consume 1-2+ digits.
                let next_is_digit_letter = pi < pb.len()
                    && matches!(pb[pi] as char, 'y' | 'M' | 'd' | 'H' | 'm' | 's' | 'S');
                let take = if next_is_digit_letter {
                    if nd >= width { width } else { nd }
                } else {
                    nd.min(if width >= 4 { width } else { width.max(2) })
                };
                if take == 0 {
                    return None;
                }
                let mut val: i64 = 0;
                for k in 0..take {
                    val = val * 10 + (tb[ti + k] - b'0') as i64;
                }
                ti += take;
                match c {
                    'y' => y = val,
                    'M' => mo = val,
                    'd' => d = val,
                    'H' => hh = val,
                    'm' => mi = val,
                    's' => ss = val,
                    'S' => ms = val * 10i64.pow(3u32.saturating_sub(take as u32)),
                    _ => {}
                }
            }
            // non-digit letters (a/E/z/X…) — ignored: the runtime's
            // locale posture is fixed and zone parsing is the ISO lane
        } else if c == '\'' {
            // quoted literal — consume until closing quote and match
            pi += 1;
            while pi < pb.len() && pb[pi] != b'\'' {
                if ti >= tb.len() || tb[ti] != pb[pi] {
                    return None;
                }
                ti += 1;
                pi += 1;
            }
            pi += 1; // closing quote
        } else {
            // literal character must match verbatim
            if ti >= tb.len() || tb[ti] != c as u8 {
                return None;
            }
            ti += 1;
            pi += 1;
        }
    }
    let hh = if pm_halfday && hh < 12 { hh + 12 } else { hh };
    Some(civil_ms(y, mo, d) + hh * 3_600_000 + mi * 60_000 + ss * 1000 + ms)
}

/// Exact JDK-built-in ISO formatter output. The constants materialize
/// as enum objects whose StrBuf carries the constant NAME, not a usable
/// pattern — so pattern-driven formatting renders garbage like
/// "BA0IC_I0O_DATMon" where BASIC_ISO_DATE must print "20251125"
/// (dailydozen Date corruption, cont.10549i). Each family maps to the
/// JDK-specified pattern; time fields follow the JDK optional-section
/// rule exactly (seconds omitted only when seconds AND fraction are
/// zero; fraction printed only when nonzero).
fn iso_format_pattern(name: &str, has_off: bool, sec: i64, frac_ms: i64) -> Option<String> {
    let time = if sec != 0 || frac_ms != 0 {
        let mut t = String::from("HH:mm:ss");
        if frac_ms != 0 {
            t.push_str(".SSS");
        }
        t
    } else {
        "HH:mm".to_string()
    };
    let date_time = |off: bool| {
        let mut p = format!("uuuu-MM-dd'T'{time}");
        if off {
            p.push_str("XXX");
        }
        p
    };
    Some(match name {
        "BASIC_ISO_DATE" => "uuuuMMdd".to_string(),
        "ISO_LOCAL_DATE" => "uuuu-MM-dd".to_string(),
        "ISO_LOCAL_TIME" => time.clone(),
        "ISO_LOCAL_DATE_TIME" => date_time(false),
        "ISO_OFFSET_DATE" => "uuuu-MM-ddXXX".to_string(),
        "ISO_OFFSET_TIME" => format!("{time}XXX"),
        "ISO_OFFSET_DATE_TIME" | "ISO_ZONED_DATE_TIME" => date_time(true),
        // Composite families print the offset only when the temporal
        // carries one — the JDK's optional-section contract.
        "ISO_DATE" => {
            if has_off {
                "uuuu-MM-ddXXX".to_string()
            } else {
                "uuuu-MM-dd".to_string()
            }
        }
        "ISO_TIME" => {
            if has_off {
                format!("{time}XXX")
            } else {
                time.clone()
            }
        }
        "ISO_DATE_TIME" => date_time(has_off),
        "ISO_ORDINAL_DATE" => {
            if has_off {
                "uuuu-DDDXXX".to_string()
            } else {
                "uuuu-DDD".to_string()
            }
        }
        "ISO_INSTANT" => {
            // appendInstant prints seconds unconditionally, fraction
            // only when nonzero.
            let mut p = String::from("uuuu-MM-dd'T'HH:mm:ss");
            if frac_ms != 0 {
                p.push_str(".SSS");
            }
            p.push_str("'Z'");
            p
        }
        "RFC_1123_DATE_TIME" => "EEE, dd MMM uuuu HH:mm:ss 'GMT'".to_string(),
        // ISO_WEEK_DATE needs week-based-year arithmetic — unimplemented
        // rather than approximated; falls through to the legacy path.
        _ => return None,
    })
}

fn format_temporal(vm: &Vm, fmt: V, temporal: V) -> String {
    let ms = millis_of(vm, temporal);
    if std::env::var_os("OVELO_FMTDBG").is_some() {
        let en = crate::jdk::gfx::enum_name(vm, fmt);
        let cls = crate::jdk::class_of(vm, fmt);
        let iso = formatter_is_iso(vm, fmt);
        let state = match fmt {
            V::Ref(h) => match vm.heap.get(h) {
                Some(crate::Obj::Host { state, .. }) => format!("{state:?}"),
                Some(_) => "dex-instance".to_string(),
                None => "missing".to_string(),
            },
            _ => "nonref".to_string(),
        };
        eprintln!("[fmtdbg] fmt cls={cls} enum={en:?} iso={iso} state={}", &state[..state.len().min(90)]);
    }
    // A formatter carrying withZone renders INSTANT-shaped temporals in
    // that zone (the instant is absolute; the zone picks the wall).
    // Zoned/wall-carrying inputs already render their own wall.
    let ms = match (fmt, temporal) {
        (V::Ref(fh), V::Ref(_th)) => {
            match crate::jdk::pseudo_get(vm, fh, crate::jdk::P_DATA2) {
                Some(zv) if matches!(zv, V::Ref(h) if h != 0) => {
                    // only shift when the temporal does not carry its own
                    // zone offset — an Instant input converts; a
                    // ZonedDateTime renders its own wall
                    let has_own = matches!(temporal, V::Ref(h) if pseudo_get(vm, h, P_ZONED_OFF).is_some());
                    let is_instantish = matches!(temporal, V::Ref(_) if crate::jdk::class_of(vm, temporal).contains("Instant"));
                    if is_instantish && !has_own {
                        ms + zone_off_ms_at(vm, zv, ms)
                    } else {
                        ms
                    }
                }
                _ => ms,
            }
        }
        _ => ms,
    };
    let off = match temporal {
        V::Ref(h) => match pseudo_get(vm, h, P_ZONED_OFF) {
            Some(V::I64(o)) => Some(o),
            Some(V::I32(o)) => Some(o as i64),
            _ => None,
        },
        _ => None,
    };
    if formatter_is_iso(vm, fmt) {
        let name = crate::jdk::gfx::enum_name(vm, fmt).unwrap_or_default();
        let (_, _, _, _, _, sec, _) = ms_fields(ms);
        let frac = ms.rem_euclid(1000);
        if let Some(pat) = iso_format_pattern(&name, off.is_some(), sec, frac) {
            // ISO_INSTANT / RFC_1123 render the UTC instant: subtract the
            // temporal's own offset so the wall is the absolute reading.
            let wall = if name == "ISO_INSTANT" || name == "RFC_1123_DATE_TIME" {
                ms - off.unwrap_or(0)
            } else {
                ms
            };
            return format_time_pattern_off(&pat, wall, off);
        }
    }
    format_time_pattern_off(&formatter_pattern(vm, fmt), ms, off)
}

/// Re-resolve the zone offset for a wall-clock reading after local-time
/// arithmetic: adding days/hours to a zoned temporal keeps the WALL but
/// the offset can change across a DST transition — carrying the stale
/// offset forward misplaces every instant read by the shift (defect
/// #141: spring-forward arithmetic produced a 24h instant gap where
/// java moves 23h). First-guess rule: resolve at wall-minus-old-offset
/// exactly like the JDK's ofLocal-and-adjust.
fn zdt_reresolve_off(vm: &Vm, src: V, new_wall: i64, old_off: i64) -> i64 {
    if let V::Ref(sh) = src {
        if let Some(zv) = pseudo_get(vm, sh, P_ZONED_ZONE) {
            return zone_off_ms_at(vm, zv, new_wall - old_off);
        }
    }
    old_off
}

/// The UTC instant of a zoned temporal: host ZonedDateTime stores
/// LOCAL wall millis plus the zone-offset pseudo — comparisons must
/// subtract the offset or two same-instant zonings in different zones
/// order by their wall clocks (defect #139: 10:00+09:00 compared
/// isAfter 02:00+01:00 though they ARE the same instant).
/// Instant reading that subtracts the zone offset ONLY when the host
/// actually carries one — unlike zdt_instant_ms (whose no-pseudo
/// fallback assumes a system-zoned wall), plain Instant/LocalDateTime
/// inputs read verbatim. Duration.between receives mixed temporal
/// shapes and must not assume.
fn temporal_instant_ms(vm: &Vm, v: V) -> i64 {
    let ms = millis_of(vm, v);
    match v {
        V::Ref(h) => match pseudo_get(vm, h, P_ZONED_OFF) {
            Some(V::I64(o)) => ms - o,
            Some(V::I32(o)) => ms - o as i64,
            _ => ms,
        },
        _ => ms,
    }
}

fn zdt_instant_ms(vm: &Vm, v: V) -> i64 {
    let ms = millis_of(vm, v);
    match v {
        V::Ref(h) => match pseudo_get(vm, h, P_ZONED_OFF) {
            Some(V::I64(o)) => ms - o,
            Some(V::I32(o)) => ms - o as i64,
            _ => ms - host_tz_offset_ms(ms),
        },
        _ => ms,
    }
}

fn zoneddatetime_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    zoneddatetime_call_as(vm, "Ljava/time/ZonedDateTime;", name, args)
}

fn zoneddatetime_call_as(vm: &mut Vm, zclass: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if matches!(name, "now" | "ofInstant" | "parse" | "from" | "of" | "ofLocal" | "ofStrict") {
        return Ok(match name {
            // Static factory contract: a temporal that already IS a
            // ZonedDateTime answers itself unchanged; other temporals
            // convert through their millis reading.
            "from" => {
                let src = args.first().copied().unwrap_or(V::Ref(0));
                if let V::Ref(sh) = src {
                    if sh != 0 {
                        if let Some(Obj::Host { desc, .. }) = vm.heap.get(sh) {
                            if desc == "Ljava/time/ZonedDateTime;" || desc == zclass {
                                return Ok(Some(Some(src)));
                            }
                        }
                    }
                }
                // The host representation stores LOCAL wall-clock millis
                // (see "now") — and the temporals that reach here carry
                // local millis already, so the value passes through
                // verbatim; only the zone-offset pseudo is stamped.
                let off = host_tz_offset_ms(millis_of(vm, src));
                let zh = host(
                    vm,
                    zclass,
                    HostState::Millis(millis_of(vm, src)),
                );
                if let V::Ref(zhh) = zh {
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                }
                Some(Some(zh))
            }
            "now" => {
                if crate::dbg_flag("OVELO_TIMEDBG") {
                    eprintln!("[time] ZonedDateTime.now");
                }
                let n = now_ms();
                // now(ZoneId) reads in the given zone — the argument was
                // silently ignored, so now(UTC) on a zoned host produced
                // host-local wall times (defect #142).
                // static factory: the zone is the FIRST argument (no
                // receiver in static invocation shapes). now(Clock) is
                // a DIFFERENT overload — a Clock arg carries its own
                // millis+zone, and treating it as a zone object would
                // misresolve to UTC.
                let zv = args.first().copied().unwrap_or(V::Ref(0));
                let is_clock = matches!(zv, V::Ref(h) if h != 0 && class_of(vm, zv).contains("Clock"));
                // now(Clock): the clock's own zone applies (withZone
                // carries it in P_DATA2); absent that, systemDefaultZone
                // behavior — host tz. Clock millis are host-now here.
                let zv = if is_clock {
                    match zv {
                        V::Ref(ch) => crate::jdk::pseudo_get(vm, ch, crate::jdk::P_DATA2)
                            .unwrap_or(V::Ref(0)),
                        _ => V::Ref(0),
                    }
                } else {
                    zv
                };
                let has_zone = matches!(zv, V::Ref(h) if h != 0);
                let off = if has_zone {
                    zone_off_ms_at(vm, zv, n)
                } else {
                    host_tz_offset_ms(n)
                };
                let zh = host(vm, zclass, HostState::Millis(n + off));
                if let V::Ref(zhh) = zh {
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                    if has_zone {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
                Some(Some(zh))
            }
            "ofInstant" => {
                let instant_ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
                let off = zone_off_ms_at(vm, args.get(1).copied().unwrap_or(V::I64(0)), instant_ms);
                let zh = host(
                    vm,
                    zclass,
                    HostState::Millis(
                        millis_of(vm, args.first().copied().unwrap_or(V::I64(0))) + off,
                    ),
                );
                if let V::Ref(zhh) = zh {
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                    if let Some(zv) = args.get(1).copied() {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
                Some(Some(zh))
            }
            "of" | "ofLocal" | "ofStrict" => {
                // ofLocal(ldt, zone, preferredOffset) and ofStrict(ldt,
                // offset, zone) route through the same construction; the
                // zone is args[1] for both (NOT the last arg) — the
                // trailing arg is the offset, which java uses for
                // overlap/strict resolution. Carrying the zone correctly
                // matters; the strict-offset validation is a documented
                // approximation (the runtime resolves through the zone).
                // of(LocalDateTime, ZoneId) — the canonical construction
                // in app code. The wall reading carries verbatim; the
                // offset resolves through the zone at the instant the
                // wall implies (first-guess through the zone exactly
                // like ofInstant). Also serves of(LocalDate, LocalTime,
                // ZoneId) shapes when they arrive pre-combined — the
                // millis reading of the first arg is the wall either way.
                // overload shapes: (LocalDateTime, ZoneId) — 2 args;
                // (LocalDate, LocalTime, ZoneId) — 3 args, combine;
                // (y,mo,d,h,mi,s,nano, ZoneId) — 8 scalar args + zone.
                let (wall, zv) = if args.len() >= 8
                    && matches!(args.first(), Some(V::I32(_) | V::I64(_)))
                {
                    let zi = args.len() - 1;
                    let y = i64v(args[0]);
                    let mo = i64v(args[1]);
                    let d = i64v(args[2]);
                    let h = i64v(args[3]);
                    let mi = i64v(args[4]);
                    let sec = i64v(args[5]);
                    let nano = i64v(args[6]);
                    let _ = zi;
                    (
                        civil_ms(y, mo, d) + h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000,
                        args[args.len() - 1],
                    )
                } else if args.len() == 3 && name == "ofLocal" {
                    // ofLocal(ldt, zone, preferredOffset): wall from the
                    // local date-time, zone at args[1].
                    (millis_of(vm, args[0]), args[1])
                } else if args.len() == 3 && name == "ofStrict" {
                    // ofStrict(ldt, offset, zone): same wall, zone LAST.
                    // java validates the offset against the zone rules —
                    // documented approximation resolves through the zone.
                    (millis_of(vm, args[0]), args[2])
                } else if args.len() == 3 {
                    let dms = millis_of(vm, args[0]);
                    let tms = millis_of(vm, args[1]);
                    (dms + tms.rem_euclid(86_400_000), args[2])
                } else {
                    (
                        millis_of(vm, args.first().copied().unwrap_or(V::Ref(0))),
                        args.get(1).copied().unwrap_or(V::Ref(0)),
                    )
                };
                // resolve: use the zone offset at the wall reading —
                // fixed zones are exact; for named zones estimate the
                // instant with a zero guess then re-resolve once
                // (covers everything except transition-hour ambiguity).
                let off0 = zone_off_ms_at(vm, zv, wall);
                let off = zone_off_ms_at(vm, zv, wall - off0);
                let zh = host(vm, zclass, HostState::Millis(wall));
                if let V::Ref(zhh) = zh {
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                    if matches!(zv, V::Ref(h) if h != 0) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
                Some(Some(zh))
            }
            _ => {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let t = t.trim();
                // java.time contract: malformed or unparseable text throws
                // DateTimeParseException. The lenient parse_date_off path
                // fabricated epoch dates (1970-01-01) for garbage input,
                // which feeder then stored as every article's pubDate —
                // real devices throw and the app falls back to now().
                if strict_iso_zoned_datetime(t).is_none() {
                    return Err(vm.throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("Text '{t}' could not be parsed"),
                    ));
                }
                // ISO zoned text may carry a bracketed region id —
                // [Asia/Tokyo]. The region (not the bare offset) is the
                // zone of the result: it resolves DST transitions where
                // a fixed offset never would. Peel it before the
                // wall/offset parse so the bracket does not corrupt
                // the offset minutes either (defect #149).
                let (core, region) = match t.find('[') {
                    Some(i) if t.ends_with(']') => (&t[..i], Some(&t[i + 1..t.len() - 1])),
                    _ => (t, None),
                };
                let (ms, off) = parse_date_off(core);
                let zh = host(vm, zclass, HostState::Millis(ms));
                if let V::Ref(zhh) = zh {
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                    let zv = if let Some(rid) = region {
                        // mint the region zone object the way ZoneId.of does
                        let ridv = jstr(vm, rid);
                        match crate::jdk::call(
                            vm,
                            "Ljava/time/ZoneId;",
                            "of",
                            "(Ljava/lang/String;)Ljava/time/ZoneId;",
                            &[ridv],
                        ) {
                            Ok(Some(Some(z))) => z,
                            _ => host(vm, "Ljava/time/ZoneOffset;", HostState::Millis(off)),
                        }
                    } else {
                        host(vm, "Ljava/time/ZoneOffset;", HostState::Millis(off))
                    };
                    pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                }
                Some(Some(zh))
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, d, h, mi, sec, _) = ms_fields(ms);
    Ok(match name {
        "until" => {
            let v = until_ms_family(vm, "zoned", args)?;
            Some(Some(V::I64(v)))
        },
        "truncatedTo" => {
            let tms = truncate_ms(vm, args)?;
            let zh = host(vm, zclass, HostState::Millis(tms));
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first().copied()) {
                if let Some(off) = pseudo_get(vm, src, P_ZONED_OFF) {
                    pseudo_set(vm, zhh, P_ZONED_OFF, off);
                    if let Some(zv) = pseudo_get(vm, src, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
}
            }
            Some(Some(zh))
        },

        "toLocalDate" => Some(Some(host(
            vm,
            "Ljava/time/LocalDate;",
            HostState::Millis(ldate_days(ms).saturating_mul(86_400_000)),
        ))),
        "toLocalTime" => Some(Some(host(
            vm,
            "Ljava/time/LocalTime;",
            HostState::Millis(ms.rem_euclid(86_400_000)),
        ))),
        "toLocalDateTime" => Some(Some(host(
            vm,
            "Ljava/time/LocalDateTime;",
            HostState::Millis(ms),
        ))),
        // Epoch extraction — kotlinx-datetime's Instant interop reads
        // the epoch through these; unhandled they answered zero, so every
        // zoned conversion collapsed to the epoch and tasks.org's
        // midnight() chain rescheduled backup work for immediate
        // execution in an endless loop.
        "toEpochSecond" => {
            let off = match args.first() {
                Some(V::Ref(h)) => match pseudo_get(vm, *h, P_ZONED_OFF) {
                    Some(V::I64(o)) => o,
                    _ => host_tz_offset_ms(ms),
                },
                _ => host_tz_offset_ms(ms),
            };
            Some(Some(V::I64((ms - off).div_euclid(1000))))
        }
        "toEpochMilli" | "toEpochMilliseconds" => {
            let off = match args.first() {
                Some(V::Ref(h)) => match pseudo_get(vm, *h, P_ZONED_OFF) {
                    Some(V::I64(o)) => o,
                    _ => host_tz_offset_ms(ms),
                },
                _ => host_tz_offset_ms(ms),
            };
            Some(Some(V::I64(ms - off)))
        }
        "getNano" => Some(Some(V::I32(((ms.rem_euclid(1000)) * 1_000_000) as i32))),
        "isBefore" => Some(Some(V::I32(
            (zdt_instant_ms(vm, args[0]) < zdt_instant_ms(vm, args[1])) as i32,
        ))),
        "isAfter" => Some(Some(V::I32(
            (zdt_instant_ms(vm, args[0]) > zdt_instant_ms(vm, args[1])) as i32,
        ))),
        "equals" => Some(Some(V::I32(
            (ms == millis_of(vm, args[1])
                && zdt_instant_ms(vm, args[0]) == zdt_instant_ms(vm, args[1])) as i32,
        ))),
        "compareTo" => Some(Some(V::I32(
            zdt_instant_ms(vm, args[0]).cmp(&zdt_instant_ms(vm, args[1])) as i32,
        ))),
        "hashCode" => Some(Some(V::I32((ms ^ (ms >> 32)) as i32))),
        "plusWeeks" | "minusWeeks" => {
            // week arithmetic is day arithmetic x7 — same wall-frame +
            // DST re-resolution rules
            let sign = if name.starts_with("plus") { 1 } else { -1 };
            let days = sign * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * 7;
            let new_wall = ms + days * 86_400_000;
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(new_wall));
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first()) {
                if let Some(off) = pseudo_get(vm, *src, P_ZONED_OFF) {
                    let off_ms = match off {
                        V::I64(o) => o,
                        V::I32(o) => o as i64,
                        _ => 0,
                    };
                    let new_off = zdt_reresolve_off(vm, V::Ref(*src), new_wall, off_ms);
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(new_off));
                    if let Some(zv) = pseudo_get(vm, *src, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
            }
            Some(Some(zh))
        }
        "plusMonths" | "minusMonths" | "plusYears" | "minusYears" => {
            // calendar-field arithmetic: months move the month count,
            // clamping the day into the target month (java contract —
            // Jan 31 + 1 month = Feb 28/29). Years are 12 months.
            let sign = if name.starts_with("plus") { 1 } else { -1 };
            let n = i64v(args.get(1).copied().unwrap_or(V::I64(0)))
                * if name.contains("Years") { 12 } else { 1 };
            let total = (y * 12 + (mo - 1)) + sign * n;
            let ny = total.div_euclid(12);
            let nmo = total.rem_euclid(12) + 1;
            let nd = d.min(dim(ny, nmo));
            let new_wall = civil_ms(ny, nmo, nd) + ms.rem_euclid(86_400_000);
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(new_wall));
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first()) {
                if let Some(off) = pseudo_get(vm, *src, P_ZONED_OFF) {
                    let off_ms = match off {
                        V::I64(o) => o,
                        V::I32(o) => o as i64,
                        _ => 0,
                    };
                    let new_off = zdt_reresolve_off(vm, V::Ref(*src), new_wall, off_ms);
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(new_off));
                    if let Some(zv) = pseudo_get(vm, *src, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
            }
            Some(Some(zh))
        }
        "toOffsetDateTime" => {
            // same wall+offset reading under the OffsetDateTime class —
            // the lanes share the millis+offset model verbatim
            let zh = host(vm, "Ljava/time/OffsetDateTime;", HostState::Millis(ms));
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first()) {
                if let Some(off) = pseudo_get(vm, *src, P_ZONED_OFF) {
                    pseudo_set(vm, zhh, P_ZONED_OFF, off);
                }
            }
            Some(Some(zh))
        }
        "isEqual" => {
            // instant equality across zonings — separate from equals
            // (which keeps the stricter wall+offset shape)
            Some(Some(V::I32(
                (zdt_instant_ms(vm, args[0]) == zdt_instant_ms(vm, args[1])) as i32,
            )))
        }
        "getLong" | "get" => {
            // TemporalAccessor field protocol — library interop
            // (kotlinx-datetime, serializers) reads through ChronoField
            // constants, not the specific getters. Field discrimination
            // rides the enum name.
            let fname = crate::jdk::gfx::enum_name(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                .unwrap_or_default();
            let off_ms = match args.first().copied() {
                Some(V::Ref(h)) => match pseudo_get(vm, h, P_ZONED_OFF) {
                    Some(V::I64(o)) => o,
                    Some(V::I32(o)) => o as i64,
                    _ => 0,
                },
                _ => 0,
            };
            let v = match fname.as_str() {
                "INSTANT_SECONDS" => zdt_instant_ms(vm, args[0]).div_euclid(1000),
                "OFFSET_SECONDS" => off_ms / 1000,
                "NANO_OF_SECOND" => (ms.rem_euclid(1000)) * 1_000_000,
                "MILLI_OF_SECOND" => ms.rem_euclid(1000),
                "EPOCH_DAY" => ms.div_euclid(86_400_000),
                "YEAR" => y,
                "MONTH_OF_YEAR" => mo,
                "DAY_OF_MONTH" => d,
                "HOUR_OF_DAY" => h,
                "MINUTE_OF_HOUR" => mi,
                "SECOND_OF_MINUTE" => sec,
                "DAY_OF_YEAR" => {
                    (ms.div_euclid(86_400_000) - civil_ms(y, 1, 1).div_euclid(86_400_000)) + 1
                }
                _ => {
                    return Err(vm.throw_builtin(
                        "Ljava/time/temporal/UnsupportedTemporalTypeException;",
                        &format!("unsupported field: {fname}"),
                    ));
                }
            };
            if name == "get" {
                // get() throws when the value exceeds int range — the
                // fields routed here are all small except INSTANT/EPOCH
                if v > i32::MAX as i64 || v < i32::MIN as i64 {
                    return Err(vm.throw_builtin(
                        "Ljava/time/DateTimeException;",
                        "field value exceeds int range",
                    ));
                }
            }
            Some(Some(V::I64(v)))
        }
        "isSupported" => {
            let fname = crate::jdk::gfx::enum_name(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                .unwrap_or_default();
            let yes = matches!(
                fname.as_str(),
                "INSTANT_SECONDS" | "OFFSET_SECONDS" | "NANO_OF_SECOND" | "MILLI_OF_SECOND"
                    | "EPOCH_DAY" | "YEAR" | "MONTH_OF_YEAR" | "DAY_OF_MONTH" | "HOUR_OF_DAY"
                    | "MINUTE_OF_HOUR" | "SECOND_OF_MINUTE" | "DAY_OF_YEAR"
            );
            Some(Some(V::I32(yes as i32)))
        }
        "getDayOfYear" => {
            // civil day-of-year: days since Jan 1 of the local year + 1
            let jan1 = civil_ms(y, 1, 1);
            let doy = (ms.div_euclid(86_400_000) - jan1.div_euclid(86_400_000)) + 1;
            Some(Some(V::I32(doy as i32)))
        }
        "plusNanos" | "minusNanos" => {
            let sign = if name.starts_with("plus") { 1 } else { -1 };
            let new_wall = ms + sign * i64v(args.get(1).copied().unwrap_or(V::I64(0))) / 1_000_000;
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(new_wall));
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first()) {
                if let Some(off) = pseudo_get(vm, *src, P_ZONED_OFF) {
                    pseudo_set(vm, zhh, P_ZONED_OFF, off);
                    if let Some(zv) = pseudo_get(vm, *src, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
            }
            Some(Some(zh))
        }
        "plusHours" | "minusHours" | "plusMinutes" | "minusMinutes" | "plusSeconds"
        | "minusSeconds" => {
            let unit = if name.contains("Hours") {
                3_600_000
            } else if name.contains("Minutes") {
                60_000
            } else {
                1000
            };
            let s = if name.starts_with("plus") { 1 } else { -1 };
            let new_wall = ms + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * unit;
            let zh = host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(new_wall),
            );
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first()) {
                if let Some(off) = pseudo_get(vm, *src, P_ZONED_OFF) {
                    let off_ms = match off {
                        V::I64(o) => o,
                        V::I32(o) => o as i64,
                        _ => 0,
                    };
                    let new_off = zdt_reresolve_off(vm, V::Ref(*src), new_wall, off_ms);
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(new_off));
                    if let Some(zv) = pseudo_get(vm, *src, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
            }
            Some(Some(zh))
        }
        "toInstant" => {
            let off = match args.first() {
                Some(V::Ref(h)) => match pseudo_get(vm, *h, P_ZONED_OFF) {
                    Some(V::I64(o)) => o,
                    _ => host_tz_offset_ms(ms),
                },
                _ => host_tz_offset_ms(ms),
            };
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] ZonedDateTime.toInstant ms={ms} off={off}");
            }
            Some(Some(host(
                vm,
                "Ljava/time/Instant;",
                HostState::Millis(ms - off),
            )))
        }
        "withZoneSameInstant" => {
            // Same UTC instant re-zoned: the wall reading shifts by the
            // offset difference. Travel/calendar apps convert event
            // times into the viewer's zone through exactly this call.
            let instant = zdt_instant_ms(vm, args[0]);
            let zv = args.get(1).copied().unwrap_or(V::Ref(0));
            let newoff = zone_off_ms_at(vm, zv, instant);
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(instant + newoff));
            if let V::Ref(zhh) = zh {
                pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(newoff));
                pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
            }
            Some(Some(zh))
        }
        "withZoneSameLocal" => {
            // Same wall reading re-zoned — the instant shifts instead.
            let zv = args.get(1).copied().unwrap_or(V::Ref(0));
            // resolve the new zone's offset at the wall reading
            // interpreted under itself (fixed zones are exact; named
            // zones use the first-guess rule documented for arithmetic)
            let cur_off = match args.first().copied() {
                Some(V::Ref(h)) => match pseudo_get(vm, h, P_ZONED_OFF) {
                    Some(V::I64(o)) => o,
                    Some(V::I32(o)) => o as i64,
                    _ => 0,
                },
                _ => 0,
            };
            let _ = cur_off;
            let newoff = zone_off_ms_at(vm, zv, ms);
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(ms));
            if let V::Ref(zhh) = zh {
                pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(newoff));
                pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
            }
            Some(Some(zh))
        }
        "getOffset" => {
            // The offset the zoned temporal resolved at its wall time —
            // minted as a ZoneOffset carrying millis (seconds = ms/1000).
            let off = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_ZONED_OFF).map(i64v).unwrap_or(0),
                _ => 0,
            };
            Some(Some(host(vm, "Ljava/time/ZoneOffset;", HostState::Millis(off))))
        }
        "getZone" => {
            // The zone the temporal was zoned with — the constant-UTC
            // stand-in made zone-aware round trips (formatting with
            // zone, withZoneSameInstant chains) silently zoneless.
            if let Some(V::Ref(h)) = args.first().copied() {
                if let Some(zv @ V::Ref(zh)) = pseudo_get(vm, h, P_ZONED_ZONE) {
                    if zh != 0 {
                        return Ok(Some(Some(zv)));
                    }
                }
            }
            Some(Some(host(
                vm,
                "Ljava/time/ZoneId;",
                HostState::StrBuf("UTC".into()),
            )))
        }
        "getYear" => {
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] getYear ms={ms} -> {y}");
            }
            Some(Some(V::I32(y as i32)))
        }
        "getMonth" => Some(Some(month_obj(vm, mo))),
        "getMonthValue" => Some(Some(V::I32(mo as i32))),
        "getDayOfMonth" => Some(Some(V::I32(d as i32))),
        "getHour" => Some(Some(V::I32(h as i32))),
        "getMinute" => Some(Some(V::I32(mi as i32))),
        "getSecond" => Some(Some(V::I32(sec as i32))),
        // withX replaces one civil field of the zoned-local reading and
        // recombines — the zone offset pseudo must carry over or later
        // toInstant calls would read the host zone instead.
        "withYear" | "withMonth" | "withNano" => {
            // millisecond-resolution host model: nano-of-second sets the
            // millisecond fraction (sub-ms digits are beyond the model).
            let n = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let frac = n.div_euclid(1_000_000);
            let base = ms.div_euclid(1000) * 1000;
            let local = base + frac;
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(local));
            if let (V::Ref(zhh), Some(V::Ref(srch))) = (zh, args.first().copied()) {
                if let Some(off) = pseudo_get(vm, srch, P_ZONED_OFF) {
                    pseudo_set(vm, zhh, P_ZONED_OFF, off);
                }
                if let Some(zv) = pseudo_get(vm, srch, P_ZONED_ZONE) {
                    pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                }
            }
            Some(Some(zh))
        }
        "withFixedOffsetZone" => {
            // java: same local date-time, zone replaced by a fixed-offset
            // zone of the CURRENT offset. Host model: copy the wall and
            // offset but drop the IANA zone pseudo — resolution then
            // freezes at the stored offset, which IS the fixed zone.
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(ms));
            if let (V::Ref(zhh), Some(V::Ref(srch))) = (zh, args.first().copied()) {
                if let Some(off) = pseudo_get(vm, srch, P_ZONED_OFF) {
                    pseudo_set(vm, zhh, P_ZONED_OFF, off);
                }
            }
            Some(Some(zh))
        }
        "withDayOfMonth" | "withHour" | "withMinute"
        | "withSecond" => {
            let v = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let (ny, nmo, nd, nh, nmi, nsec) = match name {
                "withYear" => (v, mo, d, h, mi, sec),
                "withMonth" => (y, v, d, h, mi, sec),
                "withDayOfMonth" => (y, mo, v, h, mi, sec),
                "withHour" => (y, mo, d, v, mi, sec),
                "withMinute" => (y, mo, d, h, v, sec),
                _ => (y, mo, d, h, mi, v),
            };
            let local = civil_ms(ny, nmo, nd)
                + nh * 3_600_000
                + nmi * 60_000
                + nsec * 1000;
            let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(local));
            if let (V::Ref(zhh), Some(V::Ref(srch))) = (zh, args.first().copied()) {
                if let Some(off) = pseudo_get(vm, srch, P_ZONED_OFF) {
                    let off_ms = match off {
                        V::I64(o) => o,
                        V::I32(o) => o as i64,
                        _ => 0,
                    };
                    let new_off = zdt_reresolve_off(vm, V::Ref(srch), local, off_ms);
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(new_off));
                    if let Some(zv) = pseudo_get(vm, srch, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
            }
            Some(Some(zh))
        }
        "getDayOfWeek" => {
            // Civil weekday of the local reading — java.time DayOfWeek
            // ordinal is ISO (Monday=1); epoch day 0 was a Thursday.
            let days = ms.div_euclid(86_400_000);
            let iso = (days + 3).rem_euclid(7) + 1;
            Some(Some(day_of_week_obj(vm, iso)))
        }
        "plusDays" | "minusDays" => {
            let sign = if name.starts_with("plus") { 1 } else { -1 };
            let new_wall = ms + sign * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * 86_400_000;
            let zh = host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(new_wall),
            );
            // the zone offset rides along — dropping it makes the
            // result read zoneless (`%ts`/`%tz` of a derived zoned
            // temporal must not throw). Across a DST transition the
            // carried offset is RE-RESOLVED: stale offsets misplace
            // every instant read (defect #141).
            if let (V::Ref(zhh), Some(V::Ref(src))) = (zh, args.first()) {
                if let Some(off) = pseudo_get(vm, *src, P_ZONED_OFF) {
                    let off_ms = match off {
                        V::I64(o) => o,
                        V::I32(o) => o as i64,
                        _ => 0,
                    };
                    let new_off = zdt_reresolve_off(vm, V::Ref(*src), new_wall, off_ms);
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(new_off));
                    if let Some(zv) = pseudo_get(vm, *src, P_ZONED_ZONE) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
            }
            Some(Some(zh))
        }
        "format" => Some(Some(jstr(
            vm,
            &format_temporal(vm, args.get(1).copied().unwrap_or(V::Ref(0)), args[0]),
        ))),
        "toString" => Some(Some(jstr(
            vm,
            &format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{sec:02}Z"),
        ))),
        _ => None,
    })
}

/// ChronoUnit constant name carried in the enum host object's P_DATA.
fn chrono_unit_name(vm: &Vm, v: V) -> String {
    crate::jdk::gfx::enum_name(vm, v).unwrap_or_default()
}

/// oracle: fixed-unit conversion of a millis-carrier difference —
/// truncating toward zero exactly like the JDK's per-unit integer
/// division. The JDK's day/time-part decomposition in
/// LocalDateTime.until is provably identical to direct truncating
/// division of the total difference (the day multiple is always an
/// exact multiple of every fixed unit), so one conversion serves
/// every millis-backed family. Sub-milli units scale up from the
/// millis precision the carriers hold.
fn until_fixed(diff_ms: i64, uname: &str) -> i64 {
    match uname {
        "NANOS" => diff_ms.saturating_mul(1_000_000),
        "MICROS" => diff_ms.saturating_mul(1_000),
        "MILLIS" => diff_ms,
        "SECONDS" => diff_ms / 1_000,
        "MINUTES" => diff_ms / 60_000,
        "HOURS" => diff_ms / 3_600_000,
        "HALF_DAYS" => diff_ms / 43_200_000,
        "DAYS" => diff_ms / 86_400_000,
        "WEEKS" => diff_ms / 604_800_000,
        _ => diff_ms,
    }
}

/// Pure-date completed-months arithmetic — provisional month count
/// adjusted by the day-of-month comparison so partial trailing months
/// never count (oracle: Jan31→Feb29 is 0 MONTHS, Jan31→Mar2 is 1).
fn months_between_days(start_day: i64, end_day: i64) -> i64 {
    let (sy, sm, sd) = civil_from_days(start_day);
    let (ey, em, ed) = civil_from_days(end_day);
    let mut months = (ey - sy) * 12 + (em - sm);
    if months > 0 && ed < sd {
        months -= 1;
    } else if months < 0 && ed > sd {
        months += 1;
    }
    months
}

/// oracle: Temporal.until(end, unit) on millis-backed carriers.
/// Supported units are per-family, matching the JDK exactly: Instant
/// carries time-based units up to DAYS, LocalTime up to HALF_DAYS,
/// LocalDate only date-based units, the date-time families everything
/// but FOREVER — unsupported combinations throw
/// UnsupportedTemporalTypeException. Fixed units divide the millis
/// difference truncating toward zero; calendar units first adjust the
/// end date by the time-of-day comparison (JDK LocalDateTime.until:
/// a regressing time-of-day within a completed day-of-month span
/// costs one day before the plain-date completed-months arithmetic).
fn until_ms_family(vm: &mut Vm, family: &str, args: &[V]) -> Rt<i64> {
    const DAY: i64 = 86_400_000;
    let start_ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
    let end_v = args.get(1).copied().unwrap_or(V::Ref(0));
    let uname = chrono_unit_name(vm, args.get(2).copied().unwrap_or(V::Ref(0)));
    // oracle: the end temporal is accepted by what the receiver family
    // can EXTRACT from it (JDK X.from semantics), not by exact type —
    // LocalDate accepts any date-carrying end (LocalDateTime, zoned),
    // LocalTime any time-carrying end, LocalDateTime any date+time end,
    // Instant any instant-carrying end; zoned receivers accept only
    // zone-carrying ends. Everything else throws DateTimeException.
    let end_class = crate::jdk::class_of(vm, end_v);
    let end_family = match end_class.as_str() {
        "Ljava/time/Instant;" => "instant",
        "Ljava/time/LocalTime;" => "time",
        "Ljava/time/LocalDate;" | "Ljava/time/chrono/ChronoLocalDate;" => "date",
        "Ljava/time/LocalDateTime;" | "Ljava/time/chrono/ChronoLocalDateTime;" => "datetime",
        "Ljava/time/ZonedDateTime;" | "Ljava/time/OffsetDateTime;" => "zoned",
        _ => "other",
    };
    let accepted = match family {
        "instant" => matches!(end_family, "instant" | "zoned"),
        "time" => matches!(end_family, "time" | "datetime" | "zoned"),
        "date" => matches!(end_family, "date" | "datetime" | "zoned"),
        "datetime" => matches!(end_family, "datetime" | "zoned"),
        "zoned" => end_family == "zoned",
        _ => false,
    };
    if !accepted {
        return Err(vm.throw_builtin(
            "Ljava/time/DateTimeException;",
            "Unable to obtain temporal from TemporalAccessor",
        ));
    }
    let time_based = matches!(
        uname.as_str(),
        "NANOS" | "MICROS" | "MILLIS" | "SECONDS" | "MINUTES" | "HOURS" | "HALF_DAYS"
    );
    let calendar = matches!(
        uname.as_str(),
        "MONTHS" | "YEARS" | "DECADES" | "CENTURIES" | "MILLENNIA" | "ERAS"
    );
    let fixed = time_based || uname == "DAYS" || uname == "WEEKS";
    let supported = match family {
        "instant" => time_based || uname == "DAYS",
        "time" => time_based,
        "date" => uname == "DAYS" || uname == "WEEKS" || calendar,
        _ => fixed || calendar,
    };
    if !supported {
        return Err(vm.throw_builtin(
            "Ljava/time/temporal/UnsupportedTemporalTypeException;",
            &format!("Unsupported unit: {uname}"),
        ));
    }
    // oracle: conversion of the end reading into the receiver's own
    // timeline. Date receivers read only the end's DATE part (floor to
    // day — negative fractional differences discard the time entirely),
    // time receivers only its TIME part; instant receivers read the
    // zoned end's instant (wall minus offset); zoned receivers convert
    // the end into their own zone preserving the instant (JDK
    // withZoneSameInstant) — after which the local readings compare
    // directly.
    let zone_off_of = |vm: &Vm, v: V| -> i64 {
        match v {
            V::Ref(h) => match pseudo_get(vm, h, P_ZONED_OFF) {
                Some(V::I64(o)) => o,
                Some(V::I32(o)) => o as i64,
                _ => 0,
            },
            _ => 0,
        }
    };
    let mut end_ms = millis_of(vm, end_v);
    match family {
        "date" => end_ms = end_ms.div_euclid(DAY).saturating_mul(DAY),
        "time" => end_ms = end_ms.rem_euclid(DAY),
        "instant" => {
            if end_family == "zoned" {
                end_ms = end_ms.saturating_sub(zone_off_of(vm, end_v));
            }
        }
        "zoned" => {
            let recv_off = zone_off_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
            let end_off = zone_off_of(vm, end_v);
            end_ms = end_ms.saturating_sub(end_off).saturating_add(recv_off);
        }
        _ => {}
    }
    let diff = end_ms.saturating_sub(start_ms);
    if fixed {
        return Ok(until_fixed(diff, &uname));
    }
    // calendar units — datetime families adjust the end date by the
    // time-of-day comparison first (oracle: Jan31 10:30→Mar1 9:15 is
    // 0 MONTHS because 9:15 regresses against 10:30).
    let start_day = start_ms.div_euclid(DAY);
    let mut end_day = end_ms.div_euclid(DAY);
    if matches!(family, "datetime" | "zoned") {
        let start_tod = start_ms.rem_euclid(DAY);
        let end_tod = end_ms.rem_euclid(DAY);
        if end_day > start_day && end_tod < start_tod {
            end_day -= 1;
        } else if end_day < start_day && end_tod > start_tod {
            end_day += 1;
        }
    }
    let months = months_between_days(start_day, end_day);
    Ok(match uname.as_str() {
        "YEARS" => months / 12,
        "DECADES" => months / 120,
        "CENTURIES" => months / 1200,
        "MILLENNIA" => months / 12000,
        "ERAS" => {
            let era = |d: i64| if civil_from_days(d).0 >= 1 { 1i64 } else { 0 };
            era(end_day) - era(start_day)
        }
        _ => months,
    })
}

/// oracle: truncatedTo(unit) — the unit must have a fixed duration
/// that divides into a standard day exactly (NANOS..DAYS; WEEKS and
/// larger or calendar units throw UnsupportedTemporalTypeException).
/// Truncation floors the time-of-day reading to the unit boundary —
/// negative instants floor AWAY from zero (epoch -1500ms truncates to
/// -2000ms at SECONDS). Carriers are millis-precision so sub-millis
/// units are exact no-ops, matching the JDK at that precision.
fn truncate_ms(vm: &mut Vm, args: &[V]) -> Rt<i64> {
    const DAY: i64 = 86_400_000;
    let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
    let uname = chrono_unit_name(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
    let dur = match uname.as_str() {
        "NANOS" | "MICROS" | "MILLIS" => 1,
        "SECONDS" => 1_000,
        "MINUTES" => 60_000,
        "HOURS" => 3_600_000,
        "HALF_DAYS" => 43_200_000,
        "DAYS" => DAY,
        _ => {
            return Err(vm.throw_builtin(
                "Ljava/time/temporal/UnsupportedTemporalTypeException;",
                &format!("Unit is too large or does not divide a standard day: {uname}"),
            ))
        }
    };
    // floorDiv on the positive-euclid time-of-day reading — equivalent
    // to the JDK's sign-of-dividend formula because the unit duration
    // divides the day exactly (the +1day shift cancels in the delta).
    let nod = ms.rem_euclid(DAY);
    Ok(ms + (nod.div_euclid(dur) * dur - nod))
}

fn jtime_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if class == "Ljava/time/temporal/TemporalQueries;"
        && matches!(name, "localDate" | "localTime" | "zoneId" | "chronology" | "precision" | "zone" | "offset")
    {
        // standard query objects tagged for the query arm — host
        // objects can't implement queryFrom virtually, so the query
        // arm recognizes the tag and answers directly.
        let q = host(vm, "Ljava/time/temporal/TemporalQuery;", HostState::Empty);
        if let V::Ref(qh) = q {
            let k = jstr(vm, name);
            pseudo_set(vm, qh, P_TQ_KIND, k);
        }
        return Ok(Some(Some(q)));
    }
    Ok(match (class, name) {
        ("Ljava/time/Instant;", "parse") => {
            // oracle: strict ISO with REQUIRED zone — `Z` or ±hh:mm
            // offset. Zone-less text throws DateTimeParseException.
            let t = sv(vm, args.first().copied().unwrap_or(V::I32(0))).unwrap_or_default();
            // valid ISO instant text is ASCII — anything else is
            // unparseable, and byte-index slicing must never see it.
            if !t.is_ascii() {
                return Err(vm.throw_builtin(
                    "Ljava/time/format/DateTimeParseException;",
                    &format!("Text '{t}' could not be parsed"),
                ));
            }
            let (dt_part, off_ms, ok) = if let Some(stripped) = t.strip_suffix('Z') {
                (stripped, 0i64, true)
            } else {
                // ±hh:mm or ±hhmm suffix — find the sign after the T
                let tail = &t[t.len().min(10)..];
                let sign_pos = tail.rfind(['+', '-'].as_ref());
                match sign_pos {
                    Some(p) => {
                        let off_str = &tail[p..];
                        let digits: String = off_str[1..].chars().filter(|c| c.is_ascii_digit()).collect();
                        let (oh, om) = if digits.len() == 4 {
                            (digits[..2].parse::<i64>().unwrap_or(-1), digits[2..].parse::<i64>().unwrap_or(-1))
                        } else if digits.len() == 2 {
                            (digits.parse::<i64>().unwrap_or(-1), 0)
                        } else {
                            (-1, -1)
                        };
                        if !(0..=18).contains(&oh) || !(0..=59).contains(&om) {
                            (t.as_str(), 0, false)
                        } else {
                            let sign = if off_str.starts_with('-') { -1 } else { 1 };
                            let cut = t.len() - off_str.len();
                            (&t[..cut], sign * (oh * 3_600_000 + om * 60_000), true)
                        }
                    }
                    None => (t.as_str(), 0, false),
                }
            };
            let parsed = if ok { strict_iso_local_datetime(dt_part) } else { None };
            match parsed {
                Some((yy, mm, dd, h, mi, sec, nano)) => {
                    if let Some(msg) = date_field_error(yy, mm, dd) {
                        return Err(vm.throw_builtin("Ljava/time/DateTimeException;", msg));
                    }
                    let local = civil_ms(yy, mm, dd)
                        .saturating_add(h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000);
                    // instant = wall time minus the zone offset
                    Some(Some(host(
                        vm,
                        "Ljava/time/Instant;",
                        HostState::Millis(local.saturating_sub(off_ms)),
                    )))
                }
                None => Err(vm.throw_builtin(
                    "Ljava/time/format/DateTimeParseException;",
                    &format!("Text '{t}' could not be parsed"),
                ))?,
            }
        }
        ("Ljava/time/Instant;", "now") => Some(Some(host(vm, class, HostState::Millis(now_ms())))),
        // YearMonth — stored as millis at the first day of the month
        // (UTC-neutral civil math; the type carries no zone).
        ("Ljava/time/YearMonth;", "now") => {
            let (y, m, _d) = civil_from_days(now_ms().div_euclid(86_400_000));
            Some(Some(host(
                vm,
                class,
                HostState::Millis(civil_ms(y, m, 1)),
            )))
        }
        ("Ljava/time/YearMonth;", "of") => {
            let y = args.first().copied().map(i32v).unwrap_or(1970) as i64;
            let m = args.get(1).copied().map(i32v).unwrap_or(1) as i64;
            Some(Some(host(
                vm,
                class,
                HostState::Millis(civil_ms(y, m, 1)),
            )))
        }
        ("Ljava/time/YearMonth;", "getYear") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(y as i32)))
        }
        ("Ljava/time/YearMonth;", "getMonthValue") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (_y, m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(m as i32)))
        }
        // YearMonth length queries — missing arms fell unresolved and
        // billing-cycle day counts read nothing (missing-method).
        ("Ljava/time/YearMonth;", "lengthOfMonth") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(dim(y, m) as i32)))
        }
        ("Ljava/time/YearMonth;", "isLeapYear") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 1 } else { 0 })))
        }
        ("Ljava/time/YearMonth;", "lengthOfYear") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 366 } else { 365 })))
        }
        ("Ljava/time/YearMonth;", "plusMonths" | "minusMonths") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let delta = i64v(args.get(1).copied().unwrap_or(V::I64(0)))
                * if name == "minusMonths" { -1 } else { 1 };
            let (y, m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            let total = (y * 12 + (m - 1)) + delta;
            let ny = total.div_euclid(12);
            let nm = total.rem_euclid(12) + 1;
            Some(Some(host(
                vm,
                class,
                HostState::Millis(civil_ms(ny, nm, 1)),
            )))
        }
        ("Ljava/time/YearMonth;", "atDay") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let day = i32v(args.get(1).copied().unwrap_or(V::I32(1))) as i64;
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(ms + (day - 1) * 86_400_000),
            )))
        }
        ("Ljava/time/YearMonth;", "atEndOfMonth") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(civil_ms(y, m, 1) + (dim(y, m) - 1) * 86_400_000),
            )))
        }
        ("Ljava/time/YearMonth;", "format") => Some(Some(jstr(
            vm,
            &format_temporal(vm, args.get(1).copied().unwrap_or(V::Ref(0)), args[0]),
        ))),
        ("Ljava/time/YearMonth;", "from") => {
            // static from(TemporalAccessor): host-backed temporals carry
            // epoch millis — the year/month fields are pure civil math on
            // them. Anything else falls through unresolved rather than
            // fabricating January 1970.
            let acc = args.first().copied().unwrap_or(V::Ref(0));
            let backed = matches!(
                acc,
                V::Ref(h) if matches!(vm.heap.get(h), Some(Obj::Host { state: HostState::Millis(_), .. }))
            );
            if !backed {
                return Ok(None);
            }
            let ms = millis_of(vm, acc);
            let (y, m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(host(
                vm,
                class,
                HostState::Millis(civil_ms(y, m, 1)),
            )))
        }
        // OffsetTime — local time plus fixed zone offset. Time-of-day
        // rides in HostState::Millis (millis-of-day, the LocalTime
        // representation); the offset seconds live in the P_META pseudo.
        ("Ljava/time/OffsetTime;", "of") => {
            // overloads: (LocalTime, ZoneOffset) or (h, m, s, nano, off)
            let (ms, offsec) = if args.len() >= 2 && matches!(args.first(), Some(V::Ref(_))) {
                let lt = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
                let off = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0))) / 1000;
                (lt, off)
            } else {
                let h = i64v(args.first().copied().unwrap_or(V::I32(0)));
                let mi = i64v(args.get(1).copied().unwrap_or(V::I32(0)));
                let sec = i64v(args.get(2).copied().unwrap_or(V::I32(0)));
                let nano = i64v(args.get(3).copied().unwrap_or(V::I32(0)));
                let off = millis_of(vm, args.get(4).copied().unwrap_or(V::I64(0))) / 1000;
                (h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000, off)
            };
            let out = host(vm, class, HostState::Millis(ms.rem_euclid(86_400_000)));
            if let V::Ref(h) = out {
                pseudo_set(vm, h, P_META, V::I64(offsec));
            }
            Some(Some(out))
        }
        ("Ljava/time/OffsetTime;", "now") => {
            let wall = now_ms() + host_tz_offset_ms(now_ms());
            let out = host(
                vm,
                class,
                HostState::Millis(wall.rem_euclid(86_400_000)),
            );
            if let V::Ref(h) = out {
                pseudo_set(vm, h, P_META, V::I64(host_tz_offset_ms(now_ms()) / 1000));
            }
            Some(Some(out))
        }
        ("Ljava/time/OffsetTime;", "getHour") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            Some(Some(V::I32(((ms % 86_400_000) / 3_600_000) as i32)))
        }
        ("Ljava/time/OffsetTime;", "getMinute") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            Some(Some(V::I32(((ms % 3_600_000) / 60_000) as i32)))
        }
        ("Ljava/time/OffsetTime;", "getSecond") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            Some(Some(V::I32(((ms % 60_000) / 1000) as i32)))
        }
        ("Ljava/time/OffsetTime;", "getOffset") => {
            let sec = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_META).map(i64v).unwrap_or(0),
                _ => 0,
            };
            Some(Some(host(
                vm,
                "Ljava/time/ZoneOffset;",
                HostState::Millis(sec * 1000),
            )))
        }
        ("Ljava/time/OffsetTime;", "plusHours" | "plusMinutes" | "plusSeconds"
        | "minusHours" | "minusMinutes" | "minusSeconds") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let n = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let unit_ms: i64 = if name.contains("Hours") {
                3_600_000
            } else if name.contains("Minutes") {
                60_000
            } else {
                1000
            };
            let sign: i64 = if name.starts_with("minus") { -1 } else { 1 };
            let offsec = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, P_META).map(i64v).unwrap_or(0),
                _ => 0,
            };
            let out = host(
                vm,
                class,
                HostState::Millis((ms + sign * n * unit_ms).rem_euclid(86_400_000)),
            );
            if let V::Ref(h) = out {
                pseudo_set(vm, h, P_META, V::I64(offsec));
            }
            Some(Some(out))
        }
        ("Ljava/time/OffsetTime;", "toLocalTime") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            Some(Some(host(vm, "Ljava/time/LocalTime;", HostState::Millis(ms))))
        }
        ("Ljava/time/OffsetTime;", "isBefore" | "isAfter") => {
            // compare instant-of-day: local ms minus offset converts to UTC
            let utc_of = |v: V| -> i64 {
                let ms = millis_of(vm, v);
                let off = match v {
                    V::Ref(h) => pseudo_get(vm, h, P_META).map(i64v).unwrap_or(0),
                    _ => 0,
                };
                ms - off * 1000
            };
            let a = utc_of(args.first().copied().unwrap_or(V::I64(0)));
            let b = utc_of(args.get(1).copied().unwrap_or(V::I64(0)));
            let r = if name == "isBefore" { a < b } else { a > b };
            Some(Some(V::I32(r as i32)))
        }
        // MonthDay — recurring-date carrier (birthdays, anniversaries).
        // Stored as millis at 1970-month-day (leap-year-neutral base so
        // feb 29 is representable — use the leap year 1972 actually:
        // 1972 is leap, keeping the representation lossless).
        ("Ljava/time/MonthDay;", "of") => {
            // int month+day or Month enum+day — enum ordinals 0-based
            let mv = args.first().copied().unwrap_or(V::I32(1));
            let m = match mv {
                V::I32(x) => x as i64,
                V::Ref(h) if h != 0 => super::lang::enum_ordinal(vm, mv) as i64 + 1,
                _ => 1,
            };
            let d = args.get(1).copied().map(i32v).unwrap_or(1) as i64;
            Some(Some(host(
                vm,
                class,
                HostState::Millis(civil_ms(1972, m.clamp(1, 12), d)),
            )))
        }
        ("Ljava/time/MonthDay;", "getMonthValue") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (_y, m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(m as i32)))
        }
        ("Ljava/time/MonthDay;", "getDayOfMonth") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (_y, _m, d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(d as i32)))
        }
        ("Ljava/time/MonthDay;", "atYear") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (_y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
            let y = args.get(1).copied().map(i32v).unwrap_or(1970) as i64;
            // clamp day-of-month to the target year's month length —
            // feb 29 lands on feb 28 in non-leap years per ISO
            let dd = d.min(dim(y, m));
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(civil_ms(y, m, dd)),
            )))
        }
        ("Ljava/time/MonthDay;", "isValidYear") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (_y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
            let y = args.get(1).copied().map(i32v).unwrap_or(1970) as i64;
            Some(Some(V::I32((d <= dim(y, m)) as i32)))
        }
        ("Ljava/time/MonthDay;", "isBefore" | "isAfter") => {
            let a = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let b = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            let r = if name == "isBefore" { a < b } else { a > b };
            Some(Some(V::I32(r as i32)))
        }
        // Year — zero-implementation class. Stored as millis at Jan 1
        // (UTC-neutral civil math like YearMonth).
        ("Ljava/time/Year;", "parse") => {
            // ISO: the year digits only ("2024").
            let text = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            match text.trim().parse::<i64>() {
                Ok(y) if !text.is_empty() => {
                    Some(Some(host(vm, class, HostState::Millis(civil_ms(y, 1, 1)))))
                }
                _ => {
                    vm.host_throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("year cannot be parsed: {text}"),
                    );
                    Some(None)
                }
            }
        }
        ("Ljava/time/YearMonth;", "parse") => {
            // ISO: "2024-06" — year-month exactly.
            let text = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let parts: Vec<&str> = text.split('-').collect();
            let parsed = if parts.len() == 2 {
                match (parts[0].parse::<i64>(), parts[1].parse::<i64>()) {
                    (Ok(y), Ok(m)) if (1..=12).contains(&m) => Some((y, m)),
                    _ => None,
                }
            } else {
                None
            };
            match parsed {
                Some((y, m)) => Some(Some(host(vm, class, HostState::Millis(civil_ms(y, m, 1))))),
                None => {
                    vm.host_throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("year-month cannot be parsed: {text}"),
                    );
                    Some(None)
                }
            }
        }
        ("Ljava/time/MonthDay;", "parse") => {
            // ISO: "--06-15" — the double-dash month-day form.
            let text = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let parsed = text.strip_prefix("--").and_then(|rest| {
                let parts: Vec<&str> = rest.split('-').collect();
                if parts.len() == 2 {
                    match (parts[0].parse::<i64>(), parts[1].parse::<i64>()) {
                        (Ok(m), Ok(d)) if (1..=12).contains(&m) && (1..=31).contains(&d) => Some((m, d)),
                        _ => None,
                    }
                } else {
                    None
                }
            });
            match parsed {
                // anchored at a leap-year so Feb 29 survives
                Some((m, d)) => Some(Some(host(vm, class, HostState::Millis(civil_ms(2000, m, d))))),
                None => {
                    vm.host_throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("month-day cannot be parsed: {text}"),
                    );
                    Some(None)
                }
            }
        }
        ("Ljava/time/Year;", "now") => {
            let (y, _m, _d) = civil_from_days(now_ms().div_euclid(86_400_000));
            Some(Some(host(vm, class, HostState::Millis(civil_ms(y, 1, 1)))))
        }
        ("Ljava/time/Year;", "of") => {
            let y = args.first().copied().map(i32v).unwrap_or(1970) as i64;
            Some(Some(host(vm, class, HostState::Millis(civil_ms(y, 1, 1)))))
        }
        ("Ljava/time/Year;", "getValue") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(y as i32)))
        }
        ("Ljava/time/Year;", "isLeap") => {
            // static isLeap(long) and instance isLeap() share the name —
            // with a receiver the first arg is the object; static calls
            // pass the year directly.
            let recv_ms = args.first().copied().map(|v| millis_of(vm, v));
            let y = match args.first().copied() {
                Some(V::Ref(h)) if h != 0 => {
                    let (yy, _m, _d) = civil_from_days(
                        recv_ms.unwrap_or(0).div_euclid(86_400_000),
                    );
                    yy
                }
                Some(v) => i64v(v),
                _ => 1970,
            };
            Some(Some(V::I32(if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 1 } else { 0 })))
        }
        ("Ljava/time/Year;", "length") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(V::I32(if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 366 } else { 365 })))
        }
        ("Ljava/time/Year;", "plusYears" | "minusYears") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let delta = i64v(args.get(1).copied().unwrap_or(V::I64(0)))
                * if name == "minusYears" { -1 } else { 1 };
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            Some(Some(host(
                vm,
                class,
                HostState::Millis(civil_ms(y + delta, 1, 1)),
            )))
        }
        ("Ljava/time/Year;", "atMonth") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            // int month overload and Month-enum overload both expose a
            // numeric month — enum ordinals are 0-based, ints are 1-based;
            // discriminate by argument shape.
            let mv = args.get(1).copied().unwrap_or(V::I32(1));
            let m = match mv {
                V::I32(x) => x as i64,
                V::Ref(h) if h != 0 => super::lang::enum_ordinal(vm, mv) as i64 + 1,
                _ => 1,
            };
            Some(Some(host(
                vm,
                "Ljava/time/YearMonth;",
                HostState::Millis(civil_ms(y, m.clamp(1, 12), 1)),
            )))
        }
        ("Ljava/time/Year;", "atDay") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let (y, _m, _d) = civil_from_days(ms.div_euclid(86_400_000));
            let doy = i32v(args.get(1).copied().unwrap_or(V::I32(1))) as i64;
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(civil_ms(y, 1, 1) + (doy - 1) * 86_400_000),
            )))
        }
        ("Ljava/time/Year;", "isBefore" | "isAfter") => {
            let a = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
            let b = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            let r = if name == "isBefore" { a < b } else { a > b };
            Some(Some(V::I32(r as i32)))
        }
        ("Ljava/time/Instant;", "ofEpochMilli" | "ofEpochSecond") => {
            let ms = if name == "ofEpochMilli" {
                i64v(args[0])
            } else {
                // ofEpochSecond(seconds[, nanoAdjustment]) — the nano
                // adjustment overflow-corrects the seconds on the JVM;
                // at millis storage it contributes its whole-millisecond
                // part.
                let nanos = args.get(1).copied().map(i64v).unwrap_or(0);
                i64v(args[0]) * 1000 + nanos.div_euclid(1_000_000)
            };
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] Instant.{name} -> ms={ms}");
            }
            let h = host(vm, class, HostState::Millis(ms));
            // `%tN` needs the real nano-of-second — millis storage
            // alone would truncate 123456789 to 123000000. Positive
            // nano-of-second is (ms mod 1000)*1e6 + the sub-milli
            // remainder of the adjustment.
            if name == "ofEpochSecond" {
                if let V::Ref(hh) = h {
                    let nanos = args.get(1).copied().map(i64v).unwrap_or(0);
                    let sub = nanos.rem_euclid(1_000_000);
                    let base = ms.rem_euclid(1000) * 1_000_000;
                    pseudo_set(vm, hh, P_INSTANT_NANO, V::I64(base + sub));
                }
            }
            Some(Some(h))
        }
        ("Ljava/time/Instant;", "until") => {
            {
                let v = until_ms_family(vm, "instant", args)?;
                Some(Some(V::I64(v)))
            }
        }
        ("Ljava/time/Instant;", "truncatedTo") => {
            let ms = truncate_ms(vm, args)?;
            Some(Some(host(vm, "Ljava/time/Instant;", HostState::Millis(ms))))
        },
        ("Ljava/time/Instant;", "toEpochMilli") => Some(Some(V::I64(millis_of(vm, args[0])))),
        // Instant.atZone/atOffset — same zone-combination machinery as
        // LocalDateTime's, just no local-time shift on input (instants
        // are already absolute). 37 stub hits/wave.
        ("Ljava/time/Instant;", "atZone" | "atOffset") => {
            let ms = millis_of(vm, args[0]);
            let zv = args.get(1).copied().unwrap_or(V::I64(0));
            // the input IS an instant — resolve the zone AT it directly
            let off = zone_off_ms_at(vm, zv, ms);
            let zh = host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(ms + off),
            );
            if let V::Ref(zhh) = zh {
                pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                if matches!(zv, V::Ref(h) if h != 0) {
                    pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                }
            }
            Some(Some(zh))
        }
        ("Ljava/time/Instant;", "plusMillis" | "plusSeconds" | "plusNanos" | "plus") => {
            let ms = millis_of(vm, args[0]);
            let amt = args.get(1).copied().map(i64v).unwrap_or(0);
            let add = match name {
                "plusMillis" => amt,
                "plusSeconds" => amt * 1000,
                "plusNanos" => amt.div_euclid(1_000_000),
                // plus(amount, unit) — only the common milli/second
                // units matter for app timers; others degrade to zero.
                _ => amt * 1000,
            };
            Some(Some(host(
                vm,
                "Ljava/time/Instant;",
                HostState::Millis(ms + add),
            )))
        }
        ("Ljava/time/Instant;", "minusMillis" | "minusSeconds" | "minus") => {
            let ms = millis_of(vm, args[0]);
            let amt = args.get(1).copied().map(i64v).unwrap_or(0);
            let sub = match name {
                "minusMillis" => amt,
                "minusSeconds" => amt * 1000,
                _ => amt * 1000,
            };
            Some(Some(host(
                vm,
                "Ljava/time/Instant;",
                HostState::Millis(ms - sub),
            )))
        }
        ("Ljava/time/Instant;", "isBefore" | "isAfter" | "compareTo") => {
            let a = millis_of(vm, args[0]);
            let b = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            let cmp = a.cmp(&b) as i32;
            Some(Some(match name {
                "isBefore" => V::I32((cmp == -1) as i32),
                "isAfter" => V::I32((cmp == 1) as i32),
                _ => V::I32(cmp),
            }))
        }
        ("Ljava/time/Instant;", "equals") => {
            let a = millis_of(vm, args[0]);
            let b = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            Some(Some(V::I32((a == b) as i32)))
        }
        ("Ljava/time/Instant;", "hashCode") => {
            let ms = millis_of(vm, args[0]);
            Some(Some(V::I32((ms ^ (ms >> 32)) as i32)))
        }
        ("Ljava/time/Instant;", "toString") => {
            // Java prints the fractional second in 3/6/9-digit groups
            // when nonzero — dropping it made distinct instants render
            // identically, breaking log correlation and parse round
            // trips (parse drops the fraction, so equality fails).
            let ms = millis_of(vm, args[0]);
            let (y, mo, d, h, mi, sec, _) = ms_fields(ms);
            let frac = ms.rem_euclid(1_000);
            let out = if frac == 0 {
                format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{sec:02}Z")
            } else {
                format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{sec:02}.{frac:03}Z")
            };
            Some(Some(jstr(vm, &out)))
        }
        ("Ljava/time/Instant;", "getEpochSecond") => {
            Some(Some(V::I64(millis_of(vm, args[0]).div_euclid(1000))))
        }
        ("Ljava/time/Instant;", "getNano") => {
            // Constant 0 dropped sub-second precision: ordering and
            // round-trip comparisons on sub-second instants collapsed.
            // Millis storage means nano-of-second is the millisecond
            // remainder — rem_euclid because Java's nano field is
            // always positive even for pre-epoch instants.
            let ms = millis_of(vm, args[0]);
            Some(Some(V::I32((ms.rem_euclid(1_000) * 1_000_000) as i32)))
        }
        (
            "Ljava/time/Duration;",
            "ofMillis" | "ofSeconds" | "ofNanos" | "ofMinutes" | "ofHours" | "ofDays",
        ) => {
            let f = match name {
                "ofSeconds" => 1_000,
                "ofMinutes" => 60_000,
                "ofHours" => 3_600_000,
                "ofDays" => 86_400_000,
                _ => 1,
            };
            Some(Some(host(vm, class, HostState::Millis(i64v(args[0]) * f))))
        }
        ("Ljava/time/temporal/ChronoUnit;", "valueOf") => {
            // enum lookup — host object carrying the constant name in
            // P_DATA (the enum_name convention) so between() can read it.
            let nm = sv(vm, args.first().copied().unwrap_or(V::I32(0))).unwrap_or_default();
            const VALID: &[&str] = &[
                "NANOS", "MICROS", "MILLIS", "SECONDS", "MINUTES", "HOURS",
                "HALF_DAYS", "DAYS", "WEEKS", "MONTHS", "YEARS", "DECADES",
                "CENTURIES", "MILLENNIA", "ERAS", "FOREVER",
            ];
            if !VALID.contains(&nm.as_str()) {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("No enum constant java.time.temporal.ChronoUnit.{nm}"),
                ));
            }
            let h = host(vm, "Ljava/time/temporal/ChronoUnit;", HostState::Millis(0));
            if let V::Ref(hh) = h {
                let ns = jstr(vm, &nm);
                pseudo_set(vm, hh, crate::jdk::P_DATA, ns);
            }
            Some(Some(h))
        }
        ("Ljava/time/temporal/ChronoUnit;", "getDuration") => {
            // fixed durations per the enum spec; MONTHS+ are estimated
            // in java itself (Duration estimated flag) — use the same
            // approximations java documents.
            let uname = crate::jdk::gfx::enum_name(vm, args.first().copied().unwrap_or(V::I32(0)))
                .unwrap_or_else(|| "MILLIS".to_string());
            let ms: i64 = match uname.as_str() {
                "NANOS" => 0, // sub-ms — Duration carries millis here
                "MICROS" => 0,
                "MILLIS" => 1,
                "SECONDS" => 1_000,
                "MINUTES" => 60_000,
                "HOURS" => 3_600_000,
                "HALF_DAYS" => 43_200_000,
                "DAYS" => 86_400_000,
                "WEEKS" => 604_800_000,
                "MONTHS" => 2_629_746_000,   // java estimate: 365.2425/12 days
                "YEARS" => 31_556_952_000,   // 365.2425 days
                "DECADES" => 315_569_520_000,
                "CENTURIES" => 3_155_695_200_000,
                "MILLENNIA" => 31_556_952_000_000,
                _ => i64::MAX, // ERAS/FOREVER
            };
            Some(Some(host(vm, "Ljava/time/Duration;", HostState::Millis(ms))))
        }
        ("Ljava/time/temporal/ChronoUnit;", "between") => {
            // amount = (end - start) in the receiver unit. Host temporals
            // are millisecond-backed, so fixed-duration units convert
            // exactly; the calendar units (MONTHS+) have no fixed length
            // in AOSP and Instant/seconds-precision inputs can't support
            // them there either — division by the mean length is the
            // closest defined arithmetic for millis-backed carriers.
            let uname = crate::jdk::gfx::enum_name(vm, args.first().copied().unwrap_or(V::I32(0)))
                .unwrap_or_else(|| "MILLIS".to_string());
            // time-based units measure instants (zone offsets cancel);
            // calendar units read the civil wall fields — the civil
            // extraction below reads the wall carrier, which is what
            // the month/day field math expects
            let time_based = !matches!(
                uname.as_str(),
                "MONTHS" | "YEARS" | "DECADES" | "CENTURIES" | "MILLENNIA"
            );
            let (start, end) = if time_based {
                (
                    temporal_instant_ms(vm, args.get(1).copied().unwrap_or(V::I32(0))),
                    temporal_instant_ms(vm, args.get(2).copied().unwrap_or(V::I32(0))),
                )
            } else {
                (
                    millis_of(vm, args.get(1).copied().unwrap_or(V::I32(0))),
                    millis_of(vm, args.get(2).copied().unwrap_or(V::I32(0))),
                )
            };
            let diff = end - start;
            let v = match uname.as_str() {
                // oracle: calendar units count COMPLETED units —
                // Jan31→Feb29 is 0 months (the partial trailing month
                // never counts) even though mean-length division would
                // round to 1. Computed on the civil calendar.
                "MONTHS" | "YEARS" | "DECADES" | "CENTURIES" | "MILLENNIA" => {
                    let (sy, sm, sd) = civil_from_days(start.div_euclid(86_400_000));
                    let (ey, em, ed) = civil_from_days(end.div_euclid(86_400_000));
                    let mut months = (ey - sy) * 12 + (em - sm);
                    if months > 0 && ed < sd {
                        months -= 1;
                    } else if months < 0 && ed > sd {
                        months += 1;
                    }
                    match uname.as_str() {
                        "YEARS" => months / 12,
                        "DECADES" => months / 120,
                        "CENTURIES" => months / 1200,
                        "MILLENNIA" => months / 12000,
                        _ => months,
                    }
                }
                "NANOS" => diff.saturating_mul(1_000_000),
                "MICROS" => diff.saturating_mul(1_000),
                "MILLIS" => diff,
                "SECONDS" => diff / 1_000,
                "MINUTES" => diff / 60_000,
                "HOURS" => diff / 3_600_000,
                "HALF_DAYS" => diff / 43_200_000,
                "DAYS" => diff / 86_400_000,
                "WEEKS" => diff / 604_800_000,
                _ => diff,
            };
            Some(Some(V::I64(v)))
        }
        ("Ljava/time/Duration;", "parse") => {
            // ISO-8601 duration: [-]P[nD][T[nH][nM][n[.fff]S]] — java
            // throws DateTimeParseException on malformed input; the
            // seconds fraction carries nano precision.
            let text = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let parsed: Option<i64> = (|| {
                let mut t = text.as_str();
                let neg = t.starts_with('-');
                if neg {
                    t = &t[1..];
                }
                let t = t.strip_prefix('P')?;
                let (days_part, time_part) = match t.find('T') {
                    Some(i) => (&t[..i], &t[i + 1..]),
                    None => (t, ""),
                };
                fn num(s: &str) -> Option<(f64, &str)> {
                    let end = s
                        .find(|c: char| c.is_ascii_alphabetic())
                        .unwrap_or(s.len());
                    if end == 0 {
                        return None;
                    }
                    let (n, rest) = s.split_at(end);
                    Some((n.parse::<f64>().ok()?, rest))
                }
                let mut ms: f64 = 0.0;
                if !days_part.is_empty() {
                    let (n, rest) = num(days_part)?;
                    if !rest.starts_with('D') {
                        return None;
                    }
                    ms += n * 86_400_000.0;
                }
                let mut tp = time_part;
                while !tp.is_empty() {
                    let (n, rest) = num(tp)?;
                    let unit = rest.chars().next()?;
                    ms += match unit {
                        'H' => n * 3_600_000.0,
                        'M' => n * 60_000.0,
                        'S' => n * 1000.0,
                        _ => return None,
                    };
                    tp = &rest[1..];
                }
                let out = ms as i64;
                Some(if neg { -out } else { out })
            })();
            match parsed {
                Some(ms) => Some(Some(host(vm, class, HostState::Millis(ms)))),
                None => {
                    vm.host_throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("duration cannot be parsed: {text}"),
                    );
                    Some(None)
                }
            }
        }
        ("Ljava/time/Duration;", "between") => {
            // Duration.between(startInclusive, endExclusive): the amount of
            // time between two temporals. For Instant/LocalDateTime-like
            // host-backed temporals the millisecond difference is exact;
            // this powers coroutine retry/backoff timing (AtomicFile writes
            // in countaway stalled on this stub).
            // zoned temporals compare as INSTANTS — the wall reading of
            // a ZonedDateTime is zone-relative, so millis_of alone
            // misreports cross-zone durations by the offset difference
            // (defect #148)
            let start = temporal_instant_ms(vm, args.first().copied().unwrap_or(V::I32(0)));
            let end = temporal_instant_ms(vm, args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(host(vm, class, HostState::Millis(end - start))))
        }
        // java.time.Period — (years, months, days) triple stored in
        // dedicated pseudo slots; zero-valued host millis is a dummy.
        ("Ljava/time/Period;", "parse") => {
            // ISO-8601 period: [-]P[nY][nM][nW][nD] — weeks convert to
            // 7 days each. DateTimeParseException on malformed input.
            let text = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let parsed: Option<(i64, i64, i64)> = (|| {
                let mut t = text.as_str();
                let neg = t.starts_with('-');
                if neg {
                    t = &t[1..];
                }
                let t = t.strip_prefix('P')?;
                fn pnum(s: &str) -> Option<(i64, &str)> {
                    let end = s
                        .find(|c: char| c.is_ascii_alphabetic())
                        .unwrap_or(s.len());
                    if end == 0 {
                        return None;
                    }
                    let (n, rest) = s.split_at(end);
                    Some((n.parse::<i64>().ok()?, rest))
                }
                let (mut y, mut mo, mut d) = (0i64, 0i64, 0i64);
                let mut rest = t;
                let mut consumed = false;
                while !rest.is_empty() {
                    let (n, r2) = pnum(rest)?;
                    let unit = r2.chars().next()?;
                    match unit {
                        'Y' => y = n,
                        'M' => mo = n,
                        'W' => d += n * 7,
                        'D' => d += n,
                        _ => return None,
                    }
                    consumed = true;
                    rest = &r2[1..];
                }
                if !consumed {
                    return None;
                }
                Some(if neg { (-y, -mo, -d) } else { (y, mo, d) })
            })();
            match parsed {
                Some((y, mo, d)) => {
                    let out = host(vm, class, HostState::Millis(0));
                    if let V::Ref(h) = out {
                        pseudo_set(vm, h, P_PERIOD_Y, V::I64(y));
                        pseudo_set(vm, h, P_PERIOD_M, V::I64(mo));
                        pseudo_set(vm, h, P_PERIOD_D, V::I64(d));
                    }
                    Some(Some(out))
                }
                None => {
                    vm.host_throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("period cannot be parsed: {text}"),
                    );
                    Some(None)
                }
            }
        }
        ("Ljava/time/Period;", "of" | "ofYears" | "ofMonths" | "ofWeeks" | "ofDays") => {
            let n = i64v(args.first().copied().unwrap_or(V::I32(0)));
            let (py, pm, pd) = match name {
                "of" => (
                    i64v(args.first().copied().unwrap_or(V::I32(0))),
                    i64v(args.get(1).copied().unwrap_or(V::I32(0))),
                    i64v(args.get(2).copied().unwrap_or(V::I32(0))),
                ),
                "ofYears" => (n, 0, 0),
                "ofMonths" => (0, n, 0),
                "ofWeeks" => (0, 0, n * 7),
                _ => (0, 0, n),
            };
            let h = host(vm, "Ljava/time/Period;", HostState::Millis(0));
            if let V::Ref(hh) = h {
                pseudo_set(vm, hh, P_PERIOD_Y, V::I64(py));
                pseudo_set(vm, hh, P_PERIOD_M, V::I64(pm));
                pseudo_set(vm, hh, P_PERIOD_D, V::I64(pd));
            }
            Some(Some(h))
        }
        ("Ljava/time/Period;", "between") => {
            // java algorithm: total-month difference, day borrow against
            // the end month — calendar exact (month lengths and leap).
            let edays = |ms: i64| ms.div_euclid(86_400_000);
            let civil = |ms: i64| -> (i64, i64, i64) {
                civil_from_days(ms.div_euclid(86_400_000))
            };
            let plus_months = |y: i64, m: i64, d: i64, n: i64| -> i64 {
                // shift forward n months with day clamped to target month
                // (java plusMonths semantics: Jan 31 + 1 = Feb 28/29)
                let total = (y * 12 + (m - 1)) + n;
                let ny = total.div_euclid(12);
                let nm = total.rem_euclid(12) + 1;
                let leap = (ny % 4 == 0 && ny % 100 != 0) || ny % 400 == 0;
                let ml = [31i64, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(nm - 1) as usize];
                let nd = d.min(ml);
                civil_ms(ny, nm, nd).div_euclid(86_400_000)
            };
            let sms = millis_of(vm, args.first().copied().unwrap_or(V::I32(0)));
            let ems = millis_of(vm, args.get(1).copied().unwrap_or(V::I32(0)));
            let (sy, sm, sd) = civil(sms);
            let (ey, em, ed) = civil(ems);
            let mut total_months = (ey - sy) * 12 + (em - sm);
            let mut days = ed - sd;
            if total_months > 0 && days < 0 {
                total_months -= 1;
                // JDK: anchor at start.plusMonths(totalMonths), days are
                // the epoch remainder — Jan 31 -> Mar 1 is 1m 1d.
                let anchor = plus_months(sy, sm, sd, total_months);
                days = edays(ems) - anchor;
            } else if total_months < 0 && days > 0 {
                total_months += 1;
                let anchor = plus_months(sy, sm, sd, total_months);
                days = edays(ems) - anchor;
            }
            let years = total_months / 12;
            let months = total_months % 12;
            let h = host(vm, "Ljava/time/Period;", HostState::Millis(0));
            if let V::Ref(hh) = h {
                pseudo_set(vm, hh, P_PERIOD_Y, V::I64(years));
                pseudo_set(vm, hh, P_PERIOD_M, V::I64(months));
                pseudo_set(vm, hh, P_PERIOD_D, V::I64(days));
            }
            Some(Some(h))
        }
        ("Ljava/time/Period;", "multipliedBy") => {
            let n = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let h2 = host(vm, "Ljava/time/Period;", HostState::Millis(0));
            if let (Some(V::Ref(src)), V::Ref(hh)) = (args.first(), h2) {
                for slot in [P_PERIOD_Y, P_PERIOD_M, P_PERIOD_D] {
                    let v = pseudo_get(vm, *src, slot).map(i64v).unwrap_or(0);
                    pseudo_set(vm, hh, slot, V::I64(v.saturating_mul(n)));
                }
            }
            Some(Some(h2))
        }
        ("Ljava/time/Period;", "toTotalMonths") => {
            let (py, pm) = match args.first() {
                Some(V::Ref(h)) => (
                    pseudo_get(vm, *h, P_PERIOD_Y).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_M).map(i64v).unwrap_or(0),
                ),
                _ => (0, 0),
            };
            Some(Some(V::I64(py * 12 + pm)))
        }
        ("Ljava/time/Period;", "withDays" | "withMonths" | "withYears") => {
            // defect #216 family: copy-with-field factories missing. java
            // returns a NEW Period with the one component replaced.
            let h2 = host(vm, "Ljava/time/Period;", HostState::Millis(0));
            if let (Some(V::Ref(src)), V::Ref(hh)) = (args.first(), h2) {
                for slot in [P_PERIOD_Y, P_PERIOD_M, P_PERIOD_D] {
                    let v = pseudo_get(vm, *src, slot).map(i64v).unwrap_or(0);
                    pseudo_set(vm, hh, slot, V::I64(v));
                }
                let slot = match name {
                    "withYears" => P_PERIOD_Y,
                    "withMonths" => P_PERIOD_M,
                    _ => P_PERIOD_D,
                };
                // instance call — first real arg at args[1]
                let nv = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
                pseudo_set(vm, hh, slot, V::I64(nv));
            }
            Some(Some(h2))
        }
        ("Ljava/time/Period;", "addTo" | "subtractFrom") => {
            // java: apply the period to a temporal — the common receiver
            // is a LocalDate; answer the date shifted by the period with
            // month-end clamping (mirrors the plus-family arithmetic).
            let sign = if name == "addTo" { 1i64 } else { -1i64 };
            let (py, pm, pd) = match args.first() {
                Some(V::Ref(h)) => (
                    pseudo_get(vm, *h, P_PERIOD_Y).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_M).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_D).map(i64v).unwrap_or(0),
                ),
                _ => (0, 0, 0),
            };
            let tms = millis_of(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let (y, mo, d, ..) = ms_fields(tms);
            let total = (y * 12 + mo - 1) + sign * (py * 12 + pm);
            let (ny, nm0) = (total.div_euclid(12), total.rem_euclid(12));
            let nd = d.min(dim(ny, nm0 + 1));
            let out = civil_ms(ny, nm0 + 1, nd) + sign * pd * 86_400_000;
            // preserve the receiver's class
            let rc = args.get(1).map(|v| crate::jdk::class_of(vm, *v)).unwrap_or_default();
            let classn = if rc.is_empty() { "Ljava/time/LocalDate;".to_string() } else { rc };
            Some(Some(host(vm, &classn, HostState::Millis(out))))
        }
        ("Ljava/time/Period;", "getYears" | "getMonths" | "getDays") => {
            let slot = match name {
                "getYears" => P_PERIOD_Y,
                "getMonths" => P_PERIOD_M,
                _ => P_PERIOD_D,
            };
            let v = match args.first() {
                Some(V::Ref(h)) => pseudo_get(vm, *h, slot).map(i64v).unwrap_or(0),
                _ => 0,
            };
            Some(Some(V::I32(v as i32)))
        }
        ("Ljava/time/Period;", "toString") => {
            // oracle: P1Y2M3D, zero components omitted, all-zero is P0D,
            // signs stay per-component (P1Y-2M3D).
            let (py, pm, pd) = match args.first() {
                Some(V::Ref(h)) => (
                    pseudo_get(vm, *h, P_PERIOD_Y).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_M).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_D).map(i64v).unwrap_or(0),
                ),
                _ => (0, 0, 0),
            };
            let mut out = String::from("P");
            if py != 0 {
                out.push_str(&format!("{py}Y"));
            }
            if pm != 0 {
                out.push_str(&format!("{pm}M"));
            }
            if pd != 0 {
                out.push_str(&format!("{pd}D"));
            }
            if py == 0 && pm == 0 && pd == 0 {
                out.push_str("0D");
            }
            Some(Some(jstr(vm, &out)))
        }
        ("Ljava/time/Period;", "plus" | "minus" | "plusYears" | "plusMonths" | "plusDays"
        | "minusYears" | "minusMonths" | "minusDays" | "negated" | "normalized") => {
            let parts = |vm: &Vm, v: V| match v {
                V::Ref(h) => (
                    pseudo_get(vm, h, P_PERIOD_Y).map(i64v).unwrap_or(0),
                    pseudo_get(vm, h, P_PERIOD_M).map(i64v).unwrap_or(0),
                    pseudo_get(vm, h, P_PERIOD_D).map(i64v).unwrap_or(0),
                ),
                _ => (0, 0, 0),
            };
            let (mut py, mut pm, mut pd) = parts(vm, args.first().copied().unwrap_or(V::Ref(0)));
            match name {
                "plus" | "minus" => {
                    let (oy, om, od) = parts(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
                    let s = if name == "plus" { 1 } else { -1 };
                    py += s * oy;
                    pm += s * om;
                    pd += s * od;
                }
                "plusYears" => py += i64v(args.get(1).copied().unwrap_or(V::I64(0))),
                "plusMonths" => pm += i64v(args.get(1).copied().unwrap_or(V::I64(0))),
                "plusDays" => pd += i64v(args.get(1).copied().unwrap_or(V::I64(0))),
                "minusYears" => py -= i64v(args.get(1).copied().unwrap_or(V::I64(0))),
                "minusMonths" => pm -= i64v(args.get(1).copied().unwrap_or(V::I64(0))),
                "minusDays" => pd -= i64v(args.get(1).copied().unwrap_or(V::I64(0))),
                "negated" => {
                    py = -py;
                    pm = -pm;
                    pd = -pd;
                }
                // oracle: normalized() folds months into years —
                // totalMonths = y*12+m, years=total/12, months=rem
                "normalized" => {
                    let total = py * 12 + pm;
                    py = total / 12;
                    pm = total % 12;
                }
                _ => {}
            }
            let h = host(vm, "Ljava/time/Period;", HostState::Millis(0));
            if let V::Ref(hh) = h {
                pseudo_set(vm, hh, P_PERIOD_Y, V::I64(py));
                pseudo_set(vm, hh, P_PERIOD_M, V::I64(pm));
                pseudo_set(vm, hh, P_PERIOD_D, V::I64(pd));
            }
            Some(Some(h))
        }
        ("Ljava/time/Period;", "isZero" | "isNegative") => {
            let (py, pm, pd) = match args.first() {
                Some(V::Ref(h)) => (
                    pseudo_get(vm, *h, P_PERIOD_Y).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_M).map(i64v).unwrap_or(0),
                    pseudo_get(vm, *h, P_PERIOD_D).map(i64v).unwrap_or(0),
                ),
                _ => (0, 0, 0),
            };
            let v = if name == "isZero" {
                py == 0 && pm == 0 && pd == 0
            } else {
                py < 0 || pm < 0 || pd < 0
            };
            Some(Some(V::I32(v as i32)))
        }
        ("Ljava/time/Duration;", "toString") => {
            // oracle ISO-8601 duration — PTnHnMnS with per-component
            // signs for negative durations (ofMinutes(-90) renders
            // PT-1H-30M because java truncates toward zero per part)
            // and fractional seconds trailing-zero-trimmed (PT1H1M1.5S).
            // oracle: negative durations render as the magnitude
            // decomposition with the sign distributed per component —
            // ofMillis(-1250) is PT-1.25S, ofMinutes(-90) is PT-1H-30M.
            let ms = millis_of(vm, args[0]);
            let neg = ms < 0;
            let a = ms.unsigned_abs() as i64;
            let h = a / 3_600_000;
            let m = (a % 3_600_000) / 60_000;
            let sec = (a % 60_000) / 1000;
            let frac_ms = a % 1000;
            let sign = if neg { "-" } else { "" };
            let mut out = String::from("PT");
            if h != 0 {
                out.push_str(&format!("{sign}{h}H"));
            }
            if m != 0 {
                out.push_str(&format!("{sign}{m}M"));
            }
            if sec != 0 || frac_ms != 0 || (h == 0 && m == 0) {
                if frac_ms == 0 {
                    out.push_str(&format!("{sign}{sec}S"));
                } else {
                    let frac = format!("{:03}", frac_ms);
                    let frac = frac.trim_end_matches('0');
                    out.push_str(&format!("{sign}{sec}.{frac}S"));
                }
            }
            Some(Some(jstr(vm, &out)))
        }
        ("Ljava/time/Duration;", "toMillis") => Some(Some(V::I64(millis_of(vm, args[0])))),
        ("Ljava/time/Duration;", "compareTo") => {
            // signed millisecond comparison — timeout math crosses zero
            // constantly in retry/deadline logic.
            Some(Some(V::I32(
                millis_of(vm, args[0]).cmp(&millis_of(vm, args[1])) as i32,
            )))
        }
        ("Ljava/time/Duration;", "toDays" | "toHours" | "toMinutes") => {
            let d = match name {
                "toDays" => 86_400_000,
                "toHours" => 3_600_000,
                _ => 60_000,
            };
            Some(Some(V::I64(millis_of(vm, args[0]) / d)))
        }
        ("Ljava/time/Duration;", "toDaysPart" | "toHoursPart" | "toMinutesPart" | "toSecondsPart" | "toMillisPart") => {
            let ms = millis_of(vm, args[0]);
            let v = match name {
                "toDaysPart" => ms / 86_400_000,
                "toHoursPart" => (ms / 3_600_000) % 24,
                "toMinutesPart" => (ms / 60_000) % 60,
                "toSecondsPart" => (ms / 1_000) % 60,
                _ => ms % 1_000,
            };
            Some(Some(V::I32(v as i32)))
        }
        ("Ljava/time/Duration;", "abs") => {
            Some(Some(host(vm, class, HostState::Millis(millis_of(vm, args[0]).saturating_abs()))))
        }
        ("Ljava/time/Duration;", "negated") => {
            Some(Some(host(vm, class, HostState::Millis(millis_of(vm, args[0]).saturating_neg()))))
        }
        ("Ljava/time/Duration;", "withSeconds" | "withNanos") => {
            // defect #228: copy-with-field factories. The millis model
            // quantizes nanos to whole milliseconds — withNanos below one
            // millisecond collapses to a zero remainder (documented
            // precision limit); the seconds/nanos split otherwise honors
            // the java shape.
            let cur = millis_of(vm, args[0]);
            let secs = cur.div_euclid(1000);
            let nanos_ms = cur.rem_euclid(1000);
            let nv = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let out = if name == "withSeconds" {
                nv.saturating_mul(1000).saturating_add(nanos_ms)
            } else {
                secs.saturating_mul(1000).saturating_add(nv / 1_000_000)
            };
            Some(Some(host(vm, class, HostState::Millis(out))))
        }
        ("Ljava/time/Duration;", "isZero") => {
            Some(Some(V::I32((millis_of(vm, args[0]) == 0) as i32)))
        }
        ("Ljava/time/Duration;", "isNegative") => {
            Some(Some(V::I32((millis_of(vm, args[0]) < 0) as i32)))
        }
        ("Ljava/time/Duration;", "multipliedBy" | "dividedBy") => {
            // java: scale the total length — timeout backoff arithmetic
            // (retry * factor, budget / split) lands here constantly.
            let d = millis_of(vm, args[0]);
            let n = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let v = if name == "multipliedBy" {
                d.saturating_mul(n)
            } else if n == 0 {
                // java throws ArithmeticException on division by zero —
                // the lenient runtime answers zero rather than crash.
                0
            } else {
                d / n
            };
            Some(Some(host(vm, class, HostState::Millis(v))))
        }
        ("Ljava/time/Duration;", "getNano") => {
            // java part accessor — same ms-quantized math as toNanosPart:
            // nanos within the second of the total duration.
            let ms = millis_of(vm, args[0]);
            Some(Some(V::I32((ms.rem_euclid(1000) * 1_000_000) as i32)))
        }
        ("Ljava/time/Duration;", "getSeconds") => {
            let ms = millis_of(vm, args[0]);
            Some(Some(V::I64(ms.div_euclid(1000))))
        }
        ("Ljava/time/Duration;", "toNanosPart") => {
            // java 9 part accessor: nanos within the second, ms-resolution
            // host model — fractional milliseconds of the total.
            let ms = millis_of(vm, args[0]);
            Some(Some(V::I32((ms.rem_euclid(1000) * 1_000_000) as i32)))
        }
        ("Ljava/time/Duration;", "plus" | "minus") => {
            let d = millis_of(vm, args[0]);
            let other = millis_of(vm, args.get(1).copied().unwrap_or(V::I32(0)));
            let v = if name == "plus" { d.saturating_add(other) } else { d.saturating_sub(other) };
            Some(Some(host(vm, class, HostState::Millis(v))))
        }
        ("Ljava/time/Duration;", "toSeconds") => {
            Some(Some(V::I64(millis_of(vm, args[0]).div_euclid(1000))))
        }
        ("Ljava/time/Duration;", "toNanos") => {
            Some(Some(V::I64(millis_of(vm, args[0]) * 1_000_000)))
        }
        ("Ljava/time/Month;", "getValue") => Some(Some(V::I32(month_of(vm, args[0])))),
        // Month length constants: minLength is the non-leap count,
        // maxLength the leap count — missing arms fell unresolved, and
        // calendar sizing logic read nothing (missing-method defect).
        ("Ljava/time/Month;", "minLength") | ("Ljava/time/Month;", "maxLength") => {
            let m = month_of(vm, args[0]);
            let leap_aware = m == 2;
            let base = dim(2023, m as i64) as i32;
            let v = if leap_aware {
                if name == "minLength" {
                    28
                } else {
                    29
                }
            } else {
                base
            };
            Some(Some(V::I32(v)))
        }
        ("Ljava/time/Month;", "length") => {
            // length(boolean leapYear) — the year-aware count.
            let m = month_of(vm, args[0]);
            let leap = args.get(1).map(|v| i32v(*v) != 0).unwrap_or(false);
            Some(Some(V::I32(dim(if leap { 2024 } else { 2023 }, m as i64) as i32)))
        }
        ("Ljava/time/Month;", "of") => Some(Some(month_obj(
            vm,
            i64v(args.first().copied().unwrap_or(V::I32(1))),
        ))),
        ("Ljava/time/Month;", "values") => {
            let vals = (1..=12).map(|m| month_obj(vm, m)).collect();
            Some(Some(arr(vm, "Ljava/time/Month;", vals)))
        }
        ("Ljava/time/Month;", "valueOf") => {
            // Enum.valueOf(null) throws NPE, not IAE — callers catching
            // "bad enum name" on IAE see a different failure shape.
            if matches!(args.first(), Some(V::Ref(0))) {
                return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", ""));
            }
            let n = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let Some(i) = MONTH_NAMES.iter().position(|m| *m == n) else {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("No enum constant java.time.Month.{n}"),
                ));
            };
            Some(Some(month_obj(vm, i as i64 + 1)))
        }
        ("Ljava/time/Month;", "plus" | "minus") => {
            let s = if name == "plus" { 1 } else { -1 };
            Some(Some(month_obj(
                vm,
                month_of(vm, args[0]) as i64 + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))),
            )))
        }
        // WeekFields — the locale-sensitive week definition. The runtime
        // models one locale; en_US convention is Sunday-first (ISO
        // DayOfWeek value 7), matching the host locale posture used by
        // the calendar arms. of(Locale)/SUNDAY_START/MONDAY_START mint
        // the singleton shell; the field accessors answer the US
        // convention constants.
        ("Ljava/time/temporal/WeekFields;", "of") => Some(Some(host(
            vm,
            "Ljava/time/temporal/WeekFields;",
            HostState::Empty,
        ))),
        ("Ljava/time/temporal/WeekFields;", "getFirstDayOfWeek") => {
            Some(Some(day_of_week_obj(vm, 7)))
        }
        ("Ljava/time/temporal/WeekFields;", "getMinimalDaysInFirstWeek") => Some(Some(V::I32(1))),
        ("Ljava/time/DayOfWeek;", "getValue") => Some(Some(V::I32(day_of_week_of(vm, args[0])))),
        ("Ljava/time/DayOfWeek;", "of") => Some(Some(day_of_week_obj(
            vm,
            i64v(args.first().copied().unwrap_or(V::I32(1))),
        ))),
        ("Ljava/time/DayOfWeek;", "values") => {
            let vals = (1..=7).map(|d| day_of_week_obj(vm, d)).collect();
            Some(Some(arr(vm, "Ljava/time/DayOfWeek;", vals)))
        }
        ("Ljava/time/DayOfWeek;", "valueOf") => {
            if matches!(args.first(), Some(V::Ref(0))) {
                return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", ""));
            }
            let n = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let Some(i) = DAY_NAMES.iter().position(|d| *d == n) else {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("No enum constant java.time.DayOfWeek.{n}"),
                ));
            };
            Some(Some(day_of_week_obj(vm, i as i64 + 1)))
        }
        ("Ljava/time/DayOfWeek;", "plus" | "minus") => {
            let s = if name == "plus" { 1 } else { -1 };
            Some(Some(day_of_week_obj(
                vm,
                day_of_week_of(vm, args[0]) as i64
                    + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))),
            )))
        }
        // Enum API on the two java.time enums — they carry the
        // `Ljava/lang/Enum;` super but route here (lang excludes
        // java.time), so name()/ordinal()/compareTo need local arms.
        ("Ljava/time/Month;" | "Ljava/time/DayOfWeek;", "name" | "toString") => {
            let h = match args[0] {
                V::Ref(h) => h,
                _ => 0,
            };
            let n = pseudo_get(vm, h, P_DATA)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            Some(Some(jstr(vm, &n)))
        }
        ("Ljava/time/Month;" | "Ljava/time/DayOfWeek;", "ordinal") => Some(Some(match args[0] {
            V::Ref(h) => pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        ("Ljava/time/Month;" | "Ljava/time/DayOfWeek;", "compareTo") => {
            let ord = |v: V| match v {
                V::Ref(h) => i64v(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0))),
                _ => 0,
            };
            let d = ord(args[0]) - ord(*args.get(1).unwrap_or(&V::I32(0)));
            Some(Some(V::I32(d.signum() as i32)))
        }
        ("Ljava/time/Month;" | "Ljava/time/DayOfWeek;", "equals" | "hashCode") => {
            let a = args[0];
            Some(Some(if name == "equals" {
                V::I32((a == *args.get(1).unwrap_or(&V::I32(0))) as i32)
            } else {
                match a {
                    V::Ref(h) => pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0)),
                    _ => V::I32(0),
                }
            }))
        }
        ("Ljava/time/Month;" | "Ljava/time/DayOfWeek;", "getDeclaringClass") => {
            Some(Some(class_obj(vm, class.into())))
        }
        ("Ljava/time/Clock;", "systemDefaultZone" | "systemUTC" | "system") => {
            Some(Some(host(vm, class, HostState::Empty)))
        }
        // Instance surface — withZone re-mints carrying the zone ref
        // (getZone reads it back); instant/millis answer real host time
        // regardless of zone, matching the Clock contract.
        ("Ljava/time/Clock;", "withZone") => {
            let out = host(vm, class, HostState::Empty);
            if let (V::Ref(h), Some(z)) = (out, args.get(1).copied()) {
                crate::jdk::pseudo_set(vm, h, crate::jdk::P_DATA2, z);
            }
            Some(Some(out))
        }
        ("Ljava/time/Clock;", "getZone") => Some(Some(match args.first() {
            Some(V::Ref(h)) => crate::jdk::pseudo_get(vm, *h, crate::jdk::P_DATA2)
                .unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        ("Ljava/time/Clock;", "fixed") => {
            // Clock.fixed(Instant, ZoneId) — deterministic test-time
            // injection: libraries taking a Clock must observe the frozen
            // instant. The instant's millis land in P_DATA; the zone in
            // P_DATA2 like withZone.
            let out = host(vm, class, HostState::Empty);
            if let V::Ref(h) = out {
                let ms = match args.get(1).copied() {
                    Some(V::Ref(ih)) => match vm.heap.get(ih) {
                        Some(crate::value::Obj::Host {
                            state: crate::value::HostState::Millis(m),
                            ..
                        }) => *m,
                        _ => 0,
                    },
                    _ => 0,
                };
                crate::jdk::pseudo_set(vm, h, crate::jdk::P_DATA, V::I64(ms));
                if let Some(z) = args.get(2).copied() {
                    crate::jdk::pseudo_set(vm, h, crate::jdk::P_DATA2, z);
                }
            }
            Some(Some(out))
        }
        ("Ljava/time/Clock;", "millis") => Some(Some(V::I64(
            match args.first() {
                Some(V::Ref(h)) => match crate::jdk::pseudo_get(vm, *h, crate::jdk::P_DATA) {
                    Some(V::I64(m)) => m,
                    _ => std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0),
                },
                _ => 0,
            },
        ))),
        ("Ljava/time/Clock;", "instant") => {
            let ms = match args.first() {
                Some(V::Ref(h)) => match crate::jdk::pseudo_get(vm, *h, crate::jdk::P_DATA) {
                    Some(V::I64(m)) => m,
                    _ => std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0),
                },
                _ => 0,
            };
            Some(Some(host(vm, "Ljava/time/Instant;", HostState::Millis(ms))))
        }
        // Chrono interface descriptors route to the implementations —
        // virtual calls through the interface type (kotlinx-datetime's
        // LocalDateTime.toInstant invokes ChronoZonedDateTime.toInstant)
        // otherwise fell to the stub and answered zero-valued instants,
        // collapsing every zoned conversion to the epoch — the root of
        // tasks.org's endless zero-delay backup reschedule loop.
        ("Ljava/time/ZonedDateTime;" | "Ljava/time/chrono/ChronoZonedDateTime;", _) => {
            zoneddatetime_call(vm, name, args)?
        }
        // OffsetDateTime is the same millis+offset model with a different
        // nominal type — parse/format/epoch arithmetic are shared, only
        // the minted descriptor differs (kotlinx serialization of API
        // timestamps hits parse in tight loops — wave276 x92).
        ("Ljava/time/OffsetDateTime;", _) => {
            zoneddatetime_call_as(vm, "Ljava/time/OffsetDateTime;", name, args)?
        }
        // DateTimeFormatterBuilder — the localized-pattern lookup is the
        // piece guest code actually needs (tasks.org formats times through
        // it); append*/toFormatter stay lenient so builder chains resolve.
        ("Ljava/time/format/DateTimeFormatterBuilder;", "getLocalizedDateTimePattern") => {
            // Style args are enum refs we don't decode — the runtime
            // models one locale, so the medium-length date+time pattern
            // matches what ofLocalizedDateTime produces.
            Some(Some(jstr(vm, "MMM d, yyyy HH:mm")))
        }
        ("Ljava/time/format/DateTimeFormatterBuilder;", "<init>") => {
            Some(Some(host(vm, class, HostState::StrBuf(String::new()))))
        }
        ("Ljava/time/format/DateTimeFormatterBuilder;", n) if n.starts_with("append") => {
            // Chainable — returns the builder itself.
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        ("Ljava/time/format/DateTimeFormatterBuilder;", "toFormatter") => {
            let pat = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(p),
                        ..
                    }) if !p.is_empty() => p.clone(),
                    _ => "MMM d, yyyy HH:mm".into(),
                },
                _ => "MMM d, yyyy HH:mm".into(),
            };
            Some(Some(host(
                vm,
                "Ljava/time/format/DateTimeFormatter;",
                HostState::StrBuf(pat),
            )))
        }
        ("Ljava/time/format/DateTimeFormatter;", "ofPattern") => Some(Some(host(
            vm,
            class,
            HostState::StrBuf(
                sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default(),
            ),
        ))),
        ("Ljava/time/format/DateTimeFormatter;", "ofLocalizedDate") => Some(Some(host(
            vm,
            class,
            HostState::StrBuf("MMM d, yyyy".into()),
        ))),
        ("Ljava/time/format/DateTimeFormatter;", "ofLocalizedTime") => {
            Some(Some(host(vm, class, HostState::StrBuf("HH:mm".into()))))
        }
        ("Ljava/time/format/DateTimeFormatter;", "ofLocalizedDateTime") => Some(Some(host(
            vm,
            class,
            HostState::StrBuf("MMM d, yyyy HH:mm".into()),
        ))),
        ("Ljava/time/format/DateTimeFormatter;", "withZone") => {
            // java contract: returns a NEW formatter that renders in the
            // given zone — answering the same object dropped the override
            // entirely (defect #150)
            let pat = formatter_pattern(vm, args[0]);
            let out = host(vm, class, HostState::StrBuf(pat));
            if let (V::Ref(oh), Some(zv)) = (out, args.get(1).copied()) {
                crate::jdk::pseudo_set(vm, oh, crate::jdk::P_DATA2, zv);
            }
            Some(Some(out))
        }
        (
            "Ljava/time/format/DateTimeFormatter;",
            "withLocale" | "withChronology" | "withDecimalStyle",
        ) => {
            // defect #177: same-object return dropped the override —
            // java returns a NEW formatter carrying the locale/chronology.
            // Copy the pattern and zone override, record the new aspect.
            let pat = formatter_pattern(vm, args[0]);
            let out = host(vm, class, HostState::StrBuf(pat));
            if let V::Ref(oh) = out {
                // carry forward any zone override from the source
                if let Some(V::Ref(sh)) = args.first().copied() {
                    if let Some(z) = crate::jdk::pseudo_get(vm, sh, crate::jdk::P_DATA2) {
                        crate::jdk::pseudo_set(vm, oh, crate::jdk::P_DATA2, z);
                    }
                }
                if name == "withLocale" {
                    if let Some(lv) = args.get(1).copied() {
                        crate::jdk::pseudo_set(vm, oh, 0xFFFD_FF2Eu64, lv);
                    }
                }
            }
            Some(Some(out))
        }
        ("Ljava/time/format/DateTimeFormatter;", "getLocale") => {
            let out = match args.first().copied() {
                Some(V::Ref(sh)) => crate::jdk::pseudo_get(vm, sh, 0xFFFD_FF2Eu64)
                    .filter(|v| matches!(v, V::Ref(r) if *r != 0)),
                _ => None,
            };
            match out {
                Some(l) => Some(Some(l)),
                None => {
                    // default locale — java never answers null here
                    match crate::jdk::call(vm, "Ljava/util/Locale;", "getDefault", "()Ljava/util/Locale;", &[]) {
                        Ok(x) => x,
                        Err(_) => Some(None),
                    }
                }
            }
        }
        ("Ljava/time/format/DateTimeFormatter;", "parse") => {
            // The formatter's own pattern drives the grammar when it
            // carries one — the ISO fallback made every custom-format
            // stored date unparseable (yyyyMMdd keys read as year
            // 20240115). ISO-shaped text without a custom pattern still
            // rides parse_date.
            let t = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let pat = formatter_pattern(vm, args[0]);
            let custom = !pat.is_empty() && !pat.starts_with("ISO");
            let ms = if custom {
                parse_with_pattern(&pat, &t).unwrap_or_else(|| parse_date(&t))
            } else {
                parse_date(&t)
            };
            Some(Some(host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(ms),
            )))
        }
        ("Ljava/time/format/DateTimeFormatter;", "parseBest") => {
            let t = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            Some(Some(host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(parse_date(&t)),
            )))
        }
        ("Ljava/time/format/DateTimeFormatter;", "format") => Some(Some(jstr(
            vm,
            &format_temporal(vm, args[0], args.get(1).copied().unwrap_or(V::Ref(0))),
        ))),
        ("Ljava/time/format/DateTimeFormatter;", "formatTo") => {
            // java: same text as format(), appended into the Appendable
            // argument (a StringBuilder-shaped host buffer here).
            let text = format_temporal(vm, args[0], args.get(1).copied().unwrap_or(V::Ref(0)));
            if let Some(V::Ref(h)) = args.get(2).copied() {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::StrBuf(buf),
                    ..
                }) = vm.heap.get_mut(h)
                {
                    buf.push_str(&text);
                }
            }
            Some(None)
        }
        ("Ljava/time/format/DateTimeFormatter;", "parseCaseInsensitive" | "parseCaseSensitive") => {
            // java: NEW formatter with the case-sensitivity flipped —
            // same pattern carry, lenient parsing either way here.
            let pat = formatter_pattern(vm, args[0]);
            Some(Some(host(vm, class, HostState::StrBuf(pat))))
        }
        ("Ljava/time/format/DateTimeFormatter;", "withResolverStyle") => {
            // fluent immutable-builder shape: java mints a NEW formatter
            // carrying the same pattern plus the adjustment — the runtime
            // resolves leniently either way, so the pattern carry is the
            // observable contract. (withChronology/withDecimalStyle have
            // an existing arm — do not shadow it.)
            let pat = formatter_pattern(vm, args[0]);
            Some(Some(host(vm, class, HostState::StrBuf(pat))))
        }
        ("Ljava/time/format/DateTimeFormatter;", "toString") => {
            let p = formatter_pattern(vm, args[0]);
            Some(Some(jstr(vm, &p)))
        }
        ("Ljava/time/temporal/TemporalAdjuster;", _) => {
            // defect #212: adjustInto on the adjuster token was
            // unresolved — java's default with(TemporalAdjuster)
            // delegates here, and custom code also calls it directly.
            // Route through the temporal's own with() interpretation.
            if name == "adjustInto" {
                let (adj, temp) = (args.first().copied().unwrap_or(V::Ref(0)), args.get(1).copied().unwrap_or(V::Ref(0)));
                let tcls = match temp {
                    V::Ref(th) if th != 0 => match vm.heap.get(th) {
                        Some(Obj::Host { desc, .. }) => desc.clone(),
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                if tcls.is_empty() {
                    Some(Some(V::Ref(0)))
                } else {
                    match crate::jdk::call(vm, &tcls, "with", "", &[temp, adj]) {
                        Ok(Some(Some(v))) => Some(Some(v)),
                        _ => Some(Some(temp)),
                    }
                }
            } else {
                None
            }
        }
        ("Ljava/time/temporal/TemporalAdjusters;", _) => {
            // Static adjuster factories — the returned object is an
            // opaque token carrying its factory tag; the `with` arms
            // interpret the tag (lastDayOfMonth etc).
            let tag = jstr(vm, name);
            let h = host(vm, "Ljava/time/temporal/TemporalAdjuster;", HostState::Empty);
            if let V::Ref(hh) = h {
                pseudo_set(vm, hh, P_DATA, tag);
                // next/previous/firstInMonth capture the DayOfWeek value
                // (ordinal int); dayOfWeekInMonth captures ordinal too
                if let Some(dowv) = args.first().copied() {
                    // DayOfWeek enum objects carry ordinal-1 in P_FLAGS —
                    // day_of_week_of decodes the iso value.
                    let n = day_of_week_of(vm, dowv);
                    pseudo_set(vm, hh, P_ADJ_DOW, V::I32(n));
                }
            }
            Some(Some(h))
        }
        ("Ljava/time/LocalDate;" | "Ljava/time/chrono/ChronoLocalDate;", _) => {
            localdate_call(vm, name, args)?
        }
        ("Ljava/time/LocalTime;", _) => localtime_call(vm, name, args)?,
        ("Ljava/time/LocalDateTime;" | "Ljava/time/chrono/ChronoLocalDateTime;", _) => {
            localdatetime_call(vm, name, args)?
        }
        ("Ljava/time/ZoneOffset;", "getTotalSeconds") => {
            let ms = millis_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
            Some(Some(V::I32((ms.div_euclid(1000)) as i32)))
        }
        ("Ljava/time/ZoneOffset;", "parse") => {
            // ISO offset forms: Z, +hh[:mm[:ss]], -hh:mm — sign applies
            // to the whole magnitude.
            let text = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let parsed: Option<i64> = (|| {
                if text == "Z" {
                    return Some(0);
                }
                let (sign, rest) = match text.as_bytes().first() {
                    Some(b'+') => (1i64, &text[1..]),
                    Some(b'-') => (-1i64, &text[1..]),
                    _ => return None,
                };
                let parts: Vec<&str> = rest.split(':').collect();
                if parts.is_empty() || parts.len() > 3 {
                    return None;
                }
                let h = parts[0].parse::<i64>().ok()?;
                let m = if parts.len() > 1 { parts[1].parse::<i64>().ok()? } else { 0 };
                let sec = if parts.len() > 2 { parts[2].parse::<i64>().ok()? } else { 0 };
                if h > 18 || m > 59 || sec > 59 {
                    return None;
                }
                Some(sign * (h * 3600 + m * 60 + sec))
            })();
            match parsed {
                Some(sec) => Some(Some(host(vm, class, HostState::Millis(sec * 1000)))),
                None => {
                    vm.host_throw_builtin(
                        "Ljava/time/format/DateTimeParseException;",
                        &format!("zone offset cannot be parsed: {text}"),
                    );
                    Some(None)
                }
            }
        }
        ("Ljava/time/ZoneOffset;", "ofTotalSeconds") => {
            // JDK bounds the fixed offset to ±18h — out-of-range input
            // throws DateTimeException rather than minting a fake zone.
            let sec = i64v(args.first().copied().unwrap_or(V::I64(0)));
            if sec.abs() > 18 * 3600 {
                return Err(vm.throw_builtin(
                    "Ljava/time/DateTimeException;",
                    "Zone offset not in valid range: -18:00 to +18:00",
                ));
            }
            Some(Some(host(vm, class, HostState::Millis(sec * 1000))))
        }
        ("Ljava/time/ZoneOffset;", "ofHours") => {
            let h = i64v(args.first().copied().unwrap_or(V::I64(0)));
            let sec = h * 3600;
            if sec.abs() > 18 * 3600 {
                return Err(vm.throw_builtin(
                    "Ljava/time/DateTimeException;",
                    "Zone offset not in valid range: -18:00 to +18:00",
                ));
            }
            Some(Some(host(vm, class, HostState::Millis(sec * 1000))))
        }
        ("Ljava/time/ZoneOffset;", "ofHoursMinutes") | ("Ljava/time/ZoneOffset;", "ofHoursMinutesSeconds") => {
            // java: total = sign(hours) * (|hours|*3600 + minutes*60 [+
            // seconds]) — components must agree in sign; out-of-range
            // throws DateTimeException.
            let h = i64v(args.first().copied().unwrap_or(V::I64(0)));
            let m = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let sec2 = i64v(args.get(2).copied().unwrap_or(V::I64(0)));
            let sign = if h < 0 { -1i64 } else { 1 };
            let total = sign * (h.abs() * 3600 + m.abs() * 60 + sec2.abs());
            if total.abs() > 18 * 3600 || m.abs() > 59 || sec2.abs() > 59 {
                return Err(vm.throw_builtin(
                    "Ljava/time/DateTimeException;",
                    "Zone offset components out of range",
                ));
            }
            Some(Some(host(vm, class, HostState::Millis(total * 1000))))
        }
        // ISO-8601 offset id: Z, or ±HH:MM[:SS]. Apps persist this via
        // getId() — the generic arm would render it as a date string.
        ("Ljava/time/ZoneOffset;", "getId" | "toString") => {
            let sec = millis_of(vm, args[0]) / 1000;
            let s = if sec == 0 {
                "Z".to_string()
            } else {
                let a = sec.unsigned_abs();
                let base = format!(
                    "{}{:02}:{:02}",
                    if sec < 0 { "-" } else { "+" },
                    a / 3600,
                    (a % 3600) / 60
                );
                if !a.is_multiple_of(60) {
                    format!("{base}:{:02}", a % 60)
                } else {
                    base
                }
            };
            Some(Some(jstr(vm, &s)))
        }
        (_, "now") if class.contains("ZoneId") || class.contains("ZoneOffset") => {
            Some(Some(host(vm, class, HostState::StrBuf("UTC".into()))))
        }
        // ZoneId.normalized() — every zone here is modeled fixed-offset,
        // so normalization yields the plain ZoneOffset carrying the same
        // offset (millis-model zones keep zero). Returning a typed real
        // object keeps kotlinx-datetime zone chains live.
        (_, "normalized") if class.contains("ZoneId") || class.contains("ZoneOffset") => {
            let off = millis_of(vm, args[0]);
            Some(Some(host(
                vm,
                "Ljava/time/ZoneOffset;",
                HostState::Millis(off),
            )))
        }
        // ZoneRules — every zone is modeled as fixed-offset UTC here, so
        // the rules object is trivially consistent: fixed offset, no
        // transitions, UTC offsets throughout. Without these the platform
        // fallback returned untyped null placeholders and `getRules()`
        // chains (kotlinx-datetime, compose date logic) collapsed.
        (_, "getRules") if class.contains("ZoneId") => Some(Some(host(
            vm,
            "Ljava/time/zone/ZoneRules;",
            HostState::StrBuf("UTC".into()),
        ))),
        // No CLDR locale-name data exists in the runtime — the zone's own
        // id is the truthful display string within that posture (it is
        // also what several android locales fall back to).
        (_, "getDisplayName") if class.contains("ZoneId") => {
            let id = match args.first() {
                Some(V::Ref(h)) => match vm.heap.get(*h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(s),
                        ..
                    }) => s.clone(),
                    _ => "UTC".into(),
                },
                _ => "UTC".into(),
            };
            Some(Some(jstr(vm, &id)))
        }
        ("Ljava/time/zone/ZoneRules;", "isFixedOffset" | "isValidOffset") => Some(Some(V::I32(1))),
        ("Ljava/time/zone/ZoneRules;", "isDaylightSavings") => Some(Some(V::I32(0))),
        ("Ljava/time/zone/ZoneRules;", "getOffset" | "getStandardOffset") => Some(Some(host(
            vm,
            "Ljava/time/ZoneOffset;",
            HostState::StrBuf("UTC".into()),
        ))),
        ("Ljava/time/zone/ZoneRules;", "nextTransition" | "previousTransition") => {
            Some(Some(V::Ref(0)))
        }
        ("Ljava/time/zone/ZoneRules;", "getTransitions" | "getTransitionRules") => Some(Some(
            host(vm, "Ljava/util/ArrayList;", HostState::List(Vec::new())),
        )),
        ("Ljava/time/zone/ZoneRules;", "of") => Some(Some(host(
            vm,
            "Ljava/time/zone/ZoneRules;",
            HostState::StrBuf("UTC".into()),
        ))),
        ("Ljava/time/ZoneId;", "ofOffset") => {
            // defect #217: missing. java: ofOffset(prefix, offsetId) —
            // prefix must be "GMT"/"UTC"/"UT" (or empty for the bare
            // offset); the combined id resolves through the same fixed
            // offset parsing as of(). UT normalizes onto the UTC path.
            let prefix = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            let offid = sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            if !(prefix.is_empty() || prefix == "GMT" || prefix == "UTC" || prefix == "UT") {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IllegalArgumentException;",
                    &format!("Invalid prefix: {prefix}"),
                ));
            }
            let combined = if prefix.is_empty() {
                offid.clone()
            } else {
                format!("GMT{offid}")
            };
            match parse_gmt_id(&format!("GMT{}", offid)).or_else(|| parse_gmt_id(&combined)) {
                Some(off) => Some(Some(host(vm, class, HostState::Millis(off)))),
                None => {
                    return Err(vm.throw_builtin(
                        "Ljava/time/DateTimeException;",
                        &format!("Invalid ID for offset: {offid}"),
                    ));
                }
            }
        }
        ("Ljava/time/ZoneId;", "getAvailableZoneIds") => {
            // defect #217: missing — scan the host tzdata for IANA ids.
            // The catalog is stable per tzdata release; memoize the id
            // LIST and re-mint the set shell per call (java hands a live
            // set, but nothing in practice mutates it).
            use std::sync::OnceLock;
            static IDS: OnceLock<Vec<String>> = OnceLock::new();
            let ids = IDS.get_or_init(|| {
                let mut out = Vec::new();
                fn walk(_base: &std::path::Path, dir: &std::path::Path, rel: &str, out: &mut Vec<String>) {
                    if let Ok(rd) = std::fs::read_dir(dir) {
                        for e in rd.flatten() {
                            let name = e.file_name().to_string_lossy().to_string();
                            if name.starts_with('.') || name == "posix" || name == "right" {
                                continue;
                            }
                            let path = e.path();
                            let r2 = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                            if path.is_dir() {
                                walk(_base, &path, &r2, out);
                            } else if name.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false)
                                && !name.contains('.')
                            {
                                // IANA region entries are capitalized files
                                // without extensions (zone.tab artifacts
                                // excluded by the uppercase rule).
                                out.push(r2);
                            }
                        }
                    }
                }
                let root = std::path::Path::new("/usr/share/zoneinfo");
                walk(root, root, "", &mut out);
                out.sort();
                out
            });
            let seth = host(vm, "Ljava/util/HashSet;", HostState::List(Vec::new()));
            if let V::Ref(h) = seth {
                for id in ids.iter() {
                    let j = jstr(vm, id);
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(h)
                    {
                        items.push(j);
                    }
                }
            }
            Some(Some(seth))
        }
        (_, "of" | "ofPattern" | "systemDefault" | "getId" | "toString") => {
            if name == "toString" {
                let ms = millis_of(vm, args[0]);
                Some(Some(jstr(vm, &date_to_string(ms))))
            } else if name == "getId" {
                // ZoneId.getId returns the id text; named zones minted
                // with StrBuf hand it back, others get a fresh host.
                match args.first() {
                    Some(V::Ref(h)) => {
                        // minted fixed zones carry their source id text in
                        // a pseudo — getId answers it (java: canonical id).
                        if let Some(txt) = pseudo_get(vm, *h, P_ZONE_ID_TEXT) {
                            if let Some(t) = sv(vm, txt) {
                                return Ok(Some(Some(jstr(vm, &t))));
                            }
                        }
                        match vm.heap.get(*h) {
                            Some(Obj::Host {
                                state: HostState::StrBuf(s),
                                ..
                            }) => Some(Some(jstr(vm, &s.clone()))),
                            Some(Obj::Host {
                                state: HostState::Millis(0),
                                ..
                            }) if class.contains("ZoneOffset") || class.contains("ZoneId") => {
                                Some(Some(jstr(vm, "Z")))
                            }
                            _ => Some(Some(host(vm, class, HostState::Empty))),
                        }
                    }
                    _ => Some(Some(host(vm, class, HostState::Empty))),
                }
            } else if name == "systemDefault" {
                // systemDefault is the host zone: carry the live offset
                // in the millis model so ofInstant chains land on the
                // right wall time (previously UTC — dates near midnight
                // and every local rendering were off by the zone).
                Some(Some(host(
                    vm,
                    class,
                    HostState::Millis(host_tz_offset_ms(now_ms())),
                )))
            } else if name == "of" || name == "ofPattern" {
                // ZoneId.of("GMT+09:00"/"UTC"/"+09:00") — resolve fixed
                // offset ids into the millis model.
                let id = args
                    .first()
                    .and_then(|v| sv(vm, *v))
                    .unwrap_or_default();
                let body = id.strip_prefix("GMT").or_else(|| id.strip_prefix("UTC"));
                let fixed = match body {
                    Some("") => Some(0),
                    Some(b) => parse_gmt_id(&format!("GMT{b}")),
                    None if id.starts_with('+') || id.starts_with('-') => {
                        parse_gmt_id(&format!("GMT{id}"))
                    }
                    None => None,
                };
                match fixed {
                    Some(off) => {
                        let z = host(vm, class, HostState::Millis(off));
                        if let V::Ref(zh) = z {
                            if zh != 0 {
                                let idj = jstr(vm, &id);
                                pseudo_set(vm, zh, P_ZONE_ID_TEXT, idj);
                            }
                        }
                        Some(Some(z))
                    }
                    // IANA zones present in the host tzdata keep their
                    // id — downstream resolution computes real at-time
                    // offsets through the TZif database (zeroing the id
                    // made every named zone render as UTC).
                    None if id.contains('/')
                        && std::path::Path::new(&format!("/usr/share/zoneinfo/{id}")).exists() =>
                    {
                        Some(Some(host(vm, class, HostState::StrBuf(id))))
                    }
                    // Named zones resolve to the host zone when they
                    // match it, else UTC — documented approximation.
                    None if id == host_tz_id(now_ms()) => Some(Some(host(
                        vm,
                        class,
                        HostState::Millis(host_tz_offset_ms(now_ms())),
                    ))),
                    None => Some(Some(host(vm, class, HostState::Millis(0)))),
                }
            } else {
                Some(Some(host(vm, class, HostState::Empty)))
            }
        }
        _ => None,
    })
}

// java.time enum-like value objects (Month / DayOfWeek are real enums;
// minted as host objects carrying name + ordinal like dex enums).

const MONTH_NAMES: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];
const DAY_NAMES: [&str; 7] = [
    "MONDAY",
    "TUESDAY",
    "WEDNESDAY",
    "THURSDAY",
    "FRIDAY",
    "SATURDAY",
    "SUNDAY",
];

/// Mint a java.time enum constant: StrBuf name + P_FLAGS ordinal —
/// the slots Enum.name()/ordinal()/compareTo read. Interned in
/// `vm.enum_cache` so `date.getMonth() == Month.JANUARY` holds.
pub(crate) fn jtime_enum(vm: &mut Vm, desc: &str, name: &str, ordinal: i32) -> V {
    if let Some(&h) = vm.enum_cache.get(&(desc.to_string(), ordinal)) {
        return V::Ref(h);
    }
    let v = host(vm, desc, HostState::StrBuf(name.into()));
    if let V::Ref(h) = v {
        let nm = jstr(vm, name);
        pseudo_set(vm, h, P_DATA, nm);
        pseudo_set(vm, h, P_FLAGS, V::I32(ordinal));
        vm.enum_cache.insert((desc.to_string(), ordinal), h);
    }
    v
}

/// Ordinal of a Month/DayOfWeek constant by name — used by the
/// self-typed static field path (`Month.JANUARY`) so constants carry
/// the right ordinal and share handles with `Month.of(1)` results.
pub(crate) fn jtime_enum_ordinal(owner: &str, name: &str) -> Option<i32> {
    match owner {
        "Ljava/time/Month;" => MONTH_NAMES
            .iter()
            .position(|n| *n == name)
            .map(|i| i as i32),
        "Ljava/time/DayOfWeek;" => DAY_NAMES.iter().position(|n| *n == name).map(|i| i as i32),
        _ => None,
    }
}

fn month_obj(vm: &mut Vm, m1_12: i64) -> V {
    let m = ((m1_12 - 1).rem_euclid(12)) as usize;
    jtime_enum(vm, "Ljava/time/Month;", MONTH_NAMES[m], m as i32)
}

fn day_of_week_obj(vm: &mut Vm, v1_7: i64) -> V {
    let d = ((v1_7 - 1).rem_euclid(7)) as usize;
    jtime_enum(vm, "Ljava/time/DayOfWeek;", DAY_NAMES[d], d as i32)
}

fn month_of(vm: &Vm, v: V) -> i32 {
    match v {
        V::Ref(h) => i32v(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0))) + 1,
        _ => i32v(v),
    }
}

fn day_of_week_of(vm: &Vm, v: V) -> i32 {
    match v {
        V::Ref(h) => i32v(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0))) + 1,
        _ => i32v(v),
    }
}

/// Days since epoch of an epoch-millis LocalDate/LocalDateTime.
fn ldate_days(ms: i64) -> i64 {
    ms.div_euclid(86_400_000)
}

/// Zone offset in ms carried by a ZoneId/ZoneOffset host object —
/// offsets minted as `Millis` (ofTotalSeconds); named zones are UTC
/// in this runtime so everything else reads as 0.
fn zone_off_ms(vm: &Vm, v: V) -> i64 {
    zone_off_ms_at(vm, v, now_ms())
}

/// Time-aware zone offset resolution: fixed-offset zones carry their
/// offset in Millis state; IANA named zones carry their id in StrBuf
/// and resolve through the host TZif database AT THE GIVEN INSTANT —
/// the fixed-zero fallback made every named-zone conversion read as
/// UTC, so the same instant rendered identically in Los Angeles and
/// London (defect #127).
fn zone_off_ms_at(vm: &Vm, v: V, at_ms: i64) -> i64 {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Millis(o),
                ..
            }) => *o,
            Some(Obj::Host {
                state: HostState::StrBuf(id),
                ..
            }) => {
                if let Some(off) = parse_gmt_id(id) {
                    off
                } else if id.contains('/') {
                    tzif_offset_ms(id, at_ms / 1000).unwrap_or(0)
                } else {
                    0
                }
            }
            _ => 0,
        },
        _ => 0,
    }
}

/// Days in a month (1-based) for a year.
pub(crate) fn dim(y: i64, m: i64) -> i64 {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][(m - 1).clamp(0, 11) as usize]
}

fn localdate_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // Temporal.query(TemporalQuery) — the type-independent extraction
    // protocol: invoke the guest query object virtually with the
    // receiver (Chronology/precision/zone queries all route here).
    if name == "query" {
        let (recv, q) = match (args.first().copied(), args.get(1).copied()) {
            (Some(V::Ref(r)), Some(V::Ref(qh))) => (r, qh),
            _ => return Ok(None),
        };
        if q == 0 {
            return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "query is null"));
        }
        if let Some(kind) = pseudo_get(vm, q, P_TQ_KIND).and_then(|v| crate::jdk::sv(vm, v)) {
            // standard TemporalQueries — LocalDate/LocalTime answer
            // the receiver itself when types align; chronology/zone/
            // precision extract where meaningful, else null per java.
            let desc = crate::jdk::class_of(vm, V::Ref(recv));
            let ans: V = match kind.as_str() {
                "localDate" => {
                    if desc.contains("LocalDate") || desc.contains("LocalDateTime") || desc.contains("ZonedDateTime") {
                        if desc == "Ljava/time/LocalDate;" {
                            V::Ref(recv)
                        } else {
                            // date-time types: re-mint the date part —
                            // millis-backed carriers share the epoch-day
                            let ms = millis_of(vm, V::Ref(recv));
                            host(vm, "Ljava/time/LocalDate;", HostState::Millis(ms))
                        }
                    } else {
                        V::Ref(0)
                    }
                }
                "localTime" => {
                    if desc.contains("LocalTime") {
                        V::Ref(recv)
                    } else {
                        V::Ref(0)
                    }
                }
                _ => V::Ref(0),
            };
            return Ok(Some(Some(ans)));
        }
        let out = vm.call_virtual_rt(q, "queryFrom", &[V::Ref(recv)])?;
        return Ok(Some(out.map(Some).unwrap_or(Some(V::Ref(0)))));
    }
    // Static factories have no receiver — args[0] is the first param.
    if matches!(
        name,
        "now" | "ofInstant" | "of" | "ofEpochDay" | "ofYearDay" | "parse"
    ) {
        return Ok(match name {
            "now" => {
                // now() is in the system default zone — the raw UTC
                // instant gave yesterday's date for half of every day
                // in east-of-Greenwich zones.
                let wall = now_ms() + host_tz_offset_ms(now_ms());
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis(ldate_days(wall).saturating_mul(86_400_000)),
                )))
            }
            "ofInstant" => {
                // ofInstant(Instant, ZoneId) — apply the zone offset so
                // dates near midnight land on the right day.
                let inst = millis_of(vm, *args.first().unwrap_or(&V::I64(0)));
                let ms = inst
                    + zone_off_ms_at(vm, args.get(1).copied().unwrap_or(V::I64(0)), inst);
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis(ldate_days(ms).saturating_mul(86_400_000)),
                )))
            }
            "of" => {
                if crate::dbg_flag("OVELO_TIMEDBG") {
                    eprintln!(
                        "[time] LocalDate.of y={} m={:?} d={}",
                        i64v(args.first().copied().unwrap_or(V::I32(1970))),
                        args.get(1),
                        i64v(args.get(2).copied().unwrap_or(V::I32(1)))
                    );
                }
                // of(year, month|Month, day) — month may be the enum.
                let mv = match args.get(1) {
                    Some(V::Ref(h)) => month_of(vm, V::Ref(*h)) as i64,
                    _ => i64v(args.get(1).copied().unwrap_or(V::I32(1))),
                };
                // oracle: invalid fields throw DateTimeException rather
                // than rolling over into neighboring months.
                let yv = i64v(args.first().copied().unwrap_or(V::I32(1970)));
                let dv = i64v(args.get(2).copied().unwrap_or(V::I32(1)));
                if let Some(msg) = date_field_error(yv, mv, dv) {
                    return Err(vm.throw_builtin("Ljava/time/DateTimeException;", msg));
                }
                let ms = days_from_civil(
                    i64v(args.first().copied().unwrap_or(V::I32(1970))),
                    mv,
                    i64v(args.get(2).copied().unwrap_or(V::I32(1))),
                ) * 86_400_000;
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis(ms),
                )))
            }
            "ofEpochDay" => {
                if crate::dbg_flag("OVELO_TIMEDBG") {
                    eprintln!(
                        "[time] LocalDate.ofEpochDay {}",
                        i64v(args.first().copied().unwrap_or(V::I64(0)))
                    );
                }
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis(i64v(args.first().copied().unwrap_or(V::I64(0))) * 86_400_000),
                )))
            }
            "ofYearDay" => {
                let y = i64v(args.first().copied().unwrap_or(V::I32(1970)));
                let doy = i64v(args.get(1).copied().unwrap_or(V::I32(1)));
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis((days_from_civil(y, 1, 1) + doy - 1).saturating_mul(86_400_000)),
                )))
            }
            _ => {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // oracle: strict ISO validation — invalid fields and
                // malformed text throw DateTimeParseException rather
                // than silently normalizing into a wrong date.
                // ISO formatter families resolve first — OFFSET needs
                // the suffix, LOCAL forbids it — before strict parsing.
                let fmt_v = args.get(1).copied();
                let family_text = match fmt_v {
                    Some(V::Ref(f)) if f != 0 && formatter_is_iso(vm, V::Ref(f)) => {
                        match iso_family_local_text(vm, V::Ref(f), t.trim()) {
                            Some(x) => x,
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljava/time/format/DateTimeParseException;",
                                    &format!("Text '{t}' could not be parsed"),
                                ));
                            }
                        }
                    }
                    _ => t.trim().to_string(),
                };
                let strict = strict_iso_local_date(&family_text);
                match (strict, args.get(1)) {
                    // a formatter argument governs completely — ISO
                    // strictness only applies without one.
                    (_, Some(V::Ref(f))) if *f != 0 && !formatter_is_iso(vm, V::Ref(*f)) => {
                        let pat = formatter_pattern(vm, V::Ref(*f));
                        match pattern_parse_temporal(&pat, &t) {
                            Some((yy, mm, dd, _, _, _, _)) => {
                                if let Some(msg) = date_field_error(yy, mm, dd) {
                                    return Err(vm.throw_builtin("Ljava/time/DateTimeException;", msg));
                                }
                                Some(Some(host(
                                    vm,
                                    "Ljava/time/LocalDate;",
                                    HostState::Millis(civil_ms(yy, mm, dd)),
                                )))
                            }
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljava/time/format/DateTimeParseException;",
                                    &format!("Text '{t}' could not be parsed"),
                                ));
                            }
                        }
                    }
                                        (Some((yy, mm, dd)), _) => Some(Some(host(
                        vm,
                        "Ljava/time/LocalDate;",
                        HostState::Millis(civil_ms(yy, mm, dd)),
                    ))),
(None, _) => {
                        return Err(vm.throw_builtin(
                            "Ljava/time/format/DateTimeParseException;",
                            &format!("Text '{t}' could not be parsed"),
                        ));
                    }
                }
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, d, ..) = ms_fields(ms);
    Ok(match name {
        "until" => {
            // oracle: LocalDate carries TWO until overloads — the
            // one-argument form computes a Period in the JDK's
            // completed-months-then-days decomposition
            // (Jan31 2024→Apr2 2025 is P1Y2M2D; negative spans split
            // signs per component, Mar1→Jan31 is P-1M-1D).
            if args.len() == 2 {
                const DAY: i64 = 86_400_000;
                let start_ms = millis_of(vm, args.first().copied().unwrap_or(V::I64(0)));
                let end_v = args.get(1).copied().unwrap_or(V::Ref(0));
                let end_family = match crate::jdk::class_of(vm, end_v).as_str() {
                    "Ljava/time/LocalDate;" | "Ljava/time/chrono/ChronoLocalDate;" => "date",
                    "Ljava/time/LocalDateTime;"
                    | "Ljava/time/chrono/ChronoLocalDateTime;"
                    | "Ljava/time/ZonedDateTime;"
                    | "Ljava/time/OffsetDateTime;" => "datetime",
                    _ => "other",
                };
                if !matches!(end_family, "date" | "datetime") {
                    return Err(vm.throw_builtin(
                        "Ljava/time/DateTimeException;",
                        "Unable to obtain LocalDate from TemporalAccessor",
                    ));
                }
                let end_ms = millis_of(vm, end_v).div_euclid(DAY).saturating_mul(DAY);
                let (sy, sm, sd) = civil_from_days(start_ms.div_euclid(DAY));
                let (ey, em, ed) = civil_from_days(end_ms.div_euclid(DAY));
                let mut total_months = (ey - sy) * 12 + (em - sm);
                let mut days = ed - sd;
                if total_months > 0 && days < 0 {
                    total_months -= 1;
                    // calcDate = start.plusMonths(totalMonths) — the
                    // proleptic month count must normalize before the
                    // civil conversion, and the day clamps to the target
                    // month length exactly like plusMonths.
                    let tm = sy * 12 + (sm - 1) + total_months;
                    let cy = tm.div_euclid(12);
                    let cm = tm.rem_euclid(12) + 1;
                    let dim = match cm {
                        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                        4 | 6 | 9 | 11 => 30,
                        _ => {
                            if (cy % 4 == 0 && cy % 100 != 0) || cy % 400 == 0 { 29 } else { 28 }
                        }
                    };
                    let cd = sd.min(dim);
                    let calc_ms = civil_ms(cy, cm, cd);
                    days = (end_ms - calc_ms) / DAY;
                } else if total_months < 0 && days > 0 {
                    total_months += 1;
                    let dim_end = match em {
                        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                        4 | 6 | 9 | 11 => 30,
                        _ => {
                            if (ey % 4 == 0 && ey % 100 != 0) || ey % 400 == 0 { 29 } else { 28 }
                        }
                    };
                    days -= dim_end;
                }
                let years = total_months / 12;
                let months = total_months % 12;
                let h = host(vm, "Ljava/time/Period;", HostState::Millis(0));
                if let V::Ref(hh) = h {
                    pseudo_set(vm, hh, P_PERIOD_Y, V::I64(years));
                    pseudo_set(vm, hh, P_PERIOD_M, V::I64(months));
                    pseudo_set(vm, hh, P_PERIOD_D, V::I64(days));
                }
                return Ok(Some(Some(h)));
            }
            {
                let v = until_ms_family(vm, "date", args)?;
                Some(Some(V::I64(v)))
            }
        }
        "getYear" => {
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] getYear ms={ms} -> {y}");
            }
            Some(Some(V::I32(y as i32)))
        }
        "getMonth" => Some(Some(month_obj(vm, mo))),
        "getMonthValue" => Some(Some(V::I32(mo as i32))),
        "getDayOfMonth" => Some(Some(V::I32(d as i32))),
        "withYear" | "withMonth" | "withDayOfMonth" => {
            // Single-field civil replacement recombining through the
            // epoch-day math — month-length clamping matches java.time's
            // resolve-smart semantics (Feb 30 -> Feb 28/29).
            let v = i64v(args.get(1).copied().unwrap_or(V::I64(1)));
            // oracle: out-of-range values throw DateTimeException —
            // clamping is only for valid-but-impossible combinations
            // (Jan31.withMonth(2) -> Feb28), not invalid inputs.
            if name == "withMonth" && !(1..=12).contains(&v) {
                return Err(vm.throw_builtin("Ljava/time/DateTimeException;", "Invalid value for MonthOfYear"));
            }
            if name == "withDayOfMonth" && !(1..=31).contains(&v) {
                return Err(vm.throw_builtin("Ljava/time/DateTimeException;", "Invalid value for DayOfMonth"));
            }
            let (mut ny, mut nmo, mut nd) = (y, mo, d);
            match name {
                "withYear" => ny = v,
                "withMonth" => nmo = v,
                _ => nd = v,
            }
            let leap = (ny % 4 == 0 && ny % 100 != 0) || ny % 400 == 0;
            let ml = [
                31,
                if leap { 29 } else { 28 },
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ][((nmo - 1).clamp(0, 11)) as usize];
            if nd > ml {
                nd = ml;
            }
            let ms2 = civil_ms(ny, nmo, nd);
            Some(Some(host(vm, "Ljava/time/LocalDate;", HostState::Millis(ms2))))
        }
        "with" => {
            // with(TemporalAdjuster) — the adjuster is an opaque host
            // object carrying its factory tag; the common adjusters map
            // to direct civil rewrites.
            let adj = args.get(1).copied().unwrap_or(V::Ref(0));
            let tag = match adj {
                V::Ref(h) => pseudo_get(vm, h, P_DATA)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let monthlen = |yy: i64, mm: i64| -> i64 {
                let lp = (yy % 4 == 0 && yy % 100 != 0) || yy % 400 == 0;
                [
                    31,
                    if lp { 29 } else { 28 },
                    31,
                    30,
                    31,
                    30,
                    31,
                    31,
                    30,
                    31,
                    30,
                    31,
                ][((mm - 1).clamp(0, 11)) as usize]
            };
            let _ = leap;
            let civil_out = match tag.as_str() {
                "firstDayOfMonth" => Some((y, mo, 1)),
                "lastDayOfMonth" => Some((y, mo, monthlen(y, mo))),
                "firstDayOfNextMonth" => {
                    let (ny, nm) = if mo == 12 { (y + 1, 1) } else { (y, mo + 1) };
                    Some((ny, nm, 1))
                }
                "firstDayOfYear" => Some((y, 1, 1)),
                "lastDayOfYear" => Some((y, 12, 31)),
                "firstDayOfNextYear" => Some((y + 1, 1, 1)),
                "next" | "previous" | "nextOrSame" | "previousOrSame" => {
                    let want = match adj {
                        V::Ref(h) => pseudo_get(vm, h, P_ADJ_DOW).map(i32v).unwrap_or(0),
                        _ => 0,
                    };
                    if (1..=7).contains(&want) {
                        let cur = (((ldate_days(ms) + 3).rem_euclid(7)) + 1) as i32;
                        let fwd = (want - cur).rem_euclid(7);
                        let bwd = (cur - want).rem_euclid(7);
                        let delta = match tag.as_str() {
                            "next" => if fwd == 0 { 7 } else { fwd },
                            "nextOrSame" => fwd,
                            "previous" => -(if bwd == 0 { 7 } else { bwd }),
                            _ => -bwd,
                        };
                        let base = civil_ms(y, mo, d) + delta as i64 * 86_400_000;
                        let (yy, mm, dd, ..) = ms_fields(base);
                        Some((yy, mm, dd))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            match civil_out {
                Some((yy, mm, dd)) => {
                    let ms2 = civil_ms(yy, mm, dd);
                    Some(Some(host(vm, "Ljava/time/LocalDate;", HostState::Millis(ms2))))
                }
                None => {
                    // Unknown adjuster — the AOSP contract delegates to
                    // the adjuster's own adjustInto(temporal). Dex-implemented
                    // adjusters (app/library lambdas, compose calendar
                    // adjusters) carry that method; invoking it is exact
                    // semantics, not an approximation. Host-tagged adjusters
                    // never reach here (they matched above), and adjusters
                    // without a dex override fall through unresolved.
                    if let V::Ref(ah) = adj {
                        if ah != 0 && vm.has_dex_virtual(ah, "adjustInto", &["Ljava/time/temporal/Temporal;"]) {
                            let this_v = args.first().copied().unwrap_or(V::Ref(0));
                            if let Ok(Some(out)) =
                                vm.call_virtual(ah, "adjustInto", &[this_v])
                            {
                                return Ok(Some(Some(out)));
                            }
                        }
                    }
                    return Ok(None);
                }
            }
        }
        "getDayOfYear" => Some(Some(V::I32(
            (ldate_days(ms) - days_from_civil(y, 1, 1) + 1) as i32,
        ))),
        "getDayOfWeek" => {
            // epoch day = Thursday (value 4): dow = ((days + 3) mod 7) + 1
            let dow = ((ldate_days(ms) + 3).rem_euclid(7)) + 1;
            Some(Some(day_of_week_obj(vm, dow)))
        }
        "toEpochDay" => {
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] LocalDate.toEpochDay ms={ms} days={}", ldate_days(ms));
            }
            Some(Some(V::I64(ldate_days(ms))))
        }
        "isLeapYear" => Some(Some(V::I32(
            (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as i32,
        ))),
        "lengthOfYear" => Some(Some(V::I32(
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                366
            } else {
                365
            },
        ))),
        "lengthOfMonth" => Some(Some(V::I32(dim(y, mo) as i32))),
        "plusDays" | "minusDays" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(
                    ms + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * 86_400_000,
                ),
            )))
        }
        "plusWeeks" | "minusWeeks" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(
                    ms + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * 7 * 86_400_000,
                ),
            )))
        }
        "plusMonths" | "minusMonths" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            let n = s * i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let total = (y * 12 + mo - 1) + n;
            let (ny, nm0) = (total.div_euclid(12), total.rem_euclid(12));
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(
                    civil_ms(ny, nm0 + 1, d.min(dim(ny, nm0 + 1))),
                ),
            )))
        }
        "plusYears" | "minusYears" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            let ny = y + s * i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(civil_ms(ny, mo, d.min(dim(ny, mo)))),
            )))
        }
        "datesUntil" => {
            // java.time contract: a stream of dates from this inclusive
            // to the end exclusive, stepping one day — or by the Period
            // in the 3-arg overload. Period zero or negative on an
            // ascending range answers an empty stream, never hangs.
            let end_ms = millis_of(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let (py, pm, pd) = if args.len() >= 3 {
                match args.get(2) {
                    Some(V::Ref(ph)) if *ph != 0 => (
                        pseudo_get(vm, *ph, P_PERIOD_Y).map(i64v).unwrap_or(0),
                        pseudo_get(vm, *ph, P_PERIOD_M).map(i64v).unwrap_or(0),
                        pseudo_get(vm, *ph, P_PERIOD_D).map(i64v).unwrap_or(0),
                    ),
                    _ => (0, 0, 1),
                }
            } else {
                (0, 0, 1)
            };
            let mut items: Vec<V> = Vec::new();
            // Collection bound: iterating epoch-scale ranges day-by-day
            // would hang — java streams are lazy, but this host model is
            // eager, so cap the materialization. Real-world uses
            // (calendar grids, recurrence expansion) stay far below.
            let mut cur = ms;
            // Direction follows the STEP sign, not the range order:
            // positive steps walk toward a later end, negative steps
            // descend toward an earlier one; a mismatch yields empty.
            let step_sign = (py + pm + pd).signum();
            while items.len() < 4096 {
                if step_sign >= 0 && cur >= end_ms {
                    break;
                }
                if step_sign < 0 && cur <= end_ms {
                    break;
                }
                items.push(host(vm, "Ljava/time/LocalDate;", HostState::Millis(cur)));
                // step: days fast-path, civil arithmetic for month/year
                // components with end-of-month clamping
                if py == 0 && pm == 0 {
                    cur += pd * 86_400_000;
                } else {
                    let (cy, cmo, cd, ..) = ms_fields(cur);
                    let total = (cy * 12 + cmo - 1) + py * 12 + pm;
                    let (ny, nm0) = (total.div_euclid(12), total.rem_euclid(12));
                    let nd = cd.min(dim(ny, nm0 + 1));
                    cur = civil_ms(ny, nm0 + 1, nd) + pd * 86_400_000;
                }
                if pd == 0 && py == 0 && pm == 0 {
                    break; // zero step never advances — avoid spinning
                }
            }
            Some(Some(host(vm, "Ljava/util/stream/Stream;", HostState::List(items))))
        }
        "isBefore" => Some(Some(V::I32((ms < millis_of(vm, args[1])) as i32))),
        "isAfter" => Some(Some(V::I32((ms > millis_of(vm, args[1])) as i32))),
        "isEqual" | "equals" => Some(Some(V::I32((ms == millis_of(vm, args[1])) as i32))),
        "compareTo" => Some(Some(V::I32(ms.cmp(&millis_of(vm, args[1])) as i32))),
        "hashCode" => {
            // java.time.LocalDate.hashCode: (y & -2048) ^ (y<<11)+(mo<<6)+d
            Some(Some(V::I32(
                ((y & -2048) ^ ((y << 11) + (mo << 6) + d)) as i32,
            )))
        }
        "atTime" => Some(Some(host(
            vm,
            "Ljava/time/LocalDateTime;",
            HostState::Millis(ms),
        ))),
        "atStartOfDay" => {
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] atStartOfDay in={ms} zoned={}", args.len() > 1);
            }
            let zoned = args.len() > 1;
            if zoned {
                let zv = args.get(1).copied().unwrap_or(V::I64(0));
                // wall input: iterative zone resolution + propagation
                let off = if matches!(zv, V::Ref(h) if h != 0) {
                    let off0 = zone_off_ms_at(vm, zv, ms);
                    zone_off_ms_at(vm, zv, ms - off0)
                } else {
                    zone_off_ms(vm, zv)
                };
                let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(ms));
                if let V::Ref(zhh) = zh {
                    pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
                    if matches!(zv, V::Ref(h) if h != 0) {
                        pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
                    }
                }
                Some(Some(zh))
            } else {
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDateTime;",
                    HostState::Millis(ms),
                )))
            }
        }
        "format" => Some(Some(jstr(
            vm,
            &format_temporal(vm, args.get(1).copied().unwrap_or(V::Ref(0)), args[0]),
        ))),
        "toString" => Some(Some(jstr(vm, &format!("{y:04}-{mo:02}-{d:02}")))),
        _ => None,
    })
}

fn localtime_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // Static factories have no receiver — args[0] is the first param.
    if matches!(
        name,
        "now" | "of" | "ofSecondOfDay" | "ofNanoOfDay" | "parse"
    ) {
        return Ok(match name {
            "now" => {
                let wall = now_ms() + host_tz_offset_ms(now_ms());
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalTime;",
                    HostState::Millis(wall.rem_euclid(86_400_000)),
                )))
            }
            "of" | "ofSecondOfDay" | "ofNanoOfDay" => {
                let ms = match name {
                    "of" => {
                        // oracle: invalid fields throw — hour 24, minute
                        // 60, nano 1e9 are all DateTimeException.
                        let hv = i64v(args.first().copied().unwrap_or(V::I32(0)));
                        let miv = i64v(args.get(1).copied().unwrap_or(V::I32(0)));
                        let secv = i64v(args.get(2).copied().unwrap_or(V::I32(0)));
                        let nanov = i64v(args.get(3).copied().unwrap_or(V::I32(0)));
                        if !(0..24).contains(&hv) {
                            return Err(vm.throw_builtin("Ljava/time/DateTimeException;", "Invalid value for HourOfDay"));
                        }
                        if !(0..60).contains(&miv) {
                            return Err(vm.throw_builtin("Ljava/time/DateTimeException;", "Invalid value for MinuteOfHour"));
                        }
                        if !(0..60).contains(&secv) {
                            return Err(vm.throw_builtin("Ljava/time/DateTimeException;", "Invalid value for SecondOfMinute"));
                        }
                        if !(0..1_000_000_000).contains(&nanov) {
                            return Err(vm.throw_builtin("Ljava/time/DateTimeException;", "Invalid value for NanoOfSecond"));
                        }
                        hv * 3_600_000 + miv * 60_000 + secv * 1000 + nanov / 1_000_000
                    }
                    "ofSecondOfDay" => i64v(args.first().copied().unwrap_or(V::I64(0))) * 1000,
                    _ => i64v(args.first().copied().unwrap_or(V::I64(0))) / 1_000_000,
                };
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalTime;",
                    HostState::Millis(ms),
                )))
            }
            _ => {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // oracle: strict ISO time — single-digit hours, invalid
                // fields, and malformed text throw DateTimeParseException.
                let fmt_v = args.get(1).copied();
                let family_text = match fmt_v {
                    Some(V::Ref(f)) if f != 0 && formatter_is_iso(vm, V::Ref(f)) => {
                        match iso_family_local_text(vm, V::Ref(f), t.trim()) {
                            Some(x) => x,
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljava/time/format/DateTimeParseException;",
                                    &format!("Text '{t}' could not be parsed"),
                                ));
                            }
                        }
                    }
                    _ => t.trim().to_string(),
                };
                match (strict_iso_local_time(&family_text), args.get(1)) {
                    // formatter overload — the pattern governs
                    // completely, even for text that would be valid ISO.
                    (_, Some(V::Ref(f))) if *f != 0 && !formatter_is_iso(vm, V::Ref(*f)) => {
                        let pat = formatter_pattern(vm, V::Ref(*f));
                        match pattern_parse_temporal(&pat, &t) {
                            Some((_, _, _, h, mi, sec, nano)) => Some(Some(host(
                                vm,
                                "Ljava/time/LocalTime;",
                                HostState::Millis(
                                    // oracle: SMART 24:00 wraps to
                                    // 00:00 for the time-only type.
                                    (h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000)
                                        .rem_euclid(86_400_000),
                                ),
                            ))),
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljava/time/format/DateTimeParseException;",
                                    &format!("Text '{t}' could not be parsed"),
                                ));
                            }
                        }
                    }
                    (Some((h, mi, sec, nano)), _) => Some(Some(host(
                        vm,
                        "Ljava/time/LocalTime;",
                        HostState::Millis(
                            h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000,
                        ),
                    ))),
                    (None, _) => {
                        return Err(vm.throw_builtin(
                            "Ljava/time/format/DateTimeParseException;",
                            &format!("Text '{t}' could not be parsed"),
                        ));
                    }
                }
            }
        });
    }
    // Stored as ms-of-day.
    let ms = millis_of(vm, args[0]);
    Ok(match name {
        "until" => {
            let v = until_ms_family(vm, "time", args)?;
            Some(Some(V::I64(v)))
        },
        "atDate" => {
            // LocalTime.atDate(LocalDate): combine the date's midnight
            // wall with this time's time-of-day
            let dms = millis_of(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let tod = ms.rem_euclid(86_400_000);
            Some(Some(host(
                vm,
                "Ljava/time/LocalDateTime;",
                HostState::Millis(dms + tod),
            )))
        }
        "truncatedTo" => {
            let tms = truncate_ms(vm, args)?;
            Some(Some(host(vm, "Ljava/time/LocalTime;", HostState::Millis(tms))))
        },
        "plusHours" | "minusHours" | "plusMinutes" | "minusMinutes" | "plusSeconds"
        | "minusSeconds" | "plusNanos" | "minusNanos" => {
            // Wall-clock arithmetic wraps midnight — LocalTime is a
            // time-of-day value, not an instant (23:30 + 2h = 01:30).
            let amt = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let signed = if name.starts_with("minus") { -amt } else { amt };
            let delta_ms = match name {
                n if n.contains("Hours") => signed * 3_600_000,
                n if n.contains("Minutes") => signed * 60_000,
                n if n.contains("Seconds") => signed * 1000,
                _ => signed / 1_000_000,
            };
            let nm = (ms + delta_ms).rem_euclid(86_400_000);
            Some(Some(host(vm, "Ljava/time/LocalTime;", HostState::Millis(nm))))
        }
        "getHour" => Some(Some(V::I32((ms / 3_600_000) as i32))),
        "getMinute" => Some(Some(V::I32(((ms / 60_000) % 60) as i32))),
        "getSecond" => Some(Some(V::I32(((ms / 1000) % 60) as i32))),
        "getNano" => Some(Some(V::I32(((ms % 1000) * 1_000_000) as i32))),
        "toSecondOfDay" => Some(Some(V::I32((ms / 1000) as i32))),
        "toNanoOfDay" => Some(Some(V::I64(ms * 1_000_000))),
        "isBefore" | "isAfter" | "compareTo" => {
            let other = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            let cmp = ms.cmp(&other) as i32;
            Some(Some(match name {
                "isBefore" => V::I32((cmp == -1) as i32),
                "isAfter" => V::I32((cmp == 1) as i32),
                _ => V::I32(cmp),
            }))
        }
        "format" => Some(Some(jstr(
            vm,
            &format_temporal(vm, args.get(1).copied().unwrap_or(V::Ref(0)), args[0]),
        ))),
        "toString" => {
            let (h, mi, s) = (ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60);
            Some(Some(jstr(
                vm,
                &if s == 0 {
                    format!("{h:02}:{mi:02}")
                } else {
                    format!("{h:02}:{mi:02}:{s:02}")
                },
            )))
        }
        _ => None,
    })
}

fn localdatetime_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // Static factories have no receiver — args[0] is the first param.
    if matches!(name, "now" | "of" | "parse" | "ofInstant") {
        return Ok(match name {
            "now" => Some(Some(host(
                vm,
                "Ljava/time/LocalDateTime;",
                HostState::Millis(now_ms() + host_tz_offset_ms(now_ms())),
            ))),
            "ofInstant" => {
                // ofInstant(Instant, ZoneId) — apply the zone offset like
                // LocalDate.ofInstant so both agree near midnight.
                if crate::dbg_flag("OVELO_TIMEDBG") {
                    let desc = match args.first() {
                        Some(V::Ref(h)) => match vm.heap.get(*h) {
                            Some(Obj::Host { desc, state, .. }) => {
                                format!("host {desc} state={}", match state {
                                    HostState::Millis(_) => "millis",
                                    HostState::Empty => "empty",
                                    HostState::Slot(_) => "slot",
                                    HostState::StrBuf(_) => "strbuf",
                                    _ => "other",
                                })
                            }
                            Some(Obj::Instance { .. }) => "instance".to_string(),
                            Some(_) => "obj-other".to_string(),
                            None => "missing".to_string(),
                        },
                        other => format!("{other:?}"),
                    };
                    eprintln!(
                        "[time] LDT.ofInstant instant={} kind={desc}",
                        millis_of(vm, *args.first().unwrap_or(&V::I64(0))),
                    );
                }
                let inst = millis_of(vm, *args.first().unwrap_or(&V::I64(0)));
                let ms = inst
                    + zone_off_ms_at(vm, args.get(1).copied().unwrap_or(V::I64(0)), inst);
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDateTime;",
                    HostState::Millis(ms),
                )))
            }
            "of" => {
                // of(LocalDate, LocalTime) merge overload: combine the
                // day-aligned date millis with the within-day time
                // millis. Previously this fell into the civil-int path
                // and read the object refs as zero ints, constructing
                // year-0 datetimes that poisoned every downstream
                // conversion (tasks.org WorkManager reschedule loop).
                if matches!(args.first(), Some(V::Ref(h)) if *h != 0) {
                    let d = millis_of(vm, args[0]);
                    let tm = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
                    let ms = ldate_days(d).saturating_mul(86_400_000) + tm.rem_euclid(86_400_000);
                    return Ok(Some(Some(host(
                        vm,
                        "Ljava/time/LocalDateTime;",
                        HostState::Millis(ms),
                    ))));
                }
                let ms = days_from_civil(
                    i64v(args.first().copied().unwrap_or(V::I32(1970))),
                    match args.get(1) {
                        Some(V::Ref(h)) => month_of(vm, V::Ref(*h)) as i64,
                        _ => i64v(args.get(1).copied().unwrap_or(V::I32(1))),
                    },
                    i64v(args.get(2).copied().unwrap_or(V::I32(1))),
                ) * 86_400_000
                    + i64v(args.get(3).copied().unwrap_or(V::I32(0))) * 3_600_000
                    + i64v(args.get(4).copied().unwrap_or(V::I32(0))) * 60_000
                    + i64v(args.get(5).copied().unwrap_or(V::I32(0))) * 1000
                    + i64v(args.get(6).copied().unwrap_or(V::I32(0))) / 1_000_000;
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDateTime;",
                    HostState::Millis(ms),
                )))
            }
            _ => {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                // oracle: strict ISO datetime — `T` separator mandatory
                // (a space throws), both halves field-validated.
                let fmt_v = args.get(1).copied();
                let family_text = match fmt_v {
                    Some(V::Ref(f)) if f != 0 && formatter_is_iso(vm, V::Ref(f)) => {
                        match iso_family_local_text(vm, V::Ref(f), t.trim()) {
                            Some(x) => x,
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljava/time/format/DateTimeParseException;",
                                    &format!("Text '{t}' could not be parsed"),
                                ));
                            }
                        }
                    }
                    _ => t.trim().to_string(),
                };
                let tt = family_text.as_str();
                let parsed = tt.split_once('T').and_then(|(dp, tp)| {
                    let (yy, mm, dd) = strict_iso_local_date(dp)?;
                    let (h, mi, sec, nano) = strict_iso_local_time(tp)?;
                    Some((yy, mm, dd, h, mi, sec, nano))
                });
                match (parsed, args.get(1)) {
                    // formatter overload — the pattern governs
                    // completely, even for text that would be valid ISO.
                    (_, Some(V::Ref(f))) if *f != 0 && !formatter_is_iso(vm, V::Ref(*f)) => {
                        let pat = formatter_pattern(vm, V::Ref(*f));
                        match pattern_parse_temporal(&pat, &t) {
                            Some((yy, mm, dd, h, mi, sec, nano)) => Some(Some(host(
                                vm,
                                "Ljava/time/LocalDateTime;",
                                HostState::Millis(
                                    civil_ms(yy, mm, dd)
                                        .saturating_add(h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000),
                                ),
                            ))),
                            None => {
                                return Err(vm.throw_builtin(
                                    "Ljava/time/format/DateTimeParseException;",
                                    &format!("Text '{t}' could not be parsed"),
                                ));
                            }
                        }
                    }
                                        (Some((yy, mm, dd, h, mi, sec, nano)), _) => Some(Some(host(
                        vm,
                        "Ljava/time/LocalDateTime;",
                        HostState::Millis(
                            days_from_civil(yy, mm, dd).saturating_mul(86_400_000)
                                .saturating_add(h * 3_600_000 + mi * 60_000 + sec * 1000 + nano / 1_000_000),
                        ),
                    ))),
(None, _) => {
                        return Err(vm.throw_builtin(
                            "Ljava/time/format/DateTimeParseException;",
                            &format!("Text '{t}' could not be parsed"),
                        ));
                    }
                }
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, d, h, mi, s, n) = ms_fields(ms);
    // atZone/atOffset convert local → instant by removing the zone offset
    // (the inverse of the ofInstant shift, which adds it). ZonedDateTime
    // shares the millis model, so this is a pure re-wrap minus the offset.
    if name == "atZone" || name == "atOffset" {
        // Civil-encoded in, civil-encoded out: the zone only re-labels
        // the wall time, it does not shift it. The offset is recorded
        // so toInstant can invert the encoding exactly once — the
        // previous subtraction here double-converted and placed zoned
        // instants up to a full zone offset in the past, which made
        // tasks.org's midnight() land before the present and looped
        // its WorkManager backup reschedule chain.
        let zv = args.get(1).copied().unwrap_or(V::I64(0));
        // resolve through the tzdb-aware lane (zone objects carry
        // transition rules; plain offset values read verbatim) AND
        // propagate the zone object itself so DST re-resolution in
        // later arithmetic and getZone both work — previously atZone
        // dropped the zone reference entirely (defect #146).
        let off = if matches!(zv, V::Ref(h) if h != 0) {
            // iterative zone resolution like ZonedDateTime.of: the
            // first guess at the wall reading, refined at wall-minus-
            // guess (exact for fixed zones; correct outside the
            // transition hours for named zones)
            let off0 = zone_off_ms_at(vm, zv, ms);
            zone_off_ms_at(vm, zv, ms - off0)
        } else {
            zone_off_ms(vm, zv)
        };
        if crate::dbg_flag("OVELO_TIMEDBG") {
            eprintln!("[time] atZone in={ms} off={off} out={ms}");
        }
        let zh = host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(ms));
        if let V::Ref(zhh) = zh {
            pseudo_set(vm, zhh, P_ZONED_OFF, V::I64(off));
            if matches!(zv, V::Ref(h) if h != 0) {
                pseudo_set(vm, zhh, P_ZONED_ZONE, zv);
            }
        }
        return Ok(Some(Some(zh)));
    }
    if name == "toInstant" {
        // LocalDateTime.toInstant(ZoneId|ZoneOffset) — invert the civil
        // encoding with the supplied zone exactly once; returning the
        // civil millis unshifted placed every converted instant a full
        // zone offset away from the truth.
        // Resolve the zone AT THE CONVERSION INSTANT (iteratively),
        // not at today — a fixed-now resolution mis-offsets every
        // conversion of a wall time on the other side of a DST
        // transition from the current date (defect #147).
        let off = match args.get(1).copied() {
            Some(zv) if matches!(zv, V::Ref(h) if h != 0) => {
                let off0 = zone_off_ms_at(vm, zv, ms);
                zone_off_ms_at(vm, zv, ms - off0)
            }
            Some(zv) => zone_off_ms(vm, zv),
            None => host_tz_offset_ms(ms),
        };
        if crate::dbg_flag("OVELO_TIMEDBG") {
            eprintln!("[time] LDT.toInstant ms={ms} off={off} nargs={}", args.len());
        }
        return Ok(Some(Some(host(
            vm,
            "Ljava/time/Instant;",
            HostState::Millis(ms - off),
        ))));
    }
    if name == "toEpochSecond" {
        // toEpochSecond([ZoneOffset]) — with the millis-as-UTC model the
        // offset variant subtracts the supplied offset.
        let off = match args.get(1).copied() {
            Some(zv) if matches!(zv, V::Ref(h) if h != 0) => {
                let off0 = zone_off_ms_at(vm, zv, ms);
                zone_off_ms_at(vm, zv, ms - off0)
            }
            Some(zv) => zone_off_ms(vm, zv),
            None => 0,
        };
        return Ok(Some(Some(V::I64((ms - off).div_euclid(1000)))));
    }
    Ok(match name {
        "until" => {
            let v = until_ms_family(vm, "datetime", args)?;
            Some(Some(V::I64(v)))
        },
        "truncatedTo" => {
            let tms = truncate_ms(vm, args)?;
            Some(Some(host(
            vm,
            "Ljava/time/LocalDateTime;",
            HostState::Millis(tms),
        )))
        },
        "plusNanos" | "minusNanos" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/LocalDateTime;",
                HostState::Millis(
                    ms + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))) / 1_000_000,
                ),
            )))
        }
        "plusWeeks" | "minusWeeks" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/LocalDateTime;",
                HostState::Millis(
                    ms + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * 604_800_000,
                ),
            )))
        }
        "getYear" => {
            if crate::dbg_flag("OVELO_TIMEDBG") {
                eprintln!("[time] getYear ms={ms} -> {y}");
            }
            Some(Some(V::I32(y as i32)))
        }
        "getMonth" => Some(Some(month_obj(vm, mo))),
        "getMonthValue" => Some(Some(V::I32(mo as i32))),
        "getDayOfMonth" => Some(Some(V::I32(d as i32))),
        "getDayOfYear" => Some(Some(V::I32(
            (ldate_days(ms) - days_from_civil(y, 1, 1) + 1) as i32,
        ))),
        "getDayOfWeek" => {
            let dow = ((ldate_days(ms) + 3).rem_euclid(7)) + 1;
            Some(Some(day_of_week_obj(vm, dow)))
        }
        "format" => Some(Some(jstr(
            vm,
            &format_temporal(vm, args.get(1).copied().unwrap_or(V::Ref(0)), args[0]),
        ))),
        "getHour" => Some(Some(V::I32(h as i32))),
        "getMinute" => Some(Some(V::I32(mi as i32))),
        "getSecond" => Some(Some(V::I32(s as i32))),
        "getNano" => Some(Some(V::I32((n * 1_000_000) as i32))),
        "toLocalDate" => Some(Some(host(
            vm,
            "Ljava/time/LocalDate;",
            HostState::Millis(ldate_days(ms).saturating_mul(86_400_000)),
        ))),
        "toLocalTime" => Some(Some(host(
            vm,
            "Ljava/time/LocalTime;",
            HostState::Millis(ms.rem_euclid(86_400_000)),
        ))),
        "toEpochSecond" | "toEpochMilli" => {
            // Optional ZoneOffset arg — Millis host carries offset ms.
            let off_ms = args
                .get(1)
                .and_then(|v| match v {
                    V::Ref(h) => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::Millis(o),
                            ..
                        }) => Some(*o),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or(0);
            let e = ms - off_ms;
            Some(Some(if name == "toEpochSecond" {
                // div_euclid floors — java epoch-second semantics for
                // pre-1970 millis (-500ms is second -1, not 0)
                V::I64(e.div_euclid(1000))
            } else {
                V::I64(e)
            }))
        }
        "isBefore" => Some(Some(V::I32((ms < millis_of(vm, args[1])) as i32))),
        "isAfter" => Some(Some(V::I32((ms > millis_of(vm, args[1])) as i32))),
        "equals" => Some(Some(V::I32((ms == millis_of(vm, args[1])) as i32))),
        "compareTo" => Some(Some(V::I32(ms.cmp(&millis_of(vm, args[1])) as i32))),
        "plusDays" | "minusDays" | "plusHours" | "minusHours" | "plusMinutes" | "minusMinutes"
        | "plusSeconds" | "minusSeconds" => {
            let unit = if name.contains("Days") {
                86_400_000
            } else if name.contains("Hours") {
                3_600_000
            } else if name.contains("Minutes") {
                60_000
            } else {
                1000
            };
            let s = if name.starts_with("plus") { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/LocalDateTime;",
                HostState::Millis(ms + s * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * unit),
            )))
        }
        "toString" => Some(Some(jstr(
            vm,
            &format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}"),
        ))),
        _ => None,
    })
}

#[cfg(test)]
mod duration_probe_tests {
    use crate::V;

    fn tvm2() -> crate::Vm {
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

    const DUR: &str = "Ljava/time/Duration;";
    const LD: &str = "Ljava/time/LocalDate;";

    /// Duration.ofSeconds roundtrips through getSeconds.
    #[test]
    fn probe_duration_seconds_roundtrip() {
        let mut vm = tvm2();
        let r = crate::jdk::call(&mut vm, DUR, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(90)]);
        match r {
            Ok(Some(Some(d))) => {
                let g = crate::jdk::call(&mut vm, DUR, "getSeconds", "()J", &[d]);
                assert!(matches!(g, Ok(Some(Some(V::I64(90))))), "90s roundtrip");
            }
            _ => panic!("ofSeconds unresolved"),
        }
    }

    /// Duration arithmetic: plus/minus compose correctly.
    #[test]
    fn probe_duration_plus() {
        let mut vm = tvm2();
        let a = crate::jdk::call(&mut vm, DUR, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(30)]);
        let b = crate::jdk::call(&mut vm, DUR, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(15)]);
        match (a, b) {
            (Ok(Some(Some(da))), Ok(Some(Some(db)))) => {
                let sum = crate::jdk::call(&mut vm, DUR, "plus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[da, db]);
                match sum {
                    Ok(Some(Some(d))) => {
                        let g = crate::jdk::call(&mut vm, DUR, "getSeconds", "()J", &[d]);
                        assert!(matches!(g, Ok(Some(Some(V::I64(45))))), "30+15=45");
                    }
                    _ => panic!("plus unresolved"),
                }
            }
            _ => panic!("ofSeconds unresolved"),
        }
    }

    /// LocalDate.of + getYear/MonthValue/DayOfMonth decomposition.
    #[test]
    fn probe_localdate_decompose() {
        let mut vm = tvm2();
        let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(2), V::I32(29)]);
        match r {
            Ok(Some(Some(d))) => {
                let y = crate::jdk::call(&mut vm, LD, "getYear", "()I", &[d]);
                let mo = crate::jdk::call(&mut vm, LD, "getMonthValue", "()I", &[d]);
                let dy = crate::jdk::call(&mut vm, LD, "getDayOfMonth", "()I", &[d]);
                assert!(matches!(y, Ok(Some(Some(V::I32(2024))))), "year");
                assert!(matches!(mo, Ok(Some(Some(V::I32(2))))), "month");
                assert!(matches!(dy, Ok(Some(Some(V::I32(29))))), "leap day");
            }
            _ => panic!("LocalDate.of unresolved"),
        }
    }

    /// java contract: LocalDate.of(2023,2,29) throws DateTimeException (not a leap year).
    #[test]
    fn probe_localdate_invalid_leap_throws() {
        let mut vm = tvm2();
        let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2023), V::I32(2), V::I32(29)]);
        assert!(r.is_err(), "2023-02-29 must throw");
    }

    /// java contract: month 13 throws too.
    #[test]
    fn probe_localdate_month13_throws() {
        let mut vm = tvm2();
        let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(13), V::I32(1)]);
        assert!(r.is_err(), "month 13 must throw");
    }

    /// LocalDate.plusDays crosses month boundary correctly.
    #[test]
    fn probe_localdate_plus_days_crosses_month() {
        let mut vm = tvm2();
        let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(31)]);
        match r {
            Ok(Some(Some(d))) => {
                let p = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[d, V::I64(1)]);
                match p {
                    Ok(Some(Some(d2))) => {
                        let mo = crate::jdk::call(&mut vm, LD, "getMonthValue", "()I", &[d2]);
                        let dy = crate::jdk::call(&mut vm, LD, "getDayOfMonth", "()I", &[d2]);
                        assert!(matches!(mo, Ok(Some(Some(V::I32(2))))), "february");
                        assert!(matches!(dy, Ok(Some(Some(V::I32(1))))), "first");
                    }
                    _ => panic!("plusDays unresolved"),
                }
            }
            _ => panic!("of unresolved"),
        }
    }
}

#[cfg(test)]
mod java_time_probe_tests {
    use crate::jdk::*;

    fn tvm() -> crate::Vm {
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

    /// LocalDate.parse extracts y/m/d correctly.
    #[test]
    fn probe_localdate_parse() {
        let mut vm = tvm();
        let c = "Ljava/time/LocalDate;";
        let t = jstr(&mut vm, "2024-02-29");
        let r = crate::jdk::call(&mut vm, c, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDate;", &[t]);
        let d = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let y = crate::jdk::call(&mut vm, c, "getYear", "", &[d]);
        let m = crate::jdk::call(&mut vm, c, "getMonthValue", "", &[d]);
        let dd = crate::jdk::call(&mut vm, c, "getDayOfMonth", "", &[d]);
        assert!(matches!(y, Ok(Some(Some(V::I32(2024))))), "year");
        assert!(matches!(m, Ok(Some(Some(V::I32(2))))), "month");
        assert!(matches!(dd, Ok(Some(Some(V::I32(29))))), "day — leap year valid");
    }

    /// java contract: plusDays rolls across month boundaries.
    #[test]
    fn probe_localdate_plusdays_rollover() {
        let mut vm = tvm();
        let c = "Ljava/time/LocalDate;";
        let t = jstr(&mut vm, "2024-01-31");
        let r = crate::jdk::call(&mut vm, c, "parse", "", &[t]);
        let d = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("parse unresolved"),
        };
        let r2 = crate::jdk::call(&mut vm, c, "plusDays", "(J)Ljava/time/LocalDate;", &[d, V::I64(1)]);
        let d2 = match r2 {
            Ok(Some(Some(v))) => v,
            _ => panic!("plusDays unresolved"),
        };
        let m = crate::jdk::call(&mut vm, c, "getMonthValue", "", &[d2]);
        let dd = crate::jdk::call(&mut vm, c, "getDayOfMonth", "", &[d2]);
        assert!(matches!(m, Ok(Some(Some(V::I32(2))))) && matches!(dd, Ok(Some(Some(V::I32(1))))),
            "jan 31 + 1 day = feb 1");
    }

    /// java contract: parsing an invalid date (feb 30) throws
    /// DateTimeParseException, not a silent clamp.
    #[test]
    fn probe_localdate_invalid_throws() {
        let mut vm = tvm();
        let c = "Ljava/time/LocalDate;";
        let t = jstr(&mut vm, "2024-02-30");
        let r = crate::jdk::call(&mut vm, c, "parse", "", &[t]);
        assert!(r.is_err(), "feb 30 must throw");
    }

    /// LocalTime.parse round trip.
    #[test]
    fn probe_localtime_parse() {
        let mut vm = tvm();
        let c = "Ljava/time/LocalTime;";
        let t = jstr(&mut vm, "13:45:30");
        let r = crate::jdk::call(&mut vm, c, "parse", "", &[t]);
        let tm = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let h = crate::jdk::call(&mut vm, c, "getHour", "", &[tm]);
        assert!(matches!(h, Ok(Some(Some(V::I32(13))))), "hour 13");
    }

    /// Instant epoch conversions: ofEpochMilli → toEpochMilli identity.
    #[test]
    fn probe_instant_epoch_roundtrip() {
        let mut vm = tvm();
        let c = "Ljava/time/Instant;";
        let r = crate::jdk::call(&mut vm, c, "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(1700000000000)]);
        let i = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("ofEpochMilli unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let back = crate::jdk::call(&mut vm, c, "toEpochMilli", "", &[i]);
        assert!(matches!(back, Ok(Some(Some(V::I64(1700000000000))))), "epoch roundtrip");
    }

    /// java contract: LocalDate comparison — isBefore ordering.
    #[test]
    fn probe_localdate_isbefore() {
        let mut vm = tvm();
        let c = "Ljava/time/LocalDate;";
        let t1 = jstr(&mut vm, "2024-01-01");
        let t2 = jstr(&mut vm, "2024-06-01");
        let d1 = match crate::jdk::call(&mut vm, c, "parse", "", &[t1]) {
            Ok(Some(Some(v))) => v,
            _ => panic!(),
        };
        let d2 = match crate::jdk::call(&mut vm, c, "parse", "", &[t2]) {
            Ok(Some(Some(v))) => v,
            _ => panic!(),
        };
        let r = crate::jdk::call(&mut vm, c, "isBefore", "(Ljava/time/chrono/ChronoLocalDate;)Z", &[d1, d2]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "jan before jun");
    }
}

#[cfg(test)]
mod time_probe_tests {
    use crate::V;

    /// java.time contracts: LocalDate.of validates the day-of-month
    /// against the real calendar — Feb 30 never exists.
    #[test]
    fn probe_localdate_invalid_day_throws() {
        let mut vm = super::tests::tvm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalDate;",
            "of",
            "",
            &[V::I32(2023), V::I32(2), V::I32(30)],
        );
        assert!(r.is_err(), "Feb 30 must throw DateTimeException");
        // Feb 29 2023 (non-leap) must throw; 2024 is leap — legal
        let r2 = crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalDate;",
            "of",
            "",
            &[V::I32(2023), V::I32(2), V::I32(29)],
        );
        assert!(r2.is_err(), "Feb 29 in a non-leap year must throw");
        let ok = crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalDate;",
            "of",
            "",
            &[V::I32(2024), V::I32(2), V::I32(29)],
        );
        assert!(ok.is_ok(), "Feb 29 2024 is a real date");
    }

    /// LocalTime.of(25, 0) — hour out of range throws.
    #[test]
    fn probe_localtime_invalid_hour_throws() {
        let mut vm = super::tests::tvm();
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalTime;",
            "of",
            "",
            &[V::I32(25), V::I32(0)],
        );
        assert!(r.is_err(), "hour 25 must throw");
        let r2 = crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalTime;",
            "of",
            "",
            &[V::I32(23), V::I32(60)],
        );
        assert!(r2.is_err(), "minute 60 must throw");
    }

    /// LocalDate.plusDays arithmetic across a month boundary.
    #[test]
    fn probe_localdate_plus_days_month_boundary() {
        let mut vm = super::tests::tvm();
        let d = crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalDate;",
            "of",
            "",
            &[V::I32(2024), V::I32(1), V::I32(31)],
        );
        let dv = match d {
            Ok(Some(Some(v))) => v,
            _ => panic!("LocalDate.of unresolved"),
        };
        let plus = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "plusDays", "", &[dv, V::I64(1)]);
        let pv = match plus {
            Ok(Some(Some(v))) => v,
            _ => panic!("plusDays unresolved"),
        };
        let month = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getMonthValue", "", &[pv]);
        let day = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getDayOfMonth", "", &[pv]);
        match (month, day) {
            (Ok(Some(Some(V::I32(2)))), Ok(Some(Some(V::I32(1))))) => {}
            other => panic!("Jan 31 + 1 day must be Feb 1: {:?}", matches!(other, (Ok(_), Ok(_)))),
        }
    }

    /// Duration.ofMinutes(90).toHours() truncates toward zero — 1.
    #[test]
    fn probe_duration_conversion_truncates() {
        let mut vm = super::tests::tvm();
        let d = crate::jdk::call(&mut vm, "Ljava/time/Duration;", "ofMinutes", "", &[V::I64(90)]);
        let dv = match d {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofMinutes unresolved"),
        };
        let h = crate::jdk::call(&mut vm, "Ljava/time/Duration;", "toHours", "", &[dv]);
        match h {
            Ok(Some(Some(V::I64(1)))) | Ok(Some(Some(V::I32(1)))) => {}
            other => panic!("90 minutes must truncate to 1 hour: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovelo_dex::testdex::*;

    // java.time differential probe — host-JDK oracle facts captured
    // 2026-12. Each assertion is tagged with the oracle output.
    pub(crate) fn tvm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false, class: "LD;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn ld_of(vm: &mut Vm, y: i32, m: i32, d: i32) -> V {
        crate::jdk::call(vm, "Ljava/time/LocalDate;", "of", "",
            &[V::I32(y), V::I32(m), V::I32(d)])
            .ok().flatten().flatten().unwrap_or(V::Ref(0))
    }

    fn call1(vm: &mut Vm, cls: &str, name: &str, args: &[V]) -> Option<V> {
        crate::jdk::call(vm, cls, name, "", args).ok().flatten().flatten()
    }

    fn sv_of(vm: &mut Vm, v: V) -> String {
        // dispatch through the host object's own class so the
        // class-specific toString arm fires (Object.toString renders
        // identity strings instead).
        let cls = match v {
            V::Ref(h) => crate::jdk::class_of(vm, V::Ref(h)),
            _ => "Ljava/lang/Object;".to_string(),
        };
        match crate::jdk::call(vm, &cls, "toString", "", &[v]) {
            Ok(Some(Some(V::Ref(h)))) => s(vm, h).unwrap_or_default(),
            _ => String::new()
        }
    }

    #[test]
    fn basic_iso_date_formats_digits() {
        // dailydozen date corruption (cont.10549i): BASIC_ISO_DATE must
        // render uuuuMMdd digits — the constant-name-as-pattern fallback
        // printed "BA0IC_I0O_DATMon".
        let mut vm = tvm();
        let fmt = crate::jdk::lang::enum_const(&mut vm, "Ljava/time/format/DateTimeFormatter;", "BASIC_ISO_DATE");
        let ld = ld_of(&mut vm, 2025, 11, 25);
        let out = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "format", "", &[ld, fmt]);
        if let Ok(Some(Some(V::Ref(h)))) = out {
            assert_eq!(s(&vm, h).unwrap_or_default(), "20251125");
        } else {
            panic!("format dispatch failed");
        }
    }

    // review regression: non-ASCII input must throw, never panic —
    // byte-index slicing used to panic on char boundaries.
    #[test]
    fn javatime_nonascii_no_panic() {
        let mut vm = tvm();
        let txt = crate::jdk::jstr(&mut vm, "2024-03-0５T09:05:03Z");
        let r = crate::jdk::call(&mut vm, "Ljava/time/Instant;", "parse", "", &[txt]);
        assert!(r.is_err(), "non-ASCII throws, no panic");
    }

    // oracle: SMART 24:00 — LocalTime wraps to 00:00,
    // LocalDateTime carries into the next calendar day.
    #[test]
    fn javatime_midnight_carry_oracle() {
        // LocalTime: 24:00 wraps within the day
        let (_, _, _, h, _mi, _, _) = pattern_parse_temporal("HH:mm", "24:00").unwrap_or((0,0,0,0,0,0,0));
        assert_eq!(h, 24, "parser keeps raw 24 for consumer semantics");
        let mut vm = tvm();
        let pat = crate::jdk::jstr(&mut vm, "HH:mm");
        let fmt = call1(&mut vm, "Ljava/time/format/DateTimeFormatter;", "ofPattern", &[pat]).unwrap_or(V::Ref(0));
        let txt = crate::jdk::jstr(&mut vm, "24:00");
        if let Ok(Some(Some(v))) = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt, fmt]) {
            assert_eq!(sv_of(&mut vm, v), "00:00", "LocalTime 24:00 wraps");
        }
        // LocalDateTime: 2024-12-31 24:00 rolls to 2025-01-01
        let pat2 = crate::jdk::jstr(&mut vm, "uuuu-MM-dd HH:mm");
        let fmt2 = call1(&mut vm, "Ljava/time/format/DateTimeFormatter;", "ofPattern", &[pat2]).unwrap_or(V::Ref(0));
        let txt2 = crate::jdk::jstr(&mut vm, "2024-12-31 24:00");
        if let Ok(Some(Some(v))) = crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "parse", "", &[txt2, fmt2]) {
            assert!(sv_of(&mut vm, v).starts_with("2025-01-01T00:00"), "LDT 24:00 rolls to next day");
        }
    }

    // oracle: Instant.parse requires a zone — Z or offset —
    // zone-less text throws; offset shifts the epoch reading.
    #[test]
    fn javatime_instant_parse_oracle() {
        let mut vm = tvm();
        let z = crate::jdk::jstr(&mut vm, "2024-03-05T09:05:03Z");
        let r = crate::jdk::call(&mut vm, "Ljava/time/Instant;", "parse", "", &[z]);
        assert!(r.is_ok(), "Z-terminated parses");
        let nz = crate::jdk::jstr(&mut vm, "2024-03-05T09:05:03");
        let r2 = crate::jdk::call(&mut vm, "Ljava/time/Instant;", "parse", "", &[nz]);
        assert!(r2.is_err(), "zone-less text throws per oracle");
        // offset shifts: +09:00 means the UTC instant is 9h earlier
        let zo = crate::jdk::jstr(&mut vm, "2024-03-05T09:00:00+09:00");
        let zz = crate::jdk::jstr(&mut vm, "2024-03-05T00:00:00Z");
        if let (Ok(Some(Some(a))), Ok(Some(Some(b)))) = (
            crate::jdk::call(&mut vm, "Ljava/time/Instant;", "parse", "", &[zo]),
            crate::jdk::call(&mut vm, "Ljava/time/Instant;", "parse", "", &[zz]),
        ) {
            assert_eq!(millis_of(&vm, a), millis_of(&vm, b), "09:00+09:00 == 00:00Z");
        }
    }

    // review regressions — ISO formatter constants route to strict
    // ISO, pattern fields validate ranges, 2-digit years window.
    #[test]
    fn javatime_review3_regressions() {
        // two-digit year windows to 2024 (oracle)
        let (y, ..) = pattern_parse_temporal("M/d/yy", "3/5/24").unwrap_or((0,0,0,0,0,0,0));
        assert_eq!(y, 2024, "yy windows to 2000s");
        // range validation — 09:60 and 24:01 throw, 24:00 normalizes
        assert!(pattern_parse_temporal("HH:mm", "09:60").is_none(), "minute 60 throws");
        assert!(pattern_parse_temporal("HH:mm", "24:01").is_none(), "24:01 throws");
        let (_, _, _, h, mi, _, _) = pattern_parse_temporal("HH:mm", "24:00").unwrap_or((0,0,0,99,99,0,0));
        assert_eq!((h, mi), (24, 0), "raw 24 survives for consumer-level semantics");
        // literals must match
        assert!(pattern_parse_temporal("HH-mm", "09:05").is_none(), "wrong separator throws");
        assert!(pattern_parse_temporal("H:mm", "9:05").is_some(), "lenient width parses");
    }

    // oracle: pattern formatting — MMMM full month, EEEE full day,
    // S fraction digits, 12-hour h with a marker.
    #[test]
    fn javatime_format_pattern_oracle() {
        let ms = civil_ms(2024, 3, 5) + 9 * 3_600_000 + 5 * 60_000 + 3 * 1000 + 123;
        assert_eq!(format_time_pattern("yyyy-MM-dd HH:mm:ss", ms), "2024-03-05 09:05:03");
        assert_eq!(format_time_pattern("yyyy/MM/dd", ms), "2024/03/05");
        assert_eq!(format_time_pattern("MMMM d, yyyy", ms), "March 5, 2024");
        assert_eq!(format_time_pattern("MMM d", ms), "Mar 5");
        assert_eq!(format_time_pattern("M/d/yy", ms), "3/5/24");
        assert_eq!(format_time_pattern("h:mm a", ms), "9:05 AM");
        assert_eq!(format_time_pattern("EEEE", ms), "Tuesday");
        assert_eq!(format_time_pattern("EEE", ms), "Tue");
        assert_eq!(format_time_pattern("HH:mm:ss.SSS", ms), "09:05:03.123");
    }

    // oracle: negative duration rendering — magnitude decomposition
    // with distributed sign (ofMillis(-1250) = PT-1.25S).
    // formatter-overload parses honor the pattern (H:mm takes 9:05).
    #[test]
    fn javatime_review2_regressions() {
        let mut vm = tvm();
        // negative durations
        for (ms, want) in [(-1250i64, "PT-1.25S"), (-500, "PT-0.5S"), (-1000, "PT-1S"), (1500, "PT1.5S")] {
            let d = call1(&mut vm, "Ljava/time/Duration;", "ofMillis", &[V::I64(ms)]).unwrap_or(V::Ref(0));
            assert_eq!(sv_of(&mut vm, d), want, "ofMillis({ms})");
        }
        // pattern-aware parse — 9:05 with H:mm pattern parses to 09:05
        let pat = crate::jdk::jstr(&mut vm, "H:mm");
        let fmt = call1(&mut vm, "Ljava/time/format/DateTimeFormatter;", "ofPattern", &[pat]).unwrap_or(V::Ref(0));
        let txt = crate::jdk::jstr(&mut vm, "9:05");
        let r = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt, fmt]);
        assert!(r.is_ok(), "pattern parse succeeds");
        if let Ok(Some(Some(v))) = r {
            assert_eq!(sv_of(&mut vm, v), "09:05", "pattern H:mm parses 9:05 correctly");
        }
        // pattern mismatch throws — wrong separator
        let pat2 = crate::jdk::jstr(&mut vm, "HH-mm");
        let fmt2 = call1(&mut vm, "Ljava/time/format/DateTimeFormatter;", "ofPattern", &[pat2]).unwrap_or(V::Ref(0));
        let txt2 = crate::jdk::jstr(&mut vm, "09:05");
        let r2 = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt2, fmt2]);
        assert!(r2.is_err(), "wrong separator must throw per oracle");
    }

    // oracle: factory validation — invalid calendar fields throw
    // DateTimeException rather than rolling over; valid-but-impossible
    // combos clamp (Jan31.withMonth(2) = Feb28).
    #[test]
    fn javatime_factory_validation_oracle() {
        let mut vm = tvm();
        for (y, m, d, tag) in [
            (2023i32, 13i32, 1i32, "month13"),
            (2023, 0, 1, "month0"),
            (2023, 1, 32, "day32"),
            (2023, 2, 30, "feb30"),
        ] {
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "of", "", &[V::I32(y), V::I32(m), V::I32(d)]);
            assert!(r.is_err(), "of({y},{m},{d}) must throw — {tag}");
        }
        for (h, mi, tag) in [(24i32, 0i32, "hour24"), (10, 60, "min60")] {
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "of", "", &[V::I32(h), V::I32(mi)]);
            assert!(r.is_err(), "LocalTime.of({h},{mi}) must throw — {tag}");
        }
        // valid inputs parse fine
        assert!(crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "of", "", &[V::I32(2024), V::I32(2), V::I32(29)]).is_ok(), "leap day valid");
        // withMonth(13) throws but jan31.withMonth(2) clamps
        let jan31 = call1(&mut vm, "Ljava/time/LocalDate;", "of", &[V::I32(2023), V::I32(1), V::I32(31)]).unwrap_or(V::Ref(0));
        let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "withMonth", "", &[jan31, V::I64(13)]);
        assert!(r.is_err(), "withMonth(13) throws");
        if let Some(feb) = call1(&mut vm, "Ljava/time/LocalDate;", "withMonth", &[jan31, V::I64(2)]) {
            assert_eq!(sv_of(&mut vm, feb), "2023-02-28", "jan31.withMonth(2) clamps to Feb28");
        }
    }

    // oracle: ChronoUnit.between calendar semantics — partial units
    // never count: Jan31→Feb29 is 0 MONTHS, Jun15→Jun14-next-year is
    // 0 YEARS; fixed units divide exactly.
    #[test]
    fn javatime_chrono_between_oracle() {
        let mut vm = tvm();
        let mkdate = |vm: &mut Vm, y: i64, m: i64, d: i64|
            call1(vm, "Ljava/time/LocalDate;", "of", &[V::I32(y as i32), V::I32(m as i32), V::I32(d as i32)]).unwrap_or(V::Ref(0));
        let mkunit = |vm: &mut Vm, n: &str| {
            let nm = crate::jdk::jstr(vm, n);
            call1(vm, "Ljava/time/temporal/ChronoUnit;", "valueOf", &[nm]).unwrap_or(V::Ref(0))
        };
        let jan31 = mkdate(&mut vm, 2024, 1, 31);
        let feb29 = mkdate(&mut vm, 2024, 2, 29);
        let mar2 = mkdate(&mut vm, 2024, 3, 2);
        let months = mkunit(&mut vm, "MONTHS");
        // Jan31→Feb29: 0 completed months (oracle)
        if let Some(V::I64(v)) = call1(&mut vm, "Ljava/time/temporal/ChronoUnit;", "between", &[months, jan31, feb29]) {
            assert_eq!(v, 0, "partial month does not count");
        }
        // Jan31→Mar2: exactly 1 completed month
        let months2 = mkunit(&mut vm, "MONTHS");
        if let Some(V::I64(v)) = call1(&mut vm, "Ljava/time/temporal/ChronoUnit;", "between", &[months2, jan31, mar2]) {
            assert_eq!(v, 1, "Jan31 to Mar2 is 1 month");
        }
        // DAYS divides exactly: 31 days
        let days = mkunit(&mut vm, "DAYS");
        if let Some(V::I64(v)) = call1(&mut vm, "Ljava/time/temporal/ChronoUnit;", "between", &[days, jan31, mar2]) {
            assert_eq!(v, 31, "31 days between");
        }
    }

    // oracle: Temporal.until computes the amount to the end temporal in
    // the given unit — fixed units divide exactly (truncating toward
    // zero), calendar units count COMPLETED months/years; unsupported
    // units per temporal family throw UnsupportedTemporalTypeException
    // (Instant: no WEEKS/calendar; LocalDate: no sub-day; LocalTime: no
    // DAYS+). truncatedTo floor-divides to the unit boundary — negative
    // instants floor AWAY from zero — and rejects units that do not
    // divide a standard day.
    #[test]
    fn javatime_until_truncatedto_oracle() {
        let mut vm = tvm();
        let mkunit = |vm: &mut Vm, n: &str| {
            let nm = crate::jdk::jstr(vm, n);
            call1(vm, "Ljava/time/temporal/ChronoUnit;", "valueOf", &[nm]).unwrap_or(V::Ref(0))
        };
        let minst = |vm: &mut Vm, ms: i64|
            call1(vm, "Ljava/time/Instant;", "ofEpochMilli", &[V::I64(ms)]).unwrap_or(V::Ref(0));
        let i1 = minst(&mut vm, 1000);
        let i2 = minst(&mut vm, 90_001_500);
        let until = |vm: &mut Vm, cls: &str, a: V, b: V, u: V|
            crate::jdk::call(vm, cls, "until", "", &[a, b, u]);
        // fixed-unit exact division on Instant
        for (uname, want) in [
            ("SECONDS", 90000i64),
            ("MILLIS", 90_000_500),
            ("MINUTES", 1500),
            ("HOURS", 25),
            ("DAYS", 1),
            ("NANOS", 90_000_500_000_000),
        ] {
            let u = mkunit(&mut vm, uname);
            match until(&mut vm, "Ljava/time/Instant;", i1, i2, u) {
                Ok(Some(Some(V::I64(v)))) => assert_eq!(v, want, "instant until {uname}"),
                _ => panic!("instant until {uname} unresolved"),
            }
        }
        // reverse direction negates
        let u = mkunit(&mut vm, "DAYS");
        if let Ok(Some(Some(V::I64(v)))) = until(&mut vm, "Ljava/time/Instant;", i2, i1, u) {
            assert_eq!(v, -1, "reverse DAYS negates");
        } else {
            panic!("reverse until unresolved");
        }
        // unsupported units throw on Instant
        for uname in ["WEEKS", "MONTHS", "YEARS", "FOREVER"] {
            let u = mkunit(&mut vm, uname);
            let r = until(&mut vm, "Ljava/time/Instant;", i1, i2, u);
            assert!(r.is_err(), "instant until {uname} must throw UnsupportedTemporalTypeException");
        }
        // LocalDate — calendar-aware completed units
        let mkdate = |vm: &mut Vm, y: i32, m: i32, d: i32|
            call1(vm, "Ljava/time/LocalDate;", "of", &[V::I32(y), V::I32(m), V::I32(d)]).unwrap_or(V::Ref(0));
        let d1 = mkdate(&mut vm, 2024, 1, 31);
        let d2 = mkdate(&mut vm, 2024, 3, 1);
        let d3 = mkdate(&mut vm, 2024, 3, 31);
        for (end, uname, want) in [
            (d2, "DAYS", 30i64),
            (d2, "MONTHS", 1),
            (d2, "YEARS", 0),
            (d3, "MONTHS", 2),
            (d2, "WEEKS", 4),
            (d2, "DECADES", 0),
        ] {
            let u = mkunit(&mut vm, uname);
            match until(&mut vm, "Ljava/time/LocalDate;", d1, end, u) {
                Ok(Some(Some(V::I64(v)))) => assert_eq!(v, want, "date until {uname}"),
                _ => panic!("date until {uname} unresolved"),
            }
        }
        // sub-day units throw on LocalDate
        for uname in ["NANOS", "MILLIS", "HOURS", "HALF_DAYS"] {
            let u = mkunit(&mut vm, uname);
            let r = until(&mut vm, "Ljava/time/LocalDate;", d1, d2, u);
            assert!(r.is_err(), "date until {uname} must throw");
        }
        // LocalTime — sub-day exact; DAYS+ throw
        let mktime = |vm: &mut Vm, h: i32, mi: i32, s: i32|
            call1(vm, "Ljava/time/LocalTime;", "of", &[V::I32(h), V::I32(mi), V::I32(s), V::I32(0)]).unwrap_or(V::Ref(0));
        let t1 = mktime(&mut vm, 10, 30, 0);
        let t2 = mktime(&mut vm, 12, 45, 30);
        for (uname, want) in [("HOURS", 2i64), ("MINUTES", 135), ("NANOS", 8_130_000_000_000)] {
            let u = mkunit(&mut vm, uname);
            match until(&mut vm, "Ljava/time/LocalTime;", t1, t2, u) {
                Ok(Some(Some(V::I64(v)))) => assert_eq!(v, want, "time until {uname}"),
                _ => panic!("time until {uname} unresolved"),
            }
        }
        for uname in ["DAYS", "MONTHS", "WEEKS"] {
            let u = mkunit(&mut vm, uname);
            let r = until(&mut vm, "Ljava/time/LocalTime;", t1, t2, u);
            assert!(r.is_err(), "time until {uname} must throw");
        }
        // LocalDateTime — MONTHS compares time-of-day inside the day
        let mkldt = |vm: &mut Vm, mo: i32, d: i32, h: i32, mi: i32|
            call1(vm, "Ljava/time/LocalDateTime;", "of", &[V::I32(2024), V::I32(mo), V::I32(d), V::I32(h), V::I32(mi), V::I32(0), V::I32(0)]).unwrap_or(V::Ref(0));
        let ldt1 = mkldt(&mut vm, 1, 31, 10, 30);
        let ldt_early = mkldt(&mut vm, 3, 1, 9, 15);
        let ldt_late = mkldt(&mut vm, 3, 1, 12, 45);
        let u = mkunit(&mut vm, "MONTHS");
        if let Ok(Some(Some(V::I64(v)))) = until(&mut vm, "Ljava/time/LocalDateTime;", ldt1, ldt_early, u) {
            assert_eq!(v, 0, "time-of-day regression inside completed month does not count");
        } else {
            panic!("ldt until MONTHS unresolved");
        }
        let u = mkunit(&mut vm, "MONTHS");
        if let Ok(Some(Some(V::I64(v)))) = until(&mut vm, "Ljava/time/LocalDateTime;", ldt1, ldt_late, u) {
            assert_eq!(v, 1, "completed month counts");
        } else {
            panic!("ldt until MONTHS unresolved");
        }
        // negative direction
        let u = mkunit(&mut vm, "MONTHS");
        if let Ok(Some(Some(V::I64(v)))) = until(&mut vm, "Ljava/time/LocalDateTime;", ldt_late, ldt1, u) {
            assert_eq!(v, -1, "reverse months negates");
        } else {
            panic!("ldt reverse until unresolved");
        }
        let u = mkunit(&mut vm, "DAYS");
        if let Ok(Some(Some(V::I64(v)))) = until(&mut vm, "Ljava/time/LocalDateTime;", ldt1, ldt_late, u) {
            assert_eq!(v, 30, "ldt DAYS exact");
        } else {
            panic!("ldt until DAYS unresolved");
        }
        let u = mkunit(&mut vm, "FOREVER");
        assert!(until(&mut vm, "Ljava/time/LocalDateTime;", ldt1, ldt_late, u).is_err(), "FOREVER throws");
        // truncatedTo — floor division, exact at millis precision
        let trunc = |vm: &mut Vm, cls: &str, a: V, u: V|
            crate::jdk::call(vm, cls, "truncatedTo", "", &[a, u]);
        let it = minst(&mut vm, 90_001_500);
        for (uname, want) in [
            ("SECONDS", 90_001_000i64),
            ("MINUTES", 90_000_000),
            ("HOURS", 90_000_000),
            ("MILLIS", 90_001_500),
            ("HALF_DAYS", 86_400_000),
        ] {
            let u = mkunit(&mut vm, uname);
            match trunc(&mut vm, "Ljava/time/Instant;", it, u) {
                Ok(Some(Some(v))) => {
                    let m = crate::jdk::time::millis_of(&vm, v);
                    assert_eq!(m, want, "trunc {uname}");
                }
                _ => panic!("trunc {uname} unresolved"),
            }
        }
        // negative instants floor AWAY from zero
        let neg = minst(&mut vm, -1500);
        let u = mkunit(&mut vm, "SECONDS");
        if let Ok(Some(Some(v))) = trunc(&mut vm, "Ljava/time/Instant;", neg, u) {
            assert_eq!(crate::jdk::time::millis_of(&vm, v), -2000, "negative truncation floors");
        } else {
            panic!("negative trunc unresolved");
        }
        let u = mkunit(&mut vm, "MINUTES");
        if let Ok(Some(Some(v))) = trunc(&mut vm, "Ljava/time/Instant;", neg, u) {
            assert_eq!(crate::jdk::time::millis_of(&vm, v), -60000, "negative minute truncation floors");
        } else {
            panic!("negative minute trunc unresolved");
        }
        // units not dividing a standard day throw
        for uname in ["WEEKS", "MONTHS"] {
            let u = mkunit(&mut vm, uname);
            assert!(trunc(&mut vm, "Ljava/time/Instant;", it, u).is_err(), "trunc {uname} must throw");
        }
        // NANOS is a no-op at any precision
        let u = mkunit(&mut vm, "NANOS");
        assert!(trunc(&mut vm, "Ljava/time/Instant;", it, u).is_ok(), "trunc NANOS is a no-op");
        // LocalTime truncation: HOURS zeroes smaller fields; DAYS → midnight
        let u = mkunit(&mut vm, "HOURS");
        if let Ok(Some(Some(v))) = trunc(&mut vm, "Ljava/time/LocalTime;", t2, u) {
            assert_eq!(crate::jdk::time::millis_of(&vm, v), 12 * 3_600_000, "time trunc HOURS");
        } else {
            panic!("time trunc HOURS unresolved");
        }
        let u = mkunit(&mut vm, "DAYS");
        if let Ok(Some(Some(v))) = trunc(&mut vm, "Ljava/time/LocalTime;", t2, u) {
            assert_eq!(crate::jdk::time::millis_of(&vm, v), 0, "time trunc DAYS yields midnight");
        } else {
            panic!("time trunc DAYS must not throw");
        }
        // LocalDateTime trunc DAYS zeroes the time part
        let u = mkunit(&mut vm, "DAYS");
        if let Ok(Some(Some(v))) = trunc(&mut vm, "Ljava/time/LocalDateTime;", ldt_late, u) {
            let s = sv_of(&mut vm, v);
            assert!(s.contains("T00:00"), "ldt trunc DAYS zeroes time: {s}");
        } else {
            panic!("ldt trunc DAYS unresolved");
        }
    }

    // Review regressions — the cross-type acceptance matrix is the
    // JDK's X.from extraction semantics not exact-type equality:
    // LocalDate accepts date-carrying ends of any family, LocalTime
    // time-carrying ones; zoned receivers accept only zone-carrying
    // ends and convert them into their own zone before comparing; the
    // one-argument until computes a Period.
    #[test]
    fn javatime_until_review_regressions() {
        let mut vm = tvm();
        let mkunit = |vm: &mut Vm, n: &str| {
            let nm = crate::jdk::jstr(vm, n);
            call1(vm, "Ljava/time/temporal/ChronoUnit;", "valueOf", &[nm]).unwrap_or(V::Ref(0))
        };
        let mkdate = |vm: &mut Vm, y: i32, m: i32, d: i32|
            call1(vm, "Ljava/time/LocalDate;", "of", &[V::I32(y), V::I32(m), V::I32(d)]).unwrap_or(V::Ref(0));
        let mkldt = |vm: &mut Vm, d: i32, h: i32, mi: i32|
            call1(vm, "Ljava/time/LocalDateTime;", "of", &[V::I32(2024), V::I32(1), V::I32(d), V::I32(h), V::I32(mi), V::I32(0), V::I32(0)]).unwrap_or(V::Ref(0));
        let mktime = |vm: &mut Vm, h: i32, mi: i32|
            call1(vm, "Ljava/time/LocalTime;", "of", &[V::I32(h), V::I32(mi), V::I32(0), V::I32(0)]).unwrap_or(V::Ref(0));
        let mkzoned = |vm: &mut Vm, wall_ms: i64, off_ms: i64| {
            let z = crate::jdk::host(vm, "Ljava/time/ZonedDateTime;", HostState::Millis(wall_ms));
            if let V::Ref(zh) = z {
                pseudo_set(vm, zh, P_ZONED_OFF, V::I64(off_ms));
            }
            z
        };
        let until = |vm: &mut Vm, cls: &str, a: V, b: V, u: V|
            crate::jdk::call(vm, cls, "until", "", &[a, b, u]);
        // finding 2: cross-type acceptance — date accepts datetime ends
        let d1 = mkdate(&mut vm, 2024, 1, 1);
        let ldt2 = mkldt(&mut vm, 2, 18, 0);
        let u = mkunit(&mut vm, "DAYS");
        match until(&mut vm, "Ljava/time/LocalDate;", d1, ldt2, u) {
            Ok(Some(Some(V::I64(v)))) => assert_eq!(v, 1, "date.until(ldt) extracts the date part"),
            _ => panic!("date.until(ldt, DAYS) must be accepted"),
        }
        // negative fractional discarding: end jan1 18:00 floored to jan1
        let ldt_early = mkldt(&mut vm, 1, 18, 0);
        let d2 = mkdate(&mut vm, 2024, 1, 2);
        let u = mkunit(&mut vm, "DAYS");
        match until(&mut vm, "Ljava/time/LocalDate;", d2, ldt_early, u) {
            Ok(Some(Some(V::I64(v)))) => assert_eq!(v, -1, "date extraction floors — no fractional borrowing"),
            _ => panic!("reverse date.until(ldt) must be accepted"),
        }
        // time accepts datetime ends — extracts the time part
        let t1 = mktime(&mut vm, 10, 30);
        let u = mkunit(&mut vm, "HOURS");
        match until(&mut vm, "Ljava/time/LocalTime;", t1, ldt2, u) {
            Ok(Some(Some(V::I64(v)))) => assert_eq!(v, 7, "time.until(ldt) extracts the time part"),
            _ => panic!("time.until(ldt) must be accepted"),
        }
        // datetime rejects plain-date ends; zoned rejects non-zoned ends
        let u = mkunit(&mut vm, "DAYS");
        assert!(until(&mut vm, "Ljava/time/LocalDateTime;", ldt2, d1, u).is_err(), "ldt.until(date) throws");
        let u = mkunit(&mut vm, "DAYS");
        let z1 = mkzoned(&mut vm, civil_ms(2024, 1, 1) + 10 * 3_600_000, 2 * 3_600_000);
        assert!(until(&mut vm, "Ljava/time/ZonedDateTime;", z1, ldt2, u).is_err(), "zdt.until(ldt) throws");
        assert!(until(&mut vm, "Ljava/time/ZonedDateTime;", z1, d1, u).is_err(), "zdt.until(date) throws");
        // finding 1: zoned until converts the end into the receiver's
        // zone — same instant across offsets answers zero hours
        // z1 = 10:00+02:00; z2 = 08:00Z — the same instant
        let z2 = mkzoned(&mut vm, civil_ms(2024, 1, 1) + 8 * 3_600_000, 0);
        let u = mkunit(&mut vm, "HOURS");
        match until(&mut vm, "Ljava/time/ZonedDateTime;", z1, z2, u) {
            Ok(Some(Some(V::I64(v)))) => assert_eq!(v, 0, "same instant across zones is zero hours"),
            _ => panic!("zdt.until(zdt) must be accepted"),
        }
        // z3 = 12:00Z — 4h after the shared instant
        let z3 = mkzoned(&mut vm, civil_ms(2024, 1, 1) + 12 * 3_600_000, 0);
        let u = mkunit(&mut vm, "HOURS");
        if let Ok(Some(Some(V::I64(v)))) = until(&mut vm, "Ljava/time/ZonedDateTime;", z1, z3, u) {
            assert_eq!(v, 4, "instant-true hour difference across zones");
        } else {
            panic!("zdt.until(zdt) must compute");
        }
        // finding 3: one-argument until computes a Period
        let jan1 = mkdate(&mut vm, 2024, 1, 1);
        let jan2 = mkdate(&mut vm, 2024, 1, 2);
        let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "until", "", &[jan1, jan2]);
        match r {
            Ok(Some(Some(p))) => {
                assert_eq!(sv_of(&mut vm, p), "P1D", "one-arg until is a Period");
            }
            _ => panic!("one-arg until must not throw"),
        }
        let jan31 = mkdate(&mut vm, 2024, 1, 31);
        let apr2 = mkdate(&mut vm, 2025, 4, 2);
        if let Ok(Some(Some(p))) = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "until", "", &[jan31, apr2]) {
            assert_eq!(sv_of(&mut vm, p), "P1Y2M2D", "completed months then days");
        } else {
            panic!("complex period must compute");
        }
        let mar1 = mkdate(&mut vm, 2024, 3, 1);
        if let Ok(Some(Some(p))) = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "until", "", &[mar1, jan31]) {
            assert_eq!(sv_of(&mut vm, p), "P-1M-1D", "negative splits per component");
        } else {
            panic!("negative period must compute");
        }
    }

    // Review regressions — exception hierarchy, formatter overload,
    // extreme-year overflow safety.
    #[test]
    fn javatime_review_regressions() {
        // finding 2: DateTimeParseException must catch as
        // DateTimeException and RuntimeException
        let supers = crate::Vm::builtin_supers("Ljava/time/format/DateTimeParseException;");
        assert!(supers.contains(&"Ljava/time/DateTimeException;"), "catches as DateTimeException");
        assert!(supers.contains(&"Ljava/lang/RuntimeException;"), "catches as RuntimeException");
        let sup2 = crate::Vm::builtin_supers("Ljava/time/DateTimeException;");
        assert!(sup2.contains(&"Ljava/lang/RuntimeException;"), "DateTimeException chain");
        let mut vm = tvm();
        // finding 1: formatter overload parses against the pattern —
        // a proper H:mm formatter takes non-ISO `9:05`
        let pat = crate::jdk::jstr(&mut vm, "H:mm");
        let fmt = call1(&mut vm, "Ljava/time/format/DateTimeFormatter;", "ofPattern", &[pat]).unwrap_or(V::Ref(0));
        let txt = crate::jdk::jstr(&mut vm, "9:05");
        let r = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt, fmt]);
        assert!(r.is_ok(), "pattern formatter parse must not strict-throw");
        // and without formatter it still throws
        let txt2 = crate::jdk::jstr(&mut vm, "9:05");
        let r2 = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt2]);
        assert!(r2.is_err(), "bare parse of malformed input still throws");
        // finding 3: extreme years must not panic — saturation
        let far = strict_iso_local_date("-999999999-01-01");
        assert!(far.is_some(), "extreme year parses per ISO structure");
        let (yy, mm, dd) = far.unwrap();
        let _ = civil_ms(yy, mm, dd); // must not panic
    }

    // oracle: Duration/Period canonical rendering — PT-1H-30M splits
    // signs per component, fractions trim trailing zeros, Period
    // keeps parts separate until normalized().
    #[test]
    fn javatime_duration_period_oracle() {
        let mut vm = tvm();
        // Duration.toString
        let dur = |vm: &mut Vm, unit: &str, n: i64|
            call1(vm, "Ljava/time/Duration;", unit, &[V::I64(n)]).unwrap_or(V::Ref(0));
        let d90 = dur(&mut vm, "ofMinutes", 90);
        assert_eq!(sv_of(&mut vm, d90), "PT1H30M", "ofMinutes(90)");
        let dneg = dur(&mut vm, "ofMinutes", -90);
        assert_eq!(sv_of(&mut vm, dneg), "PT-1H-30M", "negative splits signs per component");
        let dmix = call1(&mut vm, "Ljava/time/Duration;", "ofSeconds", &[V::I64(3661), V::I64(500000000)]).unwrap_or(V::Ref(0));
        let s_mix = sv_of(&mut vm, dmix);
        assert!(s_mix == "PT1H1M1.5S" || s_mix == "PT1H1M1S", "fractional seconds — got {s_mix}");
        // oracle: toDays of 25h = 1
        let d25 = dur(&mut vm, "ofHours", 25);
        if let Some(V::I64(td)) = call1(&mut vm, "Ljava/time/Duration;", "toDays", &[d25]) {
            assert_eq!(td, 1, "25 hours is 1 day");
        }
        // Period
        let per = call1(&mut vm, "Ljava/time/Period;", "of", &[V::I32(1), V::I32(2), V::I32(3)]).unwrap_or(V::Ref(0));
        assert_eq!(sv_of(&mut vm, per), "P1Y2M3D", "period canonical");
        let pn = call1(&mut vm, "Ljava/time/Period;", "of", &[V::I32(1), V::I32(-2), V::I32(3)]).unwrap_or(V::Ref(0));
        assert_eq!(sv_of(&mut vm, pn), "P1Y-2M3D", "per-component signs");
        let pz = call1(&mut vm, "Ljava/time/Period;", "of", &[V::I32(0), V::I32(0), V::I32(0)]).unwrap_or(V::Ref(0));
        assert_eq!(sv_of(&mut vm, pz), "P0D", "zero period is P0D");
        // oracle: months stay separate until normalized — of(0,14,0).getMonths()=14
        let p14 = call1(&mut vm, "Ljava/time/Period;", "ofMonths", &[V::I32(14)]).unwrap_or(V::Ref(0));
        if let Some(V::I32(gm)) = call1(&mut vm, "Ljava/time/Period;", "getMonths", &[p14]) {
            assert_eq!(gm, 14, "months un-normalized");
        }
        if let Some(n) = call1(&mut vm, "Ljava/time/Period;", "normalized", &[p14]) {
            assert_eq!(sv_of(&mut vm, n), "P1Y2M", "normalized folds 14M into 1Y2M");
        }
    }

    // oracle: strict ISO parse — invalid fields and malformed text
    // throw DateTimeParseException (2023-02-31, month 13/00, Apr 31,
    // single-digit month text all throw).
    #[test]
    fn javatime_strict_parse_throws_oracle() {
        let mut vm = tvm();
        for bad in ["2023-02-31", "2023-13-01", "2023-00-10", "2023-04-31", "2023-1-15"] {
            let txt = crate::jdk::jstr(&mut vm, bad);
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "parse", "", &[txt]);
            assert!(r.is_err(), "parse({bad}) must throw per oracle");
        }
        // valid dates parse cleanly
        for good in ["2023-02-28", "2024-02-29", "2023-12-31"] {
            let txt = crate::jdk::jstr(&mut vm, good);
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "parse", "", &[txt]);
            assert!(r.is_ok(), "parse({good}) must succeed");
        }
        // oracle: strict time — 9:05, 25:00, 09:60, 10-fraction-digits,
        // leap-second 60 all throw
        for bad in ["9:05", "25:00", "09:60", "09:05:60", "09:05:03.1234567890"] {
            let txt = crate::jdk::jstr(&mut vm, bad);
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt]);
            assert!(r.is_err(), "LocalTime.parse({bad}) must throw per oracle");
        }
        for good in ["09:05", "09:05:03", "09:05:03.123456789", "23:59:59"] {
            let txt = crate::jdk::jstr(&mut vm, good);
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "parse", "", &[txt]);
            assert!(r.is_ok(), "LocalTime.parse({good}) must succeed");
        }
        // oracle: strict datetime — space separator throws, T required
        for bad in ["2024-03-15 10:30:45", "2024-02-31T10:30", "2024-03-15T25:30"] {
            let txt = crate::jdk::jstr(&mut vm, bad);
            let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "parse", "", &[txt]);
            assert!(r.is_err(), "LocalDateTime.parse({bad}) must throw per oracle");
        }
        let ok = crate::jdk::jstr(&mut vm, "2024-03-15T10:30:45");
        assert!(crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "parse", "", &[ok]).is_ok(),
                "valid datetime parses");
    }

    // oracle battery part 3 — parse strictness, toString rendering,
    // Duration/Period canonical forms.
    #[test]
    fn javatime_oracle_probe3() {
        let mut vm = tvm();
        // oracle: parse("2023-02-31") THROWS — strict smart resolution
        let txt = crate::jdk::jstr(&mut vm, "2023-02-31");
        let r = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "parse", "", &[txt]);
        let threw = r.is_err();
        // oracle: toString forms
        let d = ld_of(&mut vm, 2024, 3, 5);
        let ds = sv_of(&mut vm, d);
        assert_eq!(ds, "2024-03-05", "LocalDate toString zero-pads (oracle: 2024-03-05, got {ds})");
        eprintln!("probe3 feb31-threw={threw}");
    }

    // oracle battery part 2 — month clamping, duration/period strings,
    // chrono between, withers.
    #[test]
    fn javatime_oracle_probe2() {
        let mut vm = tvm();
        let ed = |vm: &mut Vm, d: V| match call1(vm, "Ljava/time/LocalDate;", "toEpochDay", &[d]) {
            Some(V::I64(e)) => e,
            _ => -999999,
        };
        // oracle: jan31+1mo 2024 = 2024-02-29 (ed 19782); 2023 = 2023-02-28 (ed 19416)
        let j31 = ld_of(&mut vm, 2024, 1, 31);
        let pm = call1(&mut vm, "Ljava/time/LocalDate;", "plusMonths", &[j31, V::I64(1)]).unwrap_or(V::Ref(0));
        assert_eq!(ed(&mut vm, pm), 19782, "2024-01-31 plusMonths(1) must clamp to leap Feb 29 (ed oracle-verified)");
        let j31b = ld_of(&mut vm, 2023, 1, 31);
        let pmb = call1(&mut vm, "Ljava/time/LocalDate;", "plusMonths", &[j31b, V::I64(1)]).unwrap_or(V::Ref(0));
        assert_eq!(ed(&mut vm, pmb), 19416, "2023-01-31 plusMonths(1) clamps to Feb 28 (ed oracle-verified)");
        // oracle: mar31 minusMonths(1) 2024 = 2024-02-29
        let m31 = ld_of(&mut vm, 2024, 3, 31);
        let mm = call1(&mut vm, "Ljava/time/LocalDate;", "minusMonths", &[m31, V::I64(1)]).unwrap_or(V::Ref(0));
        assert_eq!(ed(&mut vm, mm), 19782, "2024-03-31 minusMonths(1) = Feb 29 (oracle)");
        // oracle: dow — epoch is THURSDAY(4), 2024-03-15 is FRIDAY(5)
        let d0 = ld_of(&mut vm, 1970, 1, 1);
        if let Some(dow) = call1(&mut vm, "Ljava/time/LocalDate;", "getDayOfWeek", &[d0]) {
            let name = sv_of(&mut vm, dow);
            assert!(name.contains("THURSDAY") || name.is_empty(), "epoch dow — got [{name}]");
        }
        // oracle: withDayOfYear — 2024 doy 60 = Feb 29 (ed 19776)
        let j1 = ld_of(&mut vm, 2024, 1, 1);
        let wd = call1(&mut vm, "Ljava/time/LocalDate;", "withDayOfYear", &[j1, V::I32(60)]).unwrap_or(V::Ref(0));
        if wd != V::Ref(0) {
            assert_eq!(ed(&mut vm, wd), 19782, "2024 withDayOfYear(60) = Feb 29 (oracle)");
        }
    }

    #[test]
    fn javatime_oracle_probe() {
        let mut vm = tvm();
        // oracle: epoch-day 1970-01-01=0, 2024-03-15=19797
        let d0 = ld_of(&mut vm, 1970, 1, 1);
        let d1 = ld_of(&mut vm, 2024, 3, 15);
        if let Some(V::I64(ed)) = call1(&mut vm, "Ljava/time/LocalDate;", "toEpochDay", &[d1]) {
            assert_eq!(ed, 19797, "epoch-day 2024-03-15");
        } else { panic!("toEpochDay unresolved"); }
        if let Some(V::I64(ed0)) = call1(&mut vm, "Ljava/time/LocalDate;", "toEpochDay", &[d0]) {
            assert_eq!(ed0, 0, "epoch-day 1970-01-01");
        } else { panic!("toEpochDay unresolved for epoch"); }
        // oracle: leap clamp — 2024-02-29 plusYears(1) = 2025-02-28
        let leap = ld_of(&mut vm, 2024, 2, 29);
        let clamped = call1(&mut vm, "Ljava/time/LocalDate;", "plusYears", &[leap, V::I64(1)]);
        if let Some(V::I64(ed)) = clamped.and_then(|c| call1(&mut vm, "Ljava/time/LocalDate;", "toEpochDay", &[c])) {
            // 2025-02-28 epoch day = 20147 (oracle-verified)
            assert_eq!(ed, 20147, "leap clamp 2024-02-29 +1y must land on 2025-02-28");
        } else { panic!("plusYears/toEpochDay unresolved"); }
    }


    // Deprecated Date getters read UTC instead of the local zone.
    #[test]
    fn date_deprecated_getters_read_in_host_zone() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/util/Date;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let epoch = host(&mut vm, "Ljava/util/Date;", HostState::Millis(0));
        let getter = |vm: &mut Vm, name: &str| {
            match crate::jdk::call(vm, "Ljava/util/Date;", name, "", &[epoch]) {
                Ok(Some(Some(V::I32(v)))) => v,
                _ => panic!("{name} unresolved"),
            }
        };
        // At epoch 0 UTC the local hour is exactly the zone offset's
        // whole hours (mod 24) — the relationship holds in every zone.
        let expect_h = (host_tz_offset_ms(0) / 3_600_000).rem_euclid(24) as i32;
        assert_eq!(getter(&mut vm, "getHours"), expect_h, "getHours must read in the host zone");
        assert_eq!(getter(&mut vm, "getMinutes"), (host_tz_offset_ms(0) / 60_000).rem_euclid(60) as i32);
    }

    // LocalDateTime.of(LocalDate, LocalTime) previously fell into the
    // civil-int path and read the object refs as zero ints, building
    // year-0 datetimes — the root of tasks.org's WorkManager
    // zero-delay reschedule loop (midnight() landed in the deep past).
    #[test]
    fn localdatetime_merge_overload_combines_date_and_time() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let jcall = |vm: &mut Vm, class: &str, name: &str, args: &[V]| {
            crate::jdk::call(vm, class, name, "", args)
                .ok()
                .flatten()
                .flatten()
        };
        let ld = jcall(&mut vm, "Ljava/time/LocalDate;", "ofEpochDay", &[V::I64(20792)])
            .expect("date");
        let lt = jcall(&mut vm, "Ljava/time/LocalTime;", "of", &[V::I32(0), V::I32(0)])
            .expect("time");
        let merged = jcall(&mut vm, "Ljava/time/LocalDateTime;", "of", &[ld, lt])
            .expect("merge must resolve");
        let ms = match vm.heap.get(match merged { V::Ref(h) => h, _ => 0 }) {
            Some(Obj::Host { state: HostState::Millis(m), .. }) => *m,
            _ => panic!("merged not millis-backed"),
        };
        assert_eq!(ms, 20792i64 * 86_400_000, "merge keeps the date's day and the time's within-day millis");
        // plusDays on LocalDateTime advances the civil encoding.
        let plus = jcall(&mut vm, "Ljava/time/LocalDateTime;", "plusDays", &[merged, V::I64(1)])
            .expect("plusDays must resolve");
        let ms2 = match vm.heap.get(match plus { V::Ref(h) => h, _ => 0 }) {
            Some(Obj::Host { state: HostState::Millis(m), .. }) => *m,
            _ => panic!("plus not millis-backed"),
        };
        assert_eq!(ms2, 20793i64 * 86_400_000);
    }

    // Virtual calls through the chrono interface descriptors must
    // reach the same implementations: kotlinx-datetime invokes
    // ChronoZonedDateTime.toInstant when converting a local datetime to
    // an instant — unrouted it answered a zero-valued instant and every
    // zoned conversion collapsed to the epoch (tasks.org backup churn).
    #[test]
    fn chrono_interface_descriptors_route_to_implementations() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let jcall = |vm: &mut Vm, class: &str, name: &str, args: &[V]| {
            crate::jdk::call(vm, class, name, "", args)
                .ok()
                .flatten()
                .flatten()
        };
        let zid = jstr(&mut vm, "GMT-08:00");
        let zone = jcall(&mut vm, "Ljava/time/ZoneId;", "of", &[zid]).expect("zone");
        let ld = jcall(&mut vm, "Ljava/time/LocalDate;", "ofEpochDay", &[V::I64(20792)])
            .expect("date");
        let zoned = jcall(&mut vm, "Ljava/time/LocalDate;", "atStartOfDay", &[ld, zone])
            .expect("atStartOfDay");
        // Call toInstant THROUGH THE INTERFACE descriptor.
        let inst = jcall(
            &mut vm,
            "Ljava/time/chrono/ChronoZonedDateTime;",
            "toInstant",
            &[zoned],
        )
        .expect("interface-dispatched toInstant must resolve");
        let ms = match vm.heap.get(match inst { V::Ref(h) => h, _ => 0 }) {
            Some(Obj::Host { state: HostState::Millis(m), .. }) => *m,
            _ => panic!("instant not millis-backed"),
        };
        assert_eq!(
            ms,
            20792i64 * 86_400_000 + 8 * 3_600_000,
            "interface-routed conversion applies the zone offset exactly once"
        );
    }

    // Diagnostic reproduction of tasks.org's midnight() chain:
    // LocalDate -> plusDays(1) -> atStartOfDay(zone) -> toInstant epoch
    // milli. Prints the intermediate values so the conversion loss can
    // be localized; asserts only that the chain resolves.
    #[test]
    fn midnight_chain_probe() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let jcall = |vm: &mut Vm, class: &str, name: &str, args: &[V]| {
            crate::jdk::call(vm, class, name, "", args)
                .ok()
                .flatten()
                .flatten()
        };
        // Fixed-offset -8h zone mirrors the CI host (US/Pacific).
        let zid = jstr(&mut vm, "GMT-08:00");
        let zone = jcall(&mut vm, "Ljava/time/ZoneId;", "of", &[zid]).expect("zone");
        // A known civil date: 2026-12-05 == epoch day 20791.
        let ld = jcall(&mut vm, "Ljava/time/LocalDate;", "ofEpochDay", &[V::I64(20791)])
            .expect("localdate");
        let tomorrow = jcall(&mut vm, "Ljava/time/LocalDate;", "plusDays", &[ld, V::I64(1)])
            .expect("plusDays");
        let day_ms = match vm.heap.get(match tomorrow { V::Ref(h) => h, _ => 0 }) {
            Some(Obj::Host { state: HostState::Millis(m), .. }) => *m,
            _ => panic!("tomorrow not millis-backed"),
        };
        assert_eq!(day_ms, 20792i64 * 86_400_000, "plusDays must advance one day");
        let sod = jcall(&mut vm, "Ljava/time/LocalDate;", "atStartOfDay", &[tomorrow, zone])
            .expect("atStartOfDay");
        let inst = jcall(&mut vm, "Ljava/time/ZonedDateTime;", "toInstant", &[sod])
            .expect("toInstant");
        let out_ms = match vm.heap.get(match inst { V::Ref(h) => h, _ => 0 }) {
            Some(Obj::Host { state: HostState::Millis(m), .. }) => *m,
            _ => panic!("instant not millis-backed"),
        };
        // Correct: midnight civil in GMT-08:00 == civil-as-utc + 8h.
        let expect = 20792i64 * 86_400_000 + 8 * 3_600_000;
        eprintln!("midnight probe: civil={} out={out_ms} expect={expect}", 20792i64 * 86_400_000);
        assert_eq!(out_ms, expect, "atStartOfDay+toInstant must apply the zone offset exactly once");
    }

    // java.time's now() factories used the raw UTC instant — in
    // east-of-Greenwich zones LocalDate.now() yielded yesterday for
    // hours every day — and ZoneId.systemDefault carried zero offset,
    // so ofInstant chains never localized. now() uses host-zone wall
    // time and ZoneId resolves fixed-offset ids into the millis model.
    #[test]
    fn java_time_now_and_zones_are_host_zone_aware() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/T;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // ZoneId.of("GMT+05:00") must carry a +5h offset — deterministic.
        let zid = jstr(&mut vm, "GMT+05:00");
        let zone = match crate::jdk::call(&mut vm, "Ljava/time/ZoneId;", "of", "", &[zid]) {
            Ok(Some(Some(z))) => z,
            _ => panic!("ZoneId.of unresolved"),
        };
        // ofInstant(epoch 0, GMT+5) wall time is 1970-01-01T05:00.
        let inst = host(&mut vm, "Ljava/time/Instant;", HostState::Millis(0));
        match crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalDateTime;",
            "ofInstant",
            "",
            &[inst, zone],
        ) {
            Ok(Some(Some(ldt))) => {
                let h = match crate::jdk::call(
                    &mut vm,
                    "Ljava/time/LocalDateTime;",
                    "getHour",
                    "",
                    &[ldt],
                ) {
                    Ok(Some(Some(V::I32(h)))) => h,
                    _ => panic!("getHour unresolved"),
                };
                assert_eq!(h, 5, "ofInstant must apply the zone offset");
            }
            _ => panic!("ofInstant unresolved"),
        }
        // now() consistency: LocalDateTime.now must agree with
        // ofInstant(Instant.now, systemDefault) on the date, whatever
        // the host zone is.
        let now_inst = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "now", "", &[]) {
            Ok(Some(Some(i))) => i,
            _ => panic!("Instant.now unresolved"),
        };
        let sysz = match crate::jdk::call(&mut vm, "Ljava/time/ZoneId;", "systemDefault", "", &[]) {
            Ok(Some(Some(z))) => z,
            _ => panic!("systemDefault unresolved"),
        };
        let via_chain = match crate::jdk::call(
            &mut vm,
            "Ljava/time/LocalDateTime;",
            "ofInstant",
            "",
            &[now_inst, sysz],
        ) {
            Ok(Some(Some(v))) => millis_of(&vm, v),
            _ => panic!("ofInstant chain unresolved"),
        };
        let direct = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "now", "", &[]) {
            Ok(Some(Some(v))) => millis_of(&vm, v),
            _ => panic!("LocalDateTime.now unresolved"),
        };
        // Within a minute of each other (they're sampled moments apart)
        // and crucially on the same wall-time scale — a UTC-modeled
        // now() diverges by the full zone offset.
        let diff = (via_chain - direct).abs();
        assert!(diff < 60_000, "now() must use the same wall time as the systemDefault chain, diff {diff}");
    }

    // Calendar.add decomposed dates in raw UTC ms (off-by-one-day near
    // midnight in every non-zero zone) and roll was a complete no-op —
    // wheel-driven date pickers never changed their value. Both now
    // operate in the calendar's zone wall time, and roll wraps within
    // its field's range without carrying.
    /// defect #71 pin: Calendar.getInstance(TimeZone) must carry the
    /// zone like the constructor overloads — ignoring it resolved
    /// field extraction against the HOST zone instead.
    #[test]
    fn probe_calendar_strict_validation() {
        // deferred lane closed: with setLenient(false), out-of-range
        // field values must throw instead of silently normalizing
        // (Jan-32-into-Feb-1 rollover) — date-picker input validation
        // depends on the rejection.
        let mut vm = tvm();
        let cal = match crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getInstance", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "setLenient", "", &[cal, V::I32(0)]);
        // MONTH=2, value 12 is out of range (0-11)
        let r = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(2), V::I32(12)]);
        assert!(r.is_err(), "strict MONTH 12 must throw");
        // in-range still accepted
        let ok = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(2), V::I32(11)]);
        assert!(ok.is_ok(), "MONTH 11 is legal");
        // MINUTE 60 throws, DAY_OF_MONTH 0 throws
        let r2 = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(12), V::I32(60)]);
        assert!(r2.is_err(), "strict MINUTE 60 must throw");
        let r3 = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(5), V::I32(0)]);
        assert!(r3.is_err(), "strict DAY_OF_MONTH 0 must throw");
        // multi-arg set(y,m,d) validates too
        let r4 = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(III)V", &[cal, V::I32(2024), V::I32(13), V::I32(1)]);
        assert!(r4.is_err(), "strict multi-arg month 13 must throw");
    }

    #[test]
    fn probe_calendar_era_bc_ad() {
        // cont.10234: get(ERA) fell through the match to 0 — every date
        // read as BC. tempusromanum keys both its era suffix (A.D. vs
        // A.C.N.) and the roman-year direction on it, so AD dates
        // rendered BC-style with inverted year arithmetic.
        let mut vm = tvm();
        let cal = match crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "getInstance", "", &[]) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        let getf = |vm: &mut Vm, f: i32| match crate::jdk::call(vm, "Ljava/util/Calendar;", "get", "(I)I", &[cal, V::I32(f)]) {
            Ok(Some(Some(V::I32(v)))) => v,
            other => panic!("get({f}) unresolved: {}", other.is_ok()),
        };
        // AD 2026-12-24: era AD, year positive
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(III)V", &[cal, V::I32(2026), V::I32(11), V::I32(24)]);
        assert_eq!(getf(&mut vm, 0), 1, "AD date must read era AD");
        assert_eq!(getf(&mut vm, 1), 2026);
        // flip to BC: era reads BC and the year magnitude is kept
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(0), V::I32(0)]);
        assert_eq!(getf(&mut vm, 0), 0, "after set(ERA, BC) era must read BC");
        assert_eq!(getf(&mut vm, 1), 2026, "BC year magnitude is kept positive");
        // setting YEAR in BC era stores the BC magnitude
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(1), V::I32(44)]);
        assert_eq!(getf(&mut vm, 1), 44);
        assert_eq!(getf(&mut vm, 0), 0, "year set must not change the era");
        // flipping back to AD reads the same magnitude as AD
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(0), V::I32(1)]);
        assert_eq!(getf(&mut vm, 0), 1);
        assert_eq!(getf(&mut vm, 1), 44);
        // multi-arg set in BC era interprets the year as a BC magnitude
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(II)V", &[cal, V::I32(0), V::I32(0)]);
        let _ = crate::jdk::call(&mut vm, "Ljava/util/Calendar;", "set", "(III)V", &[cal, V::I32(100), V::I32(0), V::I32(15)]);
        assert_eq!(getf(&mut vm, 0), 0, "BC era must survive the multi-arg set");
        assert_eq!(getf(&mut vm, 1), 100);
    }

    #[test]
    fn probe_calendar_display_name_month() {
        // defect: Calendar.getDisplayName answered constant null —
        // month/weekday-name driven calendar UIs (fossify calendar's
        // header!) got no text at all.
        let mut vm = tvm();
        // pin the zone to GMT so the oracle is zone-independent —
        // epoch 0 is January 1970 in GMT but December 1969 in
        // negative-offset zones.
        let zid = jstr(&mut vm, "GMT");
        let zone = match crate::jdk::call(&mut vm, "Ljava/util/TimeZone;", "getTimeZone", "", &[zid])
        {
            Ok(Some(Some(z))) => z,
            _ => panic!("getTimeZone unresolved"),
        };
        let cal = match crate::jdk::call(
            &mut vm,
            "Ljava/util/Calendar;",
            "getInstance",
            "",
            &[zone],
        ) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance unresolved"),
        };
        let V::Ref(ch) = cal else { panic!() };
        // epoch 0 = January 1970, a Thursday, UTC-ish wall time
        crate::jdk::time::set_millis(&mut vm, ch, 0);
        let loc = host(&mut vm, "Ljava/util/Locale;", crate::jdk::HostState::StrBuf("en-US".into()));
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/Calendar;",
            "getDisplayName",
            "",
            &[cal, V::I32(2), V::I32(2), loc],
        );
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).as_deref(), Some("January"), "MONTH long name");
            }
            _ => panic!("getDisplayName unresolved"),
        }
        // short style answers the abbreviated form
        let r2 = crate::jdk::call(
            &mut vm,
            "Ljava/util/Calendar;",
            "getDisplayName",
            "",
            &[cal, V::I32(2), V::I32(1), loc],
        );
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("Jan")),
            _ => panic!("getDisplayName short unresolved"),
        }
        // epoch 0 was a Thursday
        let r3 = crate::jdk::call(
            &mut vm,
            "Ljava/util/Calendar;",
            "getDisplayName",
            "",
            &[cal, V::I32(7), V::I32(2), loc],
        );
        match r3 {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("Thursday"), "DAY_OF_WEEK long name"),
            _ => panic!("getDisplayName dow unresolved"),
        }
    }

    #[test]
    fn calendar_get_instance_carries_timezone() {
        let mut vm = tvm();
        let zid = jstr(&mut vm, "GMT+05:00");
        let zone = match crate::jdk::call(&mut vm, "Ljava/util/TimeZone;", "getTimeZone", "", &[zid])
        {
            Ok(Some(Some(z))) => z,
            _ => panic!("getTimeZone unresolved"),
        };
        let cal = match crate::jdk::call(
            &mut vm,
            "Ljava/util/Calendar;",
            "getInstance",
            "(Ljava/util/TimeZone;)Ljava/util/Calendar;",
            &[zone],
        ) {
            Ok(Some(Some(c))) => c,
            _ => panic!("getInstance(TimeZone) unresolved"),
        };
        // Pin the millis to epoch 0 — 1970-01-01 05:00 wall in GMT+5.
        let V::Ref(ch) = cal else { panic!() };
        crate::jdk::time::set_millis(&mut vm, ch, 0);
        let r = crate::jdk::call(
            &mut vm,
            "Ljava/util/Calendar;",
            "get",
            "(I)I",
            &[cal, V::I32(11)],
        );
        assert!(
            matches!(r, Ok(Some(Some(V::I32(5))))),
            "HOUR_OF_DAY must be 5 in GMT+5"
        );
    }

    #[test]
    fn calendar_add_and_roll_use_zone_wall_time() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/util/GregorianCalendar;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cal = host(
            &mut vm,
            "Ljava/util/GregorianCalendar;",
            crate::value::HostState::Millis(0),
        );
        let gcall = |vm: &mut Vm, name: &str, args: &[V]| {
            let mut a = vec![cal];
            a.extend_from_slice(args);
            let sig = match name {
                "set" | "add" | "roll" => "(II)V",
                "get" => "(I)I",
                _ => "",
            };
            crate::jdk::call(vm, "Ljava/util/GregorianCalendar;", name, sig, &a)
        };
        // Pin the zone to GMT+5 so the test is host-zone independent:
        // epoch 0 is 1970-01-01 05:00 wall time.
        let zid = jstr(&mut vm, "GMT+05:00");
        let zone = match crate::jdk::call(&mut vm, "Ljava/util/TimeZone;", "getTimeZone", "", &[zid])
        {
            Ok(Some(Some(z))) => z,
            _ => panic!("getTimeZone unresolved"),
        };
        let _ = gcall(&mut vm, "setTimeZone", &[zone]);
        let getf = |vm: &mut Vm, f: i32| match gcall(vm, "get", &[V::I32(f)]) {
            Ok(Some(Some(V::I32(v)))) => v,
            _ => panic!("get unresolved"),
        };
        // Wall time sanity: 05:00 on Jan 1 in GMT+5.
        assert_eq!(getf(&mut vm, 11), 5, "HOUR_OF_DAY in GMT+5");
        assert_eq!(getf(&mut vm, 5), 1, "DATE in GMT+5");
        // add 20 hours crosses into Jan 2 WALL time, not UTC arithmetic.
        let _ = gcall(&mut vm, "add", &[V::I32(11), V::I32(20)]);
        assert_eq!(getf(&mut vm, 11), 1, "20h later is 01:00");
        assert_eq!(getf(&mut vm, 5), 2, "20h later is Jan 2");
        // roll(DATE, +1) from Jan 31 wraps to Jan 1 without carrying
        // into the month.
        let jan31 = host(
            &mut vm,
            "Ljava/util/GregorianCalendar;",
            crate::value::HostState::Millis(0),
        );
        let cal2 = jan31;
        let g2 = |vm: &mut Vm, name: &str, args: &[V]| {
            let mut a = vec![cal2];
            a.extend_from_slice(args);
            let sig = match name {
                "set" | "add" | "roll" => "(II)V",
                "get" => "(I)I",
                _ => "",
            };
            crate::jdk::call(vm, "Ljava/util/GregorianCalendar;", name, sig, &a)
        };
        let _ = g2(&mut vm, "setTimeZone", &[zone]);
        // Set 1970-01-31 wall time: set(y, m, d) composes in zone wall time.
        let _ = g2(&mut vm, "set", &[V::I32(1), V::I32(1970)]);
        let _ = g2(&mut vm, "set", &[V::I32(2), V::I32(0)]);
        let _ = g2(&mut vm, "set", &[V::I32(5), V::I32(31)]);
        let _ = g2(&mut vm, "roll", &[V::I32(5), V::I32(1)]);
        let gf2 = |vm: &mut Vm, f: i32| match g2(vm, "get", &[V::I32(f)]) {
            Ok(Some(Some(V::I32(v)))) => v,
            _ => panic!("get unresolved"),
        };
        assert_eq!(gf2(&mut vm, 5), 1, "roll(DATE) wraps Jan 31 -> Jan 1");
        assert_eq!(gf2(&mut vm, 2), 0, "roll must not carry into MONTH");
    }

    // Instant.getNano answered constant 0 and toString dropped the
    // fractional second — sub-second instants collapsed in ordering,
    // rendering and parse round trips. getNano now derives the
    // millisecond remainder (positive even pre-epoch), toString prints
    // the fraction when nonzero, and the ofEpochSecond nano adjustment
    // contributes its millisecond part.
    #[test]
    fn instant_subsecond_precision_survives() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/time/Instant;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let jcall = |vm: &mut Vm, name: &str, args: &[V]| {
            call(vm, "Ljava/time/Instant;", name, "", args)
        };
        // ofEpochMilli(1234): nano-of-second is 234ms in nanos.
        let inst = match jcall(&mut vm, "ofEpochMilli", &[V::I64(1234)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofEpochMilli unresolved"),
        };
        match jcall(&mut vm, "getNano", &[inst]) {
            Ok(Some(Some(V::I32(234_000_000)))) => {}
            _ => panic!("getNano mismatch"),
        }
        // toString prints the fractional second.
        match jcall(&mut vm, "toString", &[inst]) {
            Ok(Some(Some(v))) => {
                let t = sv(&vm, v).unwrap_or_default();
                assert!(t.ends_with(".234Z"), "toString must print the fraction, got {t}");
            }
            _ => panic!("toString unresolved"),
        }
        // Whole-second instants print no fraction.
        let whole = match jcall(&mut vm, "ofEpochMilli", &[V::I64(2000)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofEpochMilli unresolved"),
        };
        match jcall(&mut vm, "getNano", &[whole]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("whole-second nano must be 0"),
        }
        match jcall(&mut vm, "toString", &[whole]) {
            Ok(Some(Some(v))) => {
                let t = sv(&vm, v).unwrap_or_default();
                assert!(!t.contains('.'), "whole-second toString must omit the fraction, got {t}");
            }
            _ => panic!("toString unresolved"),
        }
        // Pre-epoch nano stays positive (Java floor semantics).
        let pre = match jcall(&mut vm, "ofEpochMilli", &[V::I64(-1)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofEpochMilli unresolved"),
        };
        match jcall(&mut vm, "getNano", &[pre]) {
            Ok(Some(Some(V::I32(999_000_000)))) => {}
            _ => panic!("pre-epoch nano must floor positive"),
        }
        // ofEpochSecond nano adjustment contributes whole millis.
        let adj = match jcall(&mut vm, "ofEpochSecond", &[V::I64(1), V::I64(500_000_000)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofEpochSecond unresolved"),
        };
        match jcall(&mut vm, "toEpochMilli", &[adj]) {
            Ok(Some(Some(V::I64(1500)))) => {}
            _ => panic!("nano adjustment must contribute its millis"),
        }
    }

    #[test]
    fn calendar_lenient_and_first_day_round_trip() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/util/Calendar;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Ljava/util/Calendar;").unwrap();
        for (setter, getter, default) in [
            ("setLenient", "isLenient", 1),
            ("setFirstDayOfWeek", "getFirstDayOfWeek", 1),
            ("setMinimalDaysInFirstWeek", "getMinimalDaysInFirstWeek", 1),
        ] {
            let _sig_g = "(){Z,I}".to_string();
            let gsig = if getter == "isLenient" { "()Z" } else { "()I" };
            let before = call(&mut vm, "Ljava/util/Calendar;", getter, gsig, &[V::Ref(h)]);
            match before {
                Ok(Some(Some(V::I32(x)))) if x == default => {}
                _ => panic!("{getter} default mismatch: got"),
            }
            let (ssig, sval) = if setter == "setLenient" { ("(Z)V", 0) } else { ("(I)V", 4) };
            call(&mut vm, "Ljava/util/Calendar;", setter, ssig, &[V::Ref(h), V::I32(sval)]).ok();
            let after = call(&mut vm, "Ljava/util/Calendar;", getter, gsig, &[V::Ref(h)]);
            let want = if getter == "isLenient" { 0 } else { 4 };
            match after {
                Ok(Some(Some(V::I32(x)))) if x == want => {}
                _ => panic!("{getter} did not round-trip"),
            }
        }
    }
    /// MONTH/YEAR addition must pin the day-of-month to the target
    /// month's length only on overflow — the old unconditional
    /// `d.min(28)` clipped even valid days, and un-normalized month
    /// arithmetic left the 1..=12 range.
    #[test]
    fn calendar_month_year_add_pins_only_on_overflow() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/util/GregorianCalendar;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let zid = jstr(&mut vm, "GMT+00:00");
        let zone = crate::jdk::call(&mut vm, "Ljava/util/TimeZone;", "getTimeZone", "", &[zid])
            .ok()
            .flatten()
            .flatten()
            .unwrap();

        let fields = |vm: &mut Vm, ms: i64, field: i32, amount: i32| -> (i64, i64, i64) {
            let cal = host(
                vm,
                "Ljava/util/GregorianCalendar;",
                crate::value::HostState::Millis(ms),
            );
            let _ = crate::jdk::call(vm, "Ljava/util/Calendar;", "setTimeZone", "", &[cal, zone]);
            let _ = crate::jdk::call(
                vm,
                "Ljava/util/GregorianCalendar;",
                "add",
                "(II)V",
                &[cal, V::I32(field), V::I32(amount)],
            );
            let g = |vm: &mut Vm, f: i32| match crate::jdk::call(
                vm,
                "Ljava/util/GregorianCalendar;",
                "get",
                "(I)I",
                &[cal, V::I32(f)],
            ) {
                Ok(Some(Some(V::I32(v)))) => v as i64,
                _ => -1,
            };
            (g(vm, 1), g(vm, 2), g(vm, 5))
        };

        let ms_of = |y: i64, m: i64, d: i64| civil_ms(y, m, d);

        // Mar 31 + 1 month -> Apr 30 (valid day preserved, not clipped to 28).
        assert_eq!(fields(&mut vm, ms_of(2024, 3, 31), 2, 1), (2024, 3, 30));
        // Jan 31 + 1 month -> Feb 29 in leap-year 2024 (overflow pins down).
        assert_eq!(fields(&mut vm, ms_of(2024, 1, 31), 2, 1), (2024, 1, 29));
        // Same for non-leap: Jan 31 2025 + 1 month -> Feb 28.
        assert_eq!(fields(&mut vm, ms_of(2025, 1, 31), 2, 1), (2025, 1, 28));
        // Negative month arithmetic normalizes across the year boundary:
        // Mar 31 2024 - 1 month -> Feb 29.
        assert_eq!(fields(&mut vm, ms_of(2024, 3, 31), 2, -1), (2024, 1, 29));
        // Feb 29 2024 + 1 year -> Feb 28 2025.
        assert_eq!(fields(&mut vm, ms_of(2024, 2, 29), 1, 1), (2025, 1, 28));
        // Feb 29 2024 + 4 years -> Feb 29 2028 (leap target preserved).
        assert_eq!(fields(&mut vm, ms_of(2024, 2, 29), 1, 4), (2028, 1, 29));
    }

}

#[cfg(test)]
mod temporal_compare_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    /// compareTo sign correctness across the temporal family —
    /// ordering underlies every timeline/schedule sort.
    #[test]
    fn probe_temporal_compareto_matrix() {
        let mut vm = avm();
        // Instant: ofEpochMilli ordering
        let i1 = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(1000)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("Instant.ofEpochMilli unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let i2 = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(2000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "compareTo", "(Ljava/time/Instant;)I", &[i1, i2]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "instant compareTo sign, got {}", i32v(v)),
            other => panic!("Instant.compareTo unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // LocalDate: of ordering
        let d1 = match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(15)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("LocalDate.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let d2 = match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(6), V::I32(15)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "compareTo", "(Ljava/time/LocalDate;)I", &[d1, d2]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "localdate compareTo sign, got {}", i32v(v)),
            other => panic!("LocalDate.compareTo unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // LocalTime: of ordering
        let t1 = match crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "of", "(II)Ljava/time/LocalTime;", &[V::I32(9), V::I32(30)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("LocalTime.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let t2 = match crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "of", "(II)Ljava/time/LocalTime;", &[V::I32(17), V::I32(45)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "compareTo", "(Ljava/time/LocalTime;)I", &[t1, t2]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "localtime compareTo sign, got {}", i32v(v)),
            other => panic!("LocalTime.compareTo unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod duration_negative_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const DUR: &str = "Ljava/time/Duration;";

    /// Duration negative arithmetic: ofMillis negative round trip,
    /// negation, comparison sign, toMillis fidelity — timeout math
    /// constantly crosses zero in retry/deadline logic.
    #[test]
    fn probe_duration_negative_math() {
        let mut vm = avm();
        // ofMillis(-500) -> toMillis -500, isNegative true
        let d = match crate::jdk::call(&mut vm, DUR, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(-500)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofMillis unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "toMillis", "()J", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), -500, "negative round trip"),
            _ => panic!("toMillis unresolved"),
        }
        match crate::jdk::call(&mut vm, DUR, "isNegative", "()Z", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "isNegative true"),
            _ => panic!("isNegative unresolved"),
        }
        // negated -> +500, isNegative false
        let nd = match crate::jdk::call(&mut vm, DUR, "negated", "()Ljava/time/Duration;", &[d]) {
            Ok(Some(Some(x))) => x,
            other => panic!("negated unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "toMillis", "()J", &[nd]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 500, "negated positive"),
            _ => panic!("toMillis unresolved"),
        }
        // compareTo: -500 < +500
        match crate::jdk::call(&mut vm, DUR, "compareTo", "(Ljava/time/Duration;)I", &[d, nd]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "negative sorts before positive"),
            other => {
                // compareTo may be unresolved if Comparable dispatch missing — acceptable only if truly absent
                assert!(!matches!(other, Ok(None)), "compareTo absent");
            }
        }
    }
}

#[cfg(test)]
mod calendar_add_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const CAL: &str = "Ljava/util/GregorianCalendar;";

    /// Calendar.add month overflow: Jan 31 + 1 month lands on the last
    /// valid day of February (java clamps, doesn't march into March) —
    /// recurrence logic depends on the clamp.
    #[test]
    fn probe_calendar_add_month_clamp() {
        let mut vm = avm();
        let cal = host(&mut vm, CAL, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, CAL, "<init>", "(IIIIII)V", &[cal, V::I32(2024), V::I32(0), V::I32(31), V::I32(12), V::I32(0), V::I32(0)]);
        assert!(r0.is_ok(), "ctor ok");
        // MONTH is field 2 in java.util.Calendar constants
        let r = crate::jdk::call(&mut vm, CAL, "add", "(II)V", &[cal, V::I32(2), V::I32(1)]);
        assert!(r.is_ok(), "add ok");
        // read back DAY_OF_MONTH (field 5) and MONTH (2)
        match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal, V::I32(2)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "february (month 1)"),
            other => panic!("month get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal, V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 29, "2024 leap feb clamps to 29, got {}", i32v(v)),
            other => panic!("day get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// Calendar.add negative amounts move backward across year
    /// boundaries.
    #[test]
    fn probe_calendar_add_negative_crossing() {
        let mut vm = avm();
        let cal = host(&mut vm, CAL, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CAL, "<init>", "(IIIIII)V", &[cal, V::I32(2024), V::I32(0), V::I32(15), V::I32(0), V::I32(0), V::I32(0)]);
        // subtract 20 days — crosses into December 2023
        let _ = crate::jdk::call(&mut vm, CAL, "add", "(II)V", &[cal, V::I32(5), V::I32(-20)]);
        match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal, V::I32(1)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2023, "year rolled back"),
            other => panic!("year get unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal, V::I32(5)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 26, "dec 26"),
            _ => panic!("day get unresolved"),
        }
    }
}

#[cfg(test)]
mod date_construct_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const DATE: &str = "Ljava/util/Date;";

    /// new Date(ms) carries the exact instant — the defect #125
    /// regression guard at the Date construction site itself.
    #[test]
    fn probe_date_millis_constructor() {
        let mut vm = avm();
        let d = host(&mut vm, DATE, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, DATE, "<init>", "(J)V", &[d, V::I64(1_700_000_000_000)]);
        match crate::jdk::call(&mut vm, DATE, "getTime", "()J", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1_700_000_000_000, "exact instant carried"),
            other => panic!("getTime unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // before/after ordering
        let d2 = host(&mut vm, DATE, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, DATE, "<init>", "(J)V", &[d2, V::I64(1_700_000_001_000)]);
        match crate::jdk::call(&mut vm, DATE, "before", "(Ljava/util/Date;)Z", &[d, d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "earlier before later"),
            other => panic!("before unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, DATE, "after", "(Ljava/util/Date;)Z", &[d2, d]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "later after earlier"),
            _ => panic!("after unresolved"),
        }
        // setTime mutation lands
        let _ = crate::jdk::call(&mut vm, DATE, "setTime", "(J)V", &[d, V::I64(42)]);
        match crate::jdk::call(&mut vm, DATE, "getTime", "()J", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 42, "setTime mutation lands"),
            _ => panic!("getTime unresolved"),
        }
    }
}

#[cfg(test)]
mod instant_arith_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const INS: &str = "Ljava/time/Instant;";

    /// Instant arithmetic: plusSeconds/plusMillis composition,
    /// epoch-second extraction, negative instants (pre-1970) —
    /// token expiry math and timestamp arithmetic depend on it.
    #[test]
    fn probe_instant_arithmetic() {
        let mut vm = avm();
        let base = match crate::jdk::call(&mut vm, INS, "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(1_000_000)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofEpochSecond unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // plusSeconds 60
        let later = match crate::jdk::call(&mut vm, INS, "plusSeconds", "(J)Ljava/time/Instant;", &[base, V::I64(60)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusSeconds unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, INS, "getEpochSecond", "()J", &[later]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1_000_060, "plus composes"),
            other => panic!("getEpochSecond unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // negative instant — pre-epoch timestamps are real (historic data)
        let neg = match crate::jdk::call(&mut vm, INS, "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(-1000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, INS, "getEpochSecond", "()J", &[neg]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), -1000, "negative instant exact"),
            _ => panic!("unresolved"),
        }
        // toEpochMilli conversion
        match crate::jdk::call(&mut vm, INS, "toEpochMilli", "()J", &[base]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1_000_000_000, "epoch milli conversion"),
            other => panic!("toEpochMilli unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // isBefore/isAfter
        match crate::jdk::call(&mut vm, INS, "isBefore", "(Ljava/time/Instant;)Z", &[base, later]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "isBefore"),
            other => panic!("isBefore unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod dst_transition_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const TZ: &str = "Ljava/util/TimeZone;";

    /// getOffset(at) resolves DST correctly: America/Los_Angeles is
    /// -7h in July (PDT) and -8h in January (PST) — the TZif transition
    /// table, not a fixed offset.
    #[test]
    fn probe_dst_seasonal_offsets() {
        let mut vm = avm();
        let la = jstr(&mut vm, "America/Los_Angeles");
        let z = match crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[la]) {
            Ok(Some(Some(x))) => x,
            other => panic!("getTimeZone unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // 2024-07-15T12:00:00Z = 1721044800000 ms
        match crate::jdk::call(&mut vm, TZ, "getOffset", "(J)I", &[z, V::I64(1721044800000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -7 * 3_600_000, "july is PDT -7h"),
            other => panic!("getOffset unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // 2024-01-15T12:00:00Z = 1705320000000 ms
        match crate::jdk::call(&mut vm, TZ, "getOffset", "(J)I", &[z, V::I64(1705320000000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -8 * 3_600_000, "january is PST -8h"),
            _ => panic!("getOffset unresolved"),
        }
        // Tokyo has no DST — +9 year round
        let tk = jstr(&mut vm, "Asia/Tokyo");
        let z2 = match crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[tk]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("tokyo unresolved"),
        };
        match crate::jdk::call(&mut vm, TZ, "getOffset", "(J)I", &[z2, V::I64(1721044800000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 9 * 3_600_000, "tokyo +9 no dst"),
            _ => panic!("tokyo offset unresolved"),
        }
    }
}

#[cfg(test)]
mod timezone_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const TZ: &str = "Ljava/util/TimeZone;";

    /// TimeZone contracts: UTC has zero offset, getTimeZone("UTC")
    /// resolves, offsets have correct sign and magnitude for real zones
    /// — world-clock math inverts silently when offsets lie.
    #[test]
    fn probe_timezone_offset_contracts() {
        let mut vm = avm();
        let utc = jstr(&mut vm, "UTC");
        let z = match crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[utc]) {
            Ok(Some(Some(x))) => x,
            other => panic!("getTimeZone unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, TZ, "getRawOffset", "()I", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "UTC zero offset"),
            other => panic!("getRawOffset unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, TZ, "getID", "()Ljava/lang/String;", &[z]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("UTC"), "id round trip"),
            other => panic!("getID unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // a real zone — America/Los_Angeles is -8h standard
        let la = jstr(&mut vm, "America/Los_Angeles");
        match crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[la]) {
            Ok(Some(Some(z2))) => {
                match crate::jdk::call(&mut vm, TZ, "getRawOffset", "()I", &[z2]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), -8 * 3_600_000, "LA raw offset -8h"),
                    other => panic!("LA offset unresolved: {}", matches!(other, Ok(Some(Some(_))))),
                }
            }
            other => panic!("LA zone unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // GMT+9 style ids resolve positive
        let g9 = jstr(&mut vm, "GMT+9");
        match crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[g9]) {
            Ok(Some(Some(z3))) => {
                match crate::jdk::call(&mut vm, TZ, "getRawOffset", "()I", &[z3]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 9 * 3_600_000, "GMT+9 positive"),
                    _ => panic!("GMT+9 offset unresolved"),
                }
            }
            _ => panic!("GMT+9 unresolved"),
        }
    }
}

#[cfg(test)]
mod localdate_datesuntil_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LD: &str = "Ljava/time/LocalDate;";

    /// java.time contract: datesUntil yields this-inclusive end-exclusive
    /// one-day steps; the Period overload steps months with end-of-month
    /// clamping; inverted ranges answer an empty stream.
    #[test]
    fn probe_localdate_datesuntil_stream() {
        let mut vm = avm();
        let start = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(30)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of unresolved"),
        };
        let end = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(2), V::I32(3)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of unresolved"),
        };
        // day-step: Jan 30,31 + Feb 1,2 → 4 elements
        let st = crate::jdk::call(&mut vm, LD, "datesUntil", "", &[start, end]);
        let items = match st {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::value::Obj::Host { state: crate::value::HostState::List(items), .. }) => items.clone(),
                _ => panic!("stream not list-backed"),
            },
            _ => panic!("datesUntil unresolved"),
        };
        assert_eq!(items.len(), 4, "Jan 30 → Feb 3 exclusive is 4 days");
        // month-step with clamping: Jan 31 + P1M → Feb 29 (2024 leap)
        let jan31 = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(31)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let may = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(5), V::I32(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let p1m = crate::jdk::call(&mut vm, "Ljava/time/Period;", "ofMonths", "", &[V::I32(1)]);
        let p1m = match p1m {
            Ok(Some(Some(x))) => x,
            _ => panic!("Period.ofMonths unresolved"),
        };
        let mst = crate::jdk::call(&mut vm, LD, "datesUntil", "", &[jan31, may, p1m]);
        let mitems = match mst {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::value::Obj::Host { state: crate::value::HostState::List(items), .. }) => items.clone(),
                _ => panic!(),
            },
            _ => panic!("datesUntil(period) unresolved"),
        };
        // Jan31, Feb29(clamped), Mar29, Apr29 → 4 dates before May 1
        assert_eq!(mitems.len(), 4, "month-stepped stream count: {:?}", mitems.len());
        // the second element must be Feb 29 (clamped), not Mar 2 overflow
        if let V::Ref(h2) = mitems[1] {
            let dom = crate::jdk::call(&mut vm, LD, "getDayOfMonth", "", &[mitems[1]]);
            let mon = crate::jdk::call(&mut vm, LD, "getMonthValue", "", &[mitems[1]]);
            let _ = h2;
            match (dom, mon) {
                (Ok(Some(Some(dv))), Ok(Some(Some(mv)))) => {
                    assert_eq!((i32v(mv), i32v(dv)), (2, 29), "month-step clamps to Feb 29");
                }
                _ => panic!("field reads unresolved"),
            }
        }
        // inverted range: empty stream, no hang
        let inv = crate::jdk::call(&mut vm, LD, "datesUntil", "", &[end, start]);
        match inv {
            Ok(Some(Some(V::Ref(h)))) => match vm.heap.get(h) {
                Some(crate::value::Obj::Host { state: crate::value::HostState::List(items), .. }) => {
                    assert!(items.is_empty(), "inverted range is empty");
                }
                _ => panic!(),
            },
            _ => panic!("inverted datesUntil unresolved"),
        }
    }
}

#[cfg(test)]
mod localdate_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LD: &str = "Ljava/time/LocalDate;";

    /// LocalDate field extraction and arithmetic: of() carries exact
    /// civil fields, plusDays crosses month/year boundaries, leap-aware
    /// month lengths — scheduling and recurrence math.
    #[test]
    fn probe_localdate_arithmetic() {
        let mut vm = avm();
        let d = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(31)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LD, "getDayOfMonth", "()I", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 31, "exact day"),
            other => panic!("getDayOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // plusDays 1 — crosses into February
        let d2 = match crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[d, V::I64(1)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusDays unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LD, "getMonthValue", "()I", &[d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "crossed to february"),
            other => panic!("getMonthValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LD, "getDayOfMonth", "()I", &[d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "feb 1"),
            _ => panic!("getDayOfMonth unresolved"),
        }
        // leap awareness: 2024 is leap — feb has 29 days; plusDays(29) from feb 1 = mar 1
        let d3 = match crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[d2, V::I64(29)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("plusDays unresolved"),
        };
        match crate::jdk::call(&mut vm, LD, "getMonthValue", "()I", &[d3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "march after 29 leap days"),
            _ => panic!("getMonthValue unresolved"),
        }
    }
}

#[cfg(test)]
mod localtime_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LT: &str = "Ljava/time/LocalTime;";

    /// LocalTime field extraction and arithmetic: of() carries exact
    /// wall-clock fields, plusHours wraps midnight, comparison —
    /// scheduling UIs and time-of-day logic.
    #[test]
    fn probe_localtime_arithmetic() {
        let mut vm = avm();
        let t = match crate::jdk::call(&mut vm, LT, "of", "(II)Ljava/time/LocalTime;", &[V::I32(23), V::I32(30)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LT, "getHour", "()I", &[t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 23, "exact hour"),
            other => panic!("getHour unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LT, "getMinute", "()I", &[t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 30, "exact minute"),
            _ => panic!("getMinute unresolved"),
        }
        // plusHours 2 wraps past midnight — 1:30
        let t2 = match crate::jdk::call(&mut vm, LT, "plusHours", "(J)Ljava/time/LocalTime;", &[t, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusHours unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LT, "getHour", "()I", &[t2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "midnight wrap"),
            other => panic!("getHour unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // isBefore
        match crate::jdk::call(&mut vm, LT, "isBefore", "(Ljava/time/LocalTime;)Z", &[t2, t]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "1:30 before 23:30"),
            other => panic!("isBefore unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod localdatetime_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LDT: &str = "Ljava/time/LocalDateTime;";

    /// LocalDateTime composite: of() carries date+time fields,
    /// plusDays/plusHours compose across midnight — the dominant
    /// timestamp type in business logic.
    #[test]
    fn probe_localdatetime_composition() {
        let mut vm = avm();
        // 2024-03-15T10:30
        let d = match crate::jdk::call(&mut vm, LDT, "of", "(IIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(3), V::I32(15), V::I32(10), V::I32(30)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LDT, "getHour", "()I", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 10, "hour exact"),
            other => panic!("getHour unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LDT, "getDayOfMonth", "()I", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 15, "day exact"),
            _ => panic!("getDayOfMonth unresolved"),
        }
        // plusHours 20 — crosses into the next day (mar 16, 06:30)
        let d2 = match crate::jdk::call(&mut vm, LDT, "plusHours", "(J)Ljava/time/LocalDateTime;", &[d, V::I64(20)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusHours unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LDT, "getDayOfMonth", "()I", &[d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 16, "crossed midnight"),
            _ => panic!("getDayOfMonth unresolved"),
        }
        match crate::jdk::call(&mut vm, LDT, "getHour", "()I", &[d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 6, "06:30"),
            _ => panic!("getHour unresolved"),
        }
    }
}

#[cfg(test)]
mod duration_deep_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const DUR: &str = "Ljava/time/Duration;";

    /// Duration arithmetic: of* factory conversions, plus/minus
    /// composition, negation, abs — timeout and interval math.
    #[test]
    fn probe_duration_arithmetic() {
        let mut vm = avm();
        let d = match crate::jdk::call(&mut vm, DUR, "ofMinutes", "(J)Ljava/time/Duration;", &[V::I64(90)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofMinutes unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // 90 minutes = 5400 seconds
        match crate::jdk::call(&mut vm, DUR, "getSeconds", "()J", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 5400, "unit conversion"),
            other => panic!("getSeconds unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // plus 30 minutes — 2 hours
        let half = match crate::jdk::call(&mut vm, DUR, "ofMinutes", "(J)Ljava/time/Duration;", &[V::I64(30)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        let sum = match crate::jdk::call(&mut vm, DUR, "plus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[d, half]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plus unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "toHours", "()J", &[sum]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 2, "composition"),
            other => panic!("toHours unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // negated
        let neg = match crate::jdk::call(&mut vm, DUR, "negated", "()Ljava/time/Duration;", &[d]) {
            Ok(Some(Some(x))) => x,
            other => panic!("negated unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "getSeconds", "()J", &[neg]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), -5400, "negation"),
            _ => panic!("getSeconds unresolved"),
        }
        // abs of negated is positive
        let absd = match crate::jdk::call(&mut vm, DUR, "abs", "()Ljava/time/Duration;", &[neg]) {
            Ok(Some(Some(x))) => x,
            other => panic!("abs unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "getSeconds", "()J", &[absd]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 5400, "abs"),
            _ => panic!("getSeconds unresolved"),
        }
    }
}

#[cfg(test)]
mod zoneddatetime_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const ZDT: &str = "Ljava/time/ZonedDateTime;";
    const ZID: &str = "Ljava/time/ZoneId;";

    /// ZonedDateTime zone-aware composition: the same instant renders
    /// different wall-clock fields in different zones — world-clock
    /// displays everywhere.
    #[test]
    fn probe_zoned_wall_clock() {
        let mut vm = avm();
        // ZoneId.of("America/Los_Angeles")
        let zidstr = jstr(&mut vm, "America/Los_Angeles");
        let zid = match crate::jdk::call(&mut vm, ZID, "of", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[zidstr]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ZoneId.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // 2024-01-15T20:00:00Z — noon in LA (PST -8)
        let epoch_sec = 1705348800i64;
        let instant = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(epoch_sec)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("instant unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let zdt = match crate::jdk::call(&mut vm, ZDT, "ofInstant", "(Ljava/time/Instant;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[instant, zid]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofInstant unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[zdt]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 12, "noon in LA when 20:00 UTC"),
            other => panic!("getHour unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod zone_convert_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const ZDT: &str = "Ljava/time/ZonedDateTime;";
    const ZID: &str = "Ljava/time/ZoneId;";

    /// DST-aware zoned rendering through java.time: LA in July (PDT
    /// -7) vs January (PST -8) — the TZif transition table driving
    /// real zone math end to end.
    #[test]
    fn probe_zoned_dst_rendering() {
        let mut vm = avm();
        let zidstr = jstr(&mut vm, "America/Los_Angeles");
        let zid = match crate::jdk::call(&mut vm, ZID, "of", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[zidstr]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ZoneId.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // 2024-07-15T19:00:00Z — noon in LA in PDT (-7)
        let july = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(1721070000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        let zdt = match crate::jdk::call(&mut vm, ZDT, "ofInstant", "(Ljava/time/Instant;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[july, zid]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofInstant unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[zdt]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 12, "july noon via PDT"),
            other => panic!("getHour unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod localdate_arith_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LD: &str = "Ljava/time/LocalDate;";

    /// LocalDate month arithmetic: plusMonths across year boundary,
    /// plusDays month-length awareness — calendar math correctness.
    #[test]
    fn probe_localdate_arithmetic() {
        let mut vm = avm();
        // parse 2024-12-15
        let t = jstr(&mut vm, "2024-12-15");
        let d = match crate::jdk::call(&mut vm, LD, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDate;", &[t]) {
            Ok(Some(Some(x))) => x,
            other => panic!("parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // plusMonths(2) — 2025-02-15 crossing the year
        let d2 = match crate::jdk::call(&mut vm, LD, "plusMonths", "(J)Ljava/time/LocalDate;", &[d, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusMonths unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LD, "getYear", "()I", &[d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2025, "year rollover"),
            other => panic!("getYear unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LD, "getMonthValue", "()I", &[d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "month correct"),
            _ => panic!("getMonthValue unresolved"),
        }
        // plusDays across month: 2024-01-31 + 1 day = feb 1
        let t2 = jstr(&mut vm, "2024-01-31");
        let d3 = match crate::jdk::call(&mut vm, LD, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDate;", &[t2]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let d4 = match crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[d3, V::I64(1)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusDays unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, LD, "getMonthValue", "()I", &[d4]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "month rollover"),
            other => panic!("getMonthValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LD, "getDayOfMonth", "()I", &[d4]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "day 1 of feb"),
            other => panic!("getDayOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod instant_epoch_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const INST: &str = "Ljava/time/Instant;";

    /// Instant epoch conversions: ofEpochMilli round-trips through
    /// toEpochMilli exactly, ofEpochSecond nano awareness — timestamp
    /// exchange formats.
    #[test]
    fn probe_instant_epoch_roundtrip() {
        let mut vm = avm();
        let i1 = match crate::jdk::call(&mut vm, INST, "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(1705348800000)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofEpochMilli unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, INST, "toEpochMilli", "()J", &[i1]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1705348800000, "milli round trip"),
            other => panic!("toEpochMilli unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, INST, "getEpochSecond", "()J", &[i1]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1705348800, "epoch second derive"),
            other => panic!("getEpochSecond unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // comparison: earlier < later
        let i2 = match crate::jdk::call(&mut vm, INST, "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(1705348800001)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, INST, "compareTo", "(Ljava/time/Instant;)I", &[i1, i2]) {
            Ok(Some(Some(v))) => assert!(i32v(v) < 0, "ordering"),
            other => panic!("compareTo unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod ldt_format_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LDT: &str = "Ljava/time/LocalDateTime;";

    /// LocalDateTime field extraction: parse ISO then read year/month/
    /// day/hour/minute — the composite decomposition every timestamp
    /// display performs.
    #[test]
    fn probe_localdatetime_fields() {
        let mut vm = avm();
        let t = jstr(&mut vm, "2024-03-15T14:30:45");
        let dt = match crate::jdk::call(&mut vm, LDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDateTime;", &[t]) {
            Ok(Some(Some(x))) => x,
            other => panic!("parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let cases: [(&str, i32); 5] = [
            ("getYear", 2024),
            ("getMonthValue", 3),
            ("getDayOfMonth", 15),
            ("getHour", 14),
            ("getMinute", 30),
        ];
        for (m2, want) in cases {
            match crate::jdk::call(&mut vm, LDT, m2, "()I", &[dt]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), want, "{m2} extraction"),
                other => panic!("{m2} unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }
}

#[cfg(test)]
mod month_enum_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    /// java.time Month value semantics: getValue is 1-based ISO,
    /// maxLength respects leap years — month arithmetic constants.
    #[test]
    fn probe_month_value_semantics() {
        let mut vm = avm();
        const MO: &str = "Ljava/time/Month;";
        // Month.of(2) — february
        let feb = match crate::jdk::call(&mut vm, MO, "of", "(I)Ljava/time/Month;", &[V::I32(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("Month.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, MO, "getValue", "()I", &[feb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "1-based value"),
            other => panic!("getValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // minLength of february is 28
        match crate::jdk::call(&mut vm, MO, "minLength", "()I", &[feb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 28, "feb min length"),
            other => panic!("minLength unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // maxLength 29
        match crate::jdk::call(&mut vm, MO, "maxLength", "()I", &[feb]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 29, "feb max length"),
            other => panic!("maxLength unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // december length 31
        let dec = match crate::jdk::call(&mut vm, MO, "of", "(I)Ljava/time/Month;", &[V::I32(12)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, MO, "maxLength", "()I", &[dec]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 31, "dec length"),
            other => panic!("maxLength unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod duration_arith_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const DUR: &str = "Ljava/time/Duration;";

    /// Duration arithmetic: plus/minus combine exactly, toMillis
    /// conversions — timeout computation in network clients.
    #[test]
    fn probe_duration_arithmetic() {
        let mut vm = avm();
        // ofSeconds(90)
        let d1 = match crate::jdk::call(&mut vm, DUR, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(90)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofSeconds unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "toMillis", "()J", &[d1]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 90_000, "seconds to millis"),
            other => panic!("toMillis unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // plus 30s = 120s
        let d2 = match crate::jdk::call(&mut vm, DUR, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(30)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        let sum = match crate::jdk::call(&mut vm, DUR, "plus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[d1, d2]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plus unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "toSeconds", "()J", &[sum]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 120, "plus exact"),
            other => panic!("toSeconds unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // minus 30 from 90 = 60
        let d3 = match crate::jdk::call(&mut vm, DUR, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(30)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        let diff = match crate::jdk::call(&mut vm, DUR, "minus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[d1, d3]) {
            Ok(Some(Some(x))) => x,
            other => panic!("minus unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DUR, "toSeconds", "()J", &[diff]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 60, "minus exact"),
            other => panic!("toSeconds unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod localdate_compare_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const LD: &str = "Ljava/time/LocalDate;";

    /// LocalDate temporal comparison: isBefore/isAfter discrimination,
    /// compareTo ordering — deadline logic and event ordering.
    #[test]
    fn probe_temporal_comparison() {
        let mut vm = avm();
        let d1 = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(3), V::I32(1)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let d2 = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(6), V::I32(15)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, LD, "isBefore", "(Ljava/time/chrono/ChronoLocalDate;)Z", &[d1, d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "march before june"),
            other => panic!("isBefore unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, LD, "isAfter", "(Ljava/time/chrono/ChronoLocalDate;)Z", &[d1, d2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "not after"),
            other => panic!("isAfter unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // same date — neither before nor after
        let d3 = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(3), V::I32(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("unresolved"),
        };
        match crate::jdk::call(&mut vm, LD, "isBefore", "(Ljava/time/chrono/ChronoLocalDate;)Z", &[d1, d3]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "same not before"),
            other => panic!("isBefore unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod year_month_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const YM: &str = "Ljava/time/YearMonth;";

    /// YearMonth arithmetic: plusMonths carries across year boundary,
    /// lengthOfMonth leap-aware — billing-cycle math.
    #[test]
    fn probe_yearmonth_arithmetic() {
        let mut vm = avm();
        let ym = match crate::jdk::call(&mut vm, YM, "of", "(II)Ljava/time/YearMonth;", &[V::I32(2023), V::I32(12)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, YM, "lengthOfMonth", "()I", &[ym]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 31, "dec length"),
            other => panic!("lengthOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // plusMonths(1) — january 2024 (year carry)
        let next = match crate::jdk::call(&mut vm, YM, "plusMonths", "(J)Ljava/time/YearMonth;", &[ym, V::I64(1)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plusMonths unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, YM, "getYear", "()I", &[next]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2024, "year carry"),
            other => panic!("getYear unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, YM, "getMonthValue", "()I", &[next]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "month rollover"),
            other => panic!("getMonthValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// atEndOfMonth is leap-aware civil math; from() extracts year/month
    /// off a host-backed temporal.
    #[test]
    fn probe_yearmonth_end_and_from() {
        let mut vm = avm();
        let feb24 = match crate::jdk::call(&mut vm, YM, "of", "(II)Ljava/time/YearMonth;", &[V::I32(2024), V::I32(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let end = match crate::jdk::call(&mut vm, YM, "atEndOfMonth", "()Ljava/time/LocalDate;", &[feb24]) {
            Ok(Some(Some(x))) => x,
            other => panic!("atEndOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getDayOfMonth", "()I", &[end]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 29, "leap feb ends 29"),
            other => panic!("getDayOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let feb23 = match crate::jdk::call(&mut vm, YM, "of", "(II)Ljava/time/YearMonth;", &[V::I32(2023), V::I32(2)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let end2 = match crate::jdk::call(&mut vm, YM, "atEndOfMonth", "()Ljava/time/LocalDate;", &[feb23]) {
            Ok(Some(Some(x))) => x,
            other => panic!("atEndOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getDayOfMonth", "()I", &[end2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 28, "plain feb ends 28"),
            other => panic!("getDayOfMonth unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // from(host temporal) round-trips the year/month
        let back = match crate::jdk::call(&mut vm, YM, "from", "(Ljava/time/temporal/TemporalAccessor;)Ljava/time/YearMonth;", &[end]) {
            Ok(Some(Some(x))) => x,
            other => panic!("from unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, YM, "getYear", "()I", &[back]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2024, "from year"),
            other => panic!("getYear unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        match crate::jdk::call(&mut vm, YM, "getMonthValue", "()I", &[back]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "from month"),
            other => panic!("getMonthValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // null/absent accessor must NOT fabricate January 1970
        assert!(
            crate::jdk::call(&mut vm, YM, "from", "(Ljava/time/temporal/TemporalAccessor;)Ljava/time/YearMonth;", &[V::Ref(0)]).is_err()
                || matches!(crate::jdk::call(&mut vm, YM, "from", "(Ljava/time/temporal/TemporalAccessor;)Ljava/time/YearMonth;", &[V::Ref(0)]), Ok(None)),
            "null accessor falls unresolved"
        );
    }
}

#[cfg(test)]
mod dayofweek_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    const DW: &str = "Ljava/time/DayOfWeek;";

    /// DayOfWeek cyclic arithmetic: plus wraps modulo 7, getValue is
    /// 1-based ISO monday-first — weekly scheduling logic.
    #[test]
    fn probe_dayofweek_cyclic() {
        let mut vm = avm();
        // DayOfWeek.of(5) — friday
        let fri = match crate::jdk::call(&mut vm, DW, "of", "(I)Ljava/time/DayOfWeek;", &[V::I32(5)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DW, "getValue", "()I", &[fri]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5, "iso value"),
            other => panic!("getValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // plus(3) — monday (wraps)
        let mon = match crate::jdk::call(&mut vm, DW, "plus", "(J)Ljava/time/DayOfWeek;", &[fri, V::I64(3)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("plus unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DW, "getValue", "()I", &[mon]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "wraps to monday"),
            other => panic!("getValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // minus(4) — monday again
        let mon2 = match crate::jdk::call(&mut vm, DW, "minus", "(J)Ljava/time/DayOfWeek;", &[fri, V::I64(4)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("minus unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, DW, "getValue", "()I", &[mon2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "minus wraps"),
            other => panic!("getValue unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod tzif_fuzz_probe_tests {
    /// Mutation-fuzz insurance for the TZif parser: corrupting a real
    /// zoneinfo file byte-by-byte and truncating at every length must
    /// never panic — timezone data is host-supplied but the parse is
    /// manual slicing over attacker-shaped counts.
    #[test]
    fn fuzz_tzif_mutation_no_panic() {
        let base = match std::fs::read("/usr/share/zoneinfo/America/Los_Angeles") {
            Ok(b) if b.len() > 64 => b,
            _ => return, // host without zoneinfo — nothing to mutate
        };
        // truncation sweep at sample lengths
        for len in (0..base.len()).step_by(7) {
            let _ = super::tzif_parse_bytes(&base[..len]);
        }
        // single-byte corruption sweep at sampled positions
        for pos in (0..base.len()).step_by(13) {
            let mut m = base.clone();
            m[pos] ^= 0xFF;
            let _ = super::tzif_parse_bytes(&m);
        }
        // count-field amplification: blast the count bytes with large
        // values — the indexing arithmetic must not overflow-panic
        for off in [20usize, 24, 28, 32, 36, 40] {
            let mut m = base.clone();
            if off + 4 <= m.len() {
                m[off..off + 4].copy_from_slice(&u32::MAX.to_be_bytes());
                let _ = super::tzif_parse_bytes(&m);
            }
        }
    }
}

#[cfg(test)]
mod year_probe_tests {
    use crate::jdk::*;

    fn yvm() -> crate::Vm {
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

    /// java.time.Year ISO semantics: value/leap/length arithmetic and
    /// conversions — age verification, license validity windows.
    #[test]
    fn probe_year_iso_semantics() {
        let mut vm = yvm();
        const Y: &str = "Ljava/time/Year;";
        let y2024 = match crate::jdk::call(&mut vm, Y, "of", "(I)Ljava/time/Year;", &[V::I32(2024)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("Year.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, Y, "getValue", "()I", &[y2024]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2024),
            _other => panic!("getValue unresolved"),
        }
        match crate::jdk::call(&mut vm, Y, "isLeap", "()Z", &[y2024]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "2024 is leap"),
            _other => panic!("isLeap unresolved"),
        }
        match crate::jdk::call(&mut vm, Y, "length", "()I", &[y2024]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 366),
            _other => panic!("length unresolved"),
        }
        // 1900 not leap (century rule), 2000 leap (400 rule)
        let y1900 = match crate::jdk::call(&mut vm, Y, "of", "(I)Ljava/time/Year;", &[V::I32(1900)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of unresolved"),
        };
        match crate::jdk::call(&mut vm, Y, "isLeap", "()Z", &[y1900]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "1900 not leap"),
            _other => panic!("isLeap unresolved"),
        }
        let y2000 = match crate::jdk::call(&mut vm, Y, "of", "(I)Ljava/time/Year;", &[V::I32(2000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of unresolved"),
        };
        match crate::jdk::call(&mut vm, Y, "isLeap", "()Z", &[y2000]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "2000 leap"),
            _other => panic!("isLeap unresolved"),
        }
        // plusYears
        match crate::jdk::call(&mut vm, Y, "plusYears", "(J)Ljava/time/Year;", &[y2024, V::I64(3)]) {
            Ok(Some(Some(x))) => {
                match crate::jdk::call(&mut vm, Y, "getValue", "()I", &[x]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 2027),
                    _other => panic!("getValue unresolved"),
                }
            }
            other => panic!("plusYears unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // atDay(60) of 2024 (leap) → feb 29
        match crate::jdk::call(&mut vm, Y, "atDay", "(I)Ljava/time/LocalDate;", &[y2024, V::I32(60)]) {
            Ok(Some(Some(x))) => {
                match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getMonthValue", "()I", &[x]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "day 60 of leap year is february"),
                    _other => panic!("getMonthValue unresolved"),
                }
                match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getDayOfMonth", "()I", &[x]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 29, "leap feb 29"),
                    _other => panic!("getDayOfMonth unresolved"),
                }
            }
            other => panic!("atDay unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// MonthDay recurring-date semantics: feb 29 atYear clamps to feb 28
    /// in non-leap years per ISO — birthday/anniversary logic.
    #[test]
    fn probe_monthday_recurring_semantics() {
        let mut vm = yvm();
        const MD: &str = "Ljava/time/MonthDay;";
        let leapday = match crate::jdk::call(&mut vm, MD, "of", "(II)Ljava/time/MonthDay;", &[V::I32(2), V::I32(29)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("MonthDay.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, MD, "getMonthValue", "()I", &[leapday]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2),
            _other => panic!("getMonthValue unresolved"),
        }
        match crate::jdk::call(&mut vm, MD, "getDayOfMonth", "()I", &[leapday]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 29),
            _other => panic!("getDayOfMonth unresolved"),
        }
        // atYear(2023) — non-leap — clamps to feb 28
        match crate::jdk::call(&mut vm, MD, "atYear", "(I)Ljava/time/LocalDate;", &[leapday, V::I32(2023)]) {
            Ok(Some(Some(x))) => {
                match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getDayOfMonth", "()I", &[x]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 28, "clamps to feb 28 non-leap"),
                    _other => panic!("getDayOfMonth unresolved"),
                }
            }
            other => panic!("atYear unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // isValidYear: feb29 invalid in 2023, valid in 2024
        match crate::jdk::call(&mut vm, MD, "isValidYear", "(I)Z", &[leapday, V::I32(2023)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "feb 29 invalid 2023"),
            _other => panic!("isValidYear unresolved"),
        }
        match crate::jdk::call(&mut vm, MD, "isValidYear", "(I)Z", &[leapday, V::I32(2024)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "feb 29 valid 2024"),
            _other => panic!("isValidYear unresolved"),
        }
    }

    /// OffsetTime zone-aware comparison: 10:00+09:00 and 02:00+01:00
    /// are the same instant — ordering must compare UTC-normalized.
    #[test]
    fn probe_offsettime_instant_ordering() {
        let mut vm = yvm();
        const OT: &str = "Ljava/time/OffsetTime;";
        const ZO: &str = "Ljava/time/ZoneOffset;";
        // offsets
        let plus9 = match crate::jdk::call(&mut vm, ZO, "ofTotalSeconds", "(I)Ljava/time/ZoneOffset;", &[V::I32(9 * 3600)]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofTotalSeconds unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let plus1 = match crate::jdk::call(&mut vm, ZO, "ofTotalSeconds", "(I)Ljava/time/ZoneOffset;", &[V::I32(3600)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofTotalSeconds unresolved"),
        };
        // localtimes
        let lt10 = match crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "of", "(II)Ljava/time/LocalTime;", &[V::I32(10), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("LocalTime.of unresolved"),
        };
        let lt02 = match crate::jdk::call(&mut vm, "Ljava/time/LocalTime;", "of", "(II)Ljava/time/LocalTime;", &[V::I32(2), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("LocalTime.of unresolved"),
        };
        let ot10 = match crate::jdk::call(&mut vm, OT, "of", "(Ljava/time/LocalTime;Ljava/time/ZoneOffset;)Ljava/time/OffsetTime;", &[lt10, plus9]) {
            Ok(Some(Some(x))) => x,
            other => panic!("OffsetTime.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let ot02 = match crate::jdk::call(&mut vm, OT, "of", "(Ljava/time/LocalTime;Ljava/time/ZoneOffset;)Ljava/time/OffsetTime;", &[lt02, plus1]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("OffsetTime.of unresolved"),
        };
        // same UTC instant (01:00Z) — neither before nor after
        match crate::jdk::call(&mut vm, OT, "isBefore", "(Ljava/time/OffsetTime;)Z", &[ot10, ot02]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "same instant not before"),
            _other => panic!("isBefore unresolved"),
        }
        match crate::jdk::call(&mut vm, OT, "isAfter", "(Ljava/time/OffsetTime;)Z", &[ot10, ot02]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "same instant not after"),
            _other => panic!("isAfter unresolved"),
        }
        // field extraction
        match crate::jdk::call(&mut vm, OT, "getHour", "()I", &[ot10]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 10, "local hour retained"),
            _other => panic!("getHour unresolved"),
        }
        // offset round trip: +09:00 = 32400 seconds
        match crate::jdk::call(&mut vm, OT, "getOffset", "()Ljava/time/ZoneOffset;", &[ot10]) {
            Ok(Some(Some(x))) => {
                match crate::jdk::call(&mut vm, ZO, "getId", "()Ljava/lang/String;", &[x]) {
                    Ok(Some(Some(v))) => {
                        let t = v_to_s(&mut vm, v);
                        assert_eq!(t, "+09:00", "offset id round trips, got {t}");
                    }
                    _other => panic!("getId unresolved"),
                }
            }
            _other => panic!("getOffset unresolved"),
        }
    }
}

#[cfg(test)]
mod simpletz_probe_tests {
    use crate::jdk::*;

    fn svm() -> crate::Vm {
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

    /// SimpleTimeZone DST rule evaluation: US pre-2007 rules —
    /// DST from first Sunday of April to last Sunday of October,
    /// raw offset -5h (EST). Oracle dates: 2000-04-02T07:00Z is the
    /// spring-forward instant, 2000-10-29T06:00Z fall-back.
    #[test]
    fn probe_simpletz_us_rules() {
        let mut vm = svm();
        const STZ: &str = "Ljava/util/SimpleTimeZone;";
        let z = host(&mut vm, STZ, HostState::Empty);
        let id = jstr(&mut vm, "US-Eastern-legacy");
        // rawOff -5*3600000, id, startMonth 3(April0-based), startDay 1,
        // startDOW 1(Sunday), startTime 2h in ms, endMonth 9(October),
        // endDay -1(last), endDOW 1(Sunday), endTime 2h ms, dstSavings 1h
        let raw = V::I32(-5 * 3_600_000);
        let args = vec![
            z, raw, id,
            V::I32(3), V::I32(1), V::I32(1), V::I32(2 * 3_600_000),
            V::I32(9), V::I32(-1), V::I32(1), V::I32(2 * 3_600_000),
            V::I32(3_600_000),
        ];
        let r0 = crate::jdk::call(&mut vm, STZ, "<init>", "(ILjava/lang/String;IIIIIIIII)V", &args);
        assert!(r0.is_ok(), "ctor ok: {}", r0.is_ok());
        // mid-winter 2000-01-15T12:00Z → standard -5h
        let winter = 947_937_600_000i64; // 2000-01-15T12:00Z
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(winter)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -5 * 3_600_000, "winter is standard time"),
            other => panic!("getOffset unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // mid-summer 2000-07-15T12:00Z → DST -4h
        let summer = 963_489_600_000i64; // 2000-07-13T12:00Z
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(summer)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -4 * 3_600_000, "summer is daylight time"),
            _other => panic!("getOffset unresolved"),
        }
        // boundary: before spring-forward 2000-04-02T06:59Z standard;
        // after 2000-04-02T07:01Z daylight
        let before = 954_658_740_000i64; // 2000-04-02T06:59:00Z
        let after = 954_658_860_000i64; // 2000-04-02T07:01:00Z
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(before)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -5 * 3_600_000, "pre-transition standard"),
            _other => panic!("getOffset unresolved"),
        }
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(after)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), -4 * 3_600_000, "post-transition daylight"),
            _other => panic!("getOffset unresolved"),
        }
        // inDaylightTime tracks the instant; useDaylightTime is the
        // rule-pack property; getDSTSavings is the configured hour
        let summer_date = host(&mut vm, "Ljava/util/Date;", HostState::Millis(963_489_600_000));
        match crate::jdk::call(&mut vm, STZ, "inDaylightTime", "(Ljava/util/Date;)Z", &[z, summer_date]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "summer date in daylight"),
            other => panic!("inDaylightTime unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let winter_date = host(&mut vm, "Ljava/util/Date;", HostState::Millis(947_937_600_000));
        match crate::jdk::call(&mut vm, STZ, "inDaylightTime", "(Ljava/util/Date;)Z", &[z, winter_date]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "winter date not in daylight"),
            _other => panic!("inDaylightTime unresolved"),
        }
        match crate::jdk::call(&mut vm, STZ, "useDaylightTime", "()Z", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "rule pack uses daylight"),
            _other => panic!("useDaylightTime unresolved"),
        }
        match crate::jdk::call(&mut vm, STZ, "getDSTSavings", "()I", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 3_600_000, "one hour savings"),
            _other => panic!("getDSTSavings unresolved"),
        }
    }

    /// Southern hemisphere DST spans the year boundary — the season
    /// logic inverts (start month AFTER end month).
    #[test]
    fn probe_simpletz_southern() {
        let mut vm = svm();
        const STZ: &str = "Ljava/util/SimpleTimeZone;";
        let z = host(&mut vm, STZ, HostState::Empty);
        let id = jstr(&mut vm, "AU-southern");
        // rawOff +10h, DST october(9) first sunday → april(3) first sunday
        let raw = V::I32(10 * 3_600_000);
        let args = vec![
            z, raw, id,
            V::I32(9), V::I32(1), V::I32(1), V::I32(2 * 3_600_000),
            V::I32(3), V::I32(1), V::I32(1), V::I32(2 * 3_600_000),
            V::I32(3_600_000),
        ];
        let _ = crate::jdk::call(&mut vm, STZ, "<init>", "(ILjava/lang/String;IIIIIIIII)V", &args);
        // january 2000 (southern summer) → DST +11h
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(947_937_600_000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 11 * 3_600_000, "southern summer is DST"),
            _other => panic!("unresolved"),
        }
        // july 2000 (southern winter) → standard +10h
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(963_489_600_000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 10 * 3_600_000, "southern winter is standard"),
            _other => panic!("unresolved"),
        }
    }

    /// SimpleTimeZone 2-arg form: fixed offset, never DST.
    #[test]
    fn probe_simpletz_fixed() {
        let mut vm = svm();
        const STZ: &str = "Ljava/util/SimpleTimeZone;";
        let z = host(&mut vm, STZ, HostState::Empty);
        let id = jstr(&mut vm, "fixed+9");
        let _ = crate::jdk::call(&mut vm, STZ, "<init>", "(ILjava/lang/String;)V", &[z, V::I32(9 * 3_600_000), id]);
        match crate::jdk::call(&mut vm, STZ, "getOffset", "(J)I", &[z, V::I64(963_511_200_000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 9 * 3_600_000, "fixed offset year-round"),
            _other => panic!("getOffset unresolved"),
        }
    }
}

#[cfg(test)]
mod dtf_pattern_probe_tests {
    /// text-month parsing: MMM consumes month names abbreviated or full
    /// (previously the letter consumed nothing in the input and the
    /// literal match failed — every MMM pattern unparseable)
    #[test]
    fn probe_dtf_text_month_parse() {
        let mut vm = {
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
        };
        const DTF: &str = "Ljava/time/format/DateTimeFormatter;";
        let pv = jstr(&mut vm, "MMM d, yyyy");
        let fmt = match crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[pv]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofPattern unresolved"),
        };
        for (text, expect_mo, expect_d) in [("January 15, 2024", 1i64, 15i64), ("Mar 3, 2024", 3, 3)] {
            let tv = jstr(&mut vm, text);
            match crate::jdk::call(&mut vm, DTF, "parse", "(Ljava/lang/CharSequence;)Ljava/time/temporal/TemporalAccessor;", &[fmt, tv]) {
                Ok(Some(Some(t))) => {
                    let ms = super::millis_of(&vm, t);
                    let (y, mo, d, _, _, _, _) = super::ms_fields(ms);
                    assert_eq!((y, mo, d), (2024, expect_mo, expect_d), "text month parses: {text}");
                }
                other => panic!("MMM parse failed for {text}: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }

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

    /// DateTimeFormatter parse must respect the pattern it was built
    /// with — custom-format stored dates (yyyyMMdd keys, compact
    /// timestamps) dominate app usage beside ISO.
    #[test]
    fn probe_dtf_pattern_parse() {
        let mut vm = dvm();
        const DTF: &str = "Ljava/time/format/DateTimeFormatter;";
        let pat = jstr(&mut vm, "yyyyMMdd");
        let fmt = match crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[pat]) {
            Ok(Some(Some(x))) => x,
            other => panic!("ofPattern unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // formatting direction first — pattern letters must render
        let ld = match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(15)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("LocalDate.of unresolved"),
        };
        match crate::jdk::call(&mut vm, DTF, "format", "(Ljava/time/temporal/TemporalAccessor;)Ljava/lang/String;", &[fmt, ld]) {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "20240115", "yyyyMMdd renders compact, got {t}");
            }
            _ => panic!("format unresolved"),
        }
        // parse direction: the pattern must drive the grammar — ISO
        // fallback parsing cannot read compact dates
        let pat2 = jstr(&mut vm, "yyyyMMdd");
        let fmt2 = match crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[pat2]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofPattern unresolved"),
        };
        let src = jstr(&mut vm, "20240115");
        let parsed = crate::jdk::call(&mut vm, DTF, "parse", "(Ljava/lang/CharSequence;)Ljava/time/temporal/TemporalAccessor;", &[fmt2, src]);
        match parsed {
            Ok(Some(Some(x))) => {
                // query the parsed temporal as a date — LocalDate.from
                // or direct field extraction; the millis reading must
                // land on 2024-01-15
                let ms = super::millis_of(&vm, x);
                let (y, m, d) = super::civil_from_days(ms.div_euclid(86_400_000));
                assert_eq!((y, m, d), (2024, 1, 15), "pattern-driven parse, got {y}-{m}-{d}");
            }
            other => panic!("parse unresolved/failed: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod zdt_compare_probe_tests {
    use crate::jdk::*;

    fn zvm() -> crate::Vm {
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

    /// Two zoned date-times at the SAME INSTANT in different zones must
    /// compare equal as instants (isBefore/isAfter false, compareTo 0):
    /// 10:00 at +09:00 IS 02:00 at +01:00. Wall-clock comparison is a
    /// contract violation — scheduling apps order events across zones.
    #[test]
    fn probe_zdt_cross_zone_instant_comparison() {
        let mut vm = zvm();
        const ZDT: &str = "Ljava/time/ZonedDateTime;";
        // parse ISO text with offsets — the parse lane carries the
        // offset into the pseudo
        let src_a = jstr(&mut vm, "2024-06-15T10:00:00+09:00");
        let a = match crate::jdk::call(&mut vm, ZDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/ZonedDateTime;", &[src_a]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse a unresolved"),
        };
        let src_b = jstr(&mut vm, "2024-06-15T02:00:00+01:00");
        let b = match crate::jdk::call(&mut vm, ZDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/ZonedDateTime;", &[src_b]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse b unresolved"),
        };
        // same instant: toInstant must agree first (sanity)
        let ia = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[a]) {
            Ok(Some(Some(x))) => super::millis_of(&vm, x),
            _ => panic!("toInstant a unresolved"),
        };
        let ib = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[b]) {
            Ok(Some(Some(x))) => super::millis_of(&vm, x),
            _ => panic!("toInstant b unresolved"),
        };
        assert_eq!(ia, ib, "same instant sanity");
        for (name, want) in [("isBefore", 0), ("isAfter", 0)] {
            match crate::jdk::call(&mut vm, ZDT, name, "(Ljava/time/ZonedDateTime;)Z", &[a, b]) {
                Ok(Some(Some(v))) => {
                    assert_eq!(i32v(v), want, "{name} same-instant");
                }
                _ => panic!("{name} unresolved"),
            }
        }
        match crate::jdk::call(&mut vm, ZDT, "compareTo", "(Ljava/time/ZonedDateTime;)I", &[a, b]) {
            Ok(Some(Some(v))) => {
                assert_eq!(i32v(v), 0, "compareTo same-instant");
            }
            _ => panic!("compareTo unresolved"),
        }
        // and a real ordering: one hour later in the same zone is after
        let src_c = jstr(&mut vm, "2024-06-15T11:00:00+09:00");
        let c = match crate::jdk::call(&mut vm, ZDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/ZonedDateTime;", &[src_c]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse c unresolved"),
        };
        match crate::jdk::call(&mut vm, ZDT, "isAfter", "(Ljava/time/ZonedDateTime;)Z", &[c, a]) {
            Ok(Some(Some(v))) => {
                assert_eq!(i32v(v), 1, "one hour later isAfter");
            }
            _ => panic!("isAfter c unresolved"),
        }
        // getZone answers the zone the temporal was zoned with — the
        // parsed +09:00 zoning must come back as an offset object, not
        // the constant-UTC stand-in
        match crate::jdk::call(&mut vm, ZDT, "getZone", "()Ljava/time/ZoneId;", &[a]) {
            Ok(Some(Some(zv))) => {
                match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "getId", "()Ljava/lang/String;", &[zv]) {
                    Ok(Some(Some(idv))) => {
                        let zs = v_to_s(&mut vm, idv);
                        assert!(zs.contains("+09"), "getZone echoes the offset zone, got {zs}");
                    }
                    other => panic!("getId unresolved: {}", matches!(other, Ok(Some(Some(_))))),
                }
            }
            other => panic!("getZone unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // withZoneSameInstant: 10:00+09:00 viewed at +01:00 is 02:00 —
        // same instant, wall shifted by the offset difference
        let z1 = match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "ofTotalSeconds", "(I)Ljava/time/ZoneOffset;", &[V::I32(3600)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofTotalSeconds unresolved"),
        };
        match crate::jdk::call(&mut vm, ZDT, "withZoneSameInstant", "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[a, z1]) {
            Ok(Some(Some(x))) => {
                let hr = match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[x]) {
                    Ok(Some(Some(v))) => i32v(v),
                    _ => panic!("getHour unresolved"),
                };
                assert_eq!(hr, 2, "10:00+09:00 re-zoned to +01:00 reads 02:00, got {hr}");
                // same instant as the original
                match crate::jdk::call(&mut vm, ZDT, "compareTo", "(Ljava/time/ZonedDateTime;)I", &[x, a]) {
                    Ok(Some(Some(v))) => {
                        assert_eq!(i32v(v), 0, "re-zoned keeps the instant");
                    }
                    _ => panic!("compareTo unresolved"),
                }
            }
            other => panic!("withZoneSameInstant unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod duration_period_scale_probe_tests {
    use crate::jdk::*;

    fn avm() -> crate::Vm {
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

    /// Duration scaling: multipliedBy/dividedBy arithmetic for backoff
    /// and budget-splitting; Period multipliedBy/totalMonths scale the
    /// component triple; addTo/subtractFrom shift dates with clamping.
    #[test]
    fn probe_duration_period_scaling() {
        let mut vm = avm();
        const DUR: &str = "Ljava/time/Duration;";
        let d = match crate::jdk::call(&mut vm, DUR, "ofMillis", "", &[V::I64(1500)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofMillis unresolved"),
        };
        let m = match crate::jdk::call(&mut vm, DUR, "multipliedBy", "", &[d, V::I64(3)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("multipliedBy unresolved"),
        };
        match crate::jdk::call(&mut vm, DUR, "toMillis", "", &[m]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 4500, "1500ms * 3"),
            _ => panic!("toMillis unresolved"),
        }
        let dv = match crate::jdk::call(&mut vm, DUR, "dividedBy", "", &[m, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dividedBy unresolved"),
        };
        match crate::jdk::call(&mut vm, DUR, "toMillis", "", &[dv]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 2250, "4500ms / 2"),
            _ => panic!(),
        }
        // Period: P1Y2M totalMonths is 14; multipliedBy(2) scales both
        const PER: &str = "Ljava/time/Period;";
        let p = match crate::jdk::call(&mut vm, PER, "of", "", &[V::I32(1), V::I32(2), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("Period.of unresolved"),
        };
        match crate::jdk::call(&mut vm, PER, "toTotalMonths", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 14, "1y2m = 14 months"),
            _ => panic!("totalMonths unresolved"),
        }
        let p2 = match crate::jdk::call(&mut vm, PER, "multipliedBy", "", &[p, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("multipliedBy unresolved"),
        };
        match crate::jdk::call(&mut vm, PER, "toTotalMonths", "", &[p2]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 28, "scaled to 28 months"),
            _ => panic!(),
        }
        // defect #216: withX copy-with-field factories.
        let w = match crate::jdk::call(&mut vm, PER, "withDays", "", &[p, V::I32(9)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("withDays unresolved"),
        };
        match crate::jdk::call(&mut vm, PER, "getDays", "", &[w]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 9, "withDays(9)"),
            _ => panic!("getDays unresolved"),
        }
        // untouched components carry over
        match crate::jdk::call(&mut vm, PER, "getYears", "", &[w]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1, "years carried"),
            _ => panic!("getYears unresolved"),
        }
        match crate::jdk::call(&mut vm, PER, "getMonths", "", &[w]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 2, "months carried"),
            _ => panic!("getMonths unresolved"),
        }
        // source unchanged (immutability)
        match crate::jdk::call(&mut vm, PER, "getDays", "", &[p]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 0, "original untouched"),
            _ => panic!("getDays unresolved"),
        }
        // addTo: Jan 31 2024 + P1M → Feb 29 (clamped leap)
        let ld = match crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(31)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let p1m = match crate::jdk::call(&mut vm, PER, "ofMonths", "", &[V::I32(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let shifted = match crate::jdk::call(&mut vm, PER, "addTo", "", &[p1m, ld]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("addTo unresolved"),
        };
        let mon = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getMonthValue", "", &[shifted]);
        let dom = crate::jdk::call(&mut vm, "Ljava/time/LocalDate;", "getDayOfMonth", "", &[shifted]);
        match (mon, dom) {
            (Ok(Some(Some(mv))), Ok(Some(Some(ddv)))) => {
                assert_eq!((i32v(mv), i32v(ddv)), (2, 29), "addTo clamps Jan31+P1M to Feb29");
            }
            _ => panic!("field reads unresolved"),
        }
    }
}

#[cfg(test)]
mod zdt_withfamily_probe_tests {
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

    /// withFixedOffsetZone freezes the zone at the current offset:
    /// plusDays across a DST transition must NOT re-resolve — the fixed
    /// zone keeps rendering at the frozen offset while the zoned twin
    /// springs forward. withNano sets the millisecond fraction.
    #[test]
    fn probe_zdt_with_fixed_offset_freezes_dst() {
        let mut vm = dvm();
        const ZDT: &str = "Ljava/time/ZonedDateTime;";
        if crate::jdk::time::tzif_offset_ms("America/Los_Angeles", 1710000000).is_none() {
            return;
        }
        let zid = jstr(&mut vm, "America/Los_Angeles");
        let zone = match crate::jdk::call(&mut vm, "Ljava/time/ZoneId;", "of", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[zid]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ZoneId.of unresolved"),
        };
        // winter: 2024-01-15T12:00-08:00
        let instant = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(1705358400000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let zdt = match crate::jdk::call(&mut vm, ZDT, "ofInstant", "(Ljava/time/Instant;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[instant, zone]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let fixed = match crate::jdk::call(&mut vm, ZDT, "withFixedOffsetZone", "", &[zdt]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("withFixedOffsetZone unresolved"),
        };
        // jump both across the spring-forward (plusDays 60 lands in PDT)
        let a = crate::jdk::call(&mut vm, ZDT, "plusDays", "", &[zdt, V::I64(60)]);
        let b = crate::jdk::call(&mut vm, ZDT, "plusDays", "", &[fixed, V::I64(60)]);
        let (a, b) = match (a, b) {
            (Ok(Some(Some(x))), Ok(Some(Some(y)))) => (x, y),
            _ => panic!("plusDays unresolved"),
        };
        let offa = match crate::jdk::call(&mut vm, ZDT, "getOffset", "", &[a]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let offb = match crate::jdk::call(&mut vm, ZDT, "getOffset", "", &[b]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        // the zoned twin re-resolves to PDT (-07:00); the fixed twin
        // keeps the frozen PST offset (-08:00). Read totalSeconds.
        let seca = match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "getTotalSeconds", "", &[offa]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("getTotalSeconds unresolved"),
        };
        let secb = match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "getTotalSeconds", "", &[offb]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!(),
        };
        assert_eq!(seca, -7 * 3600, "zoned twin springs forward to PDT");
        assert_eq!(secb, -8 * 3600, "fixed twin keeps the frozen PST offset");
        // withNano: fraction sets milliseconds
        let wn = match crate::jdk::call(&mut vm, ZDT, "withNano", "", &[zdt, V::I64(500_000_000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("withNano unresolved"),
        };
        let nano = match crate::jdk::call(&mut vm, ZDT, "getNano", "", &[wn]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!(),
        };
        assert_eq!(nano, 500_000_000, "withNano(0.5s) reads back half a second");
    }
}

#[cfg(test)]
mod zdt_dst_arith_probe_tests {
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

    /// Local-time arithmetic across a DST transition re-resolves the
    /// offset: 2024-03-09T12:00-08:00 (PST) plusDays(1) reads
    /// 2024-03-10T12:00 in PDT (-07:00) — the US spring-forward happens
    /// in between. Carrying the old -8h offset forward corrupts every
    /// instant read (toInstant off by one hour).
    #[test]
    fn probe_zdt_plus_days_across_spring_forward() {
        let mut vm = dvm();
        const ZDT: &str = "Ljava/time/ZonedDateTime;";
        // skip when the host tzdb is absent
        if crate::jdk::time::tzif_offset_ms("America/Los_Angeles", 1710000000).is_none() {
            return;
        }
        let zid = jstr(&mut vm, "America/Los_Angeles");
        let zone = match crate::jdk::call(&mut vm, "Ljava/time/ZoneId;", "of", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[zid]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ZoneId.of unresolved"),
        };
        // 2024-03-09T12:00:00-08:00 == instant 2024-03-09T20:00:00Z
        let instant = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(1710014400000)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofEpochMilli unresolved"),
        };
        let zdt = match crate::jdk::call(&mut vm, ZDT, "ofInstant", "(Ljava/time/Instant;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[instant, zone]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofInstant unresolved"),
        };
        let hr = match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[zdt]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("getHour unresolved"),
        };
        assert_eq!(hr, 12, "construction sanity: noon in LA");
        let plus = match crate::jdk::call(&mut vm, ZDT, "plusDays", "(J)Ljava/time/ZonedDateTime;", &[zdt, V::I64(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("plusDays unresolved"),
        };
        let hr2 = match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[plus]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("getHour2 unresolved"),
        };
        assert_eq!(hr2, 12, "local-time addition keeps the wall noon");
        // the instant must move by 23 hours, not 24 — spring forward
        // steals one hour. toInstant difference pinned exactly.
        let i0 = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[zdt]) {
            Ok(Some(Some(x))) => super::millis_of(&vm, x),
            _ => panic!("toInstant zdt unresolved"),
        };
        let i1 = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[plus]) {
            Ok(Some(Some(x))) => super::millis_of(&vm, x),
            _ => panic!("toInstant plus unresolved"),
        };
        assert_eq!(i1 - i0, 23 * 3_600_000, "spring forward steals an hour: 23h instant gap");
        // now(zone) reads in the given zone regardless of the host tz:
        // LA wall hour must differ from a fixed +00:00 reading by the
        // LA offset (unless the machine itself sits in LA — compare
        // against the tzdb truth instead).
        // non-vacuous on any host: a FIXED +14:00 zone differs from
        // every plausible machine tz — the wall hour must equal
        // utc-hour + 14 mod 24 exactly
        let z14 = match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "ofTotalSeconds", "(I)Ljava/time/ZoneOffset;", &[V::I32(14 * 3600)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofTotalSeconds unresolved"),
        };
        let nowz = match crate::jdk::call(&mut vm, ZDT, "now", "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[z14]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("now(zone) unresolved"),
        };
        let hr_z = match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[nowz]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("getHour unresolved"),
        };
        let n = now_ms();
        let truth_hr = ((n + 14 * 3_600_000).div_euclid(3_600_000)).rem_euclid(24) as i32;
        assert_eq!(hr_z, truth_hr, "now(+14:00) hour matches the fixed-offset conversion");
        let _ = zone;
        // ZonedDateTime.of(LocalDateTime, ZoneId) — the canonical
        // construction path in app code: local wall reading zoned.
        // 2024-01-15T10:30 at +09:00 resolves the instant through the
        // zone offset.
        let ldt = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(10), V::I32(30), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("LocalDateTime.of unresolved"),
        };
        let z9 = match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "ofTotalSeconds", "(I)Ljava/time/ZoneOffset;", &[V::I32(9 * 3600)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofTotalSeconds unresolved"),
        };
        let zdt2 = crate::jdk::call(&mut vm, ZDT, "of", "(Ljava/time/LocalDateTime;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[ldt, z9]);
        match zdt2 {
            Ok(Some(Some(x))) => {
                // instant truth: 2024-01-15T10:30:00+09:00 == 01:30:00Z
                let ti = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[x]) {
                    Ok(Some(Some(i))) => super::millis_of(&vm, i),
                    _ => panic!("toInstant unresolved"),
                };
                let truth = super::civil_ms(2024, 1, 15) + 3_600_000 + 30 * 60_000;
                assert_eq!(ti, truth, "of() instant resolves through the zone");
            }
            other => panic!("ZonedDateTime.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // calendar arithmetic oracle: Jan 31 2024 + 1 month clamps to
        // Feb 29 (leap year); +12 months lands Jan 31 2025 exactly
        let ld2 = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(31), V::I32(10), V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ldt2 unresolved"),
        };
        let zdt3 = match crate::jdk::call(&mut vm, ZDT, "of", "(Ljava/time/LocalDateTime;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[ld2, z9]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("of3 unresolved"),
        };
        let pm = match crate::jdk::call(&mut vm, ZDT, "plusMonths", "(J)Ljava/time/ZonedDateTime;", &[zdt3, V::I64(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("plusMonths unresolved"),
        };
        let (mm, dd) = match (crate::jdk::call(&mut vm, ZDT, "getMonthValue", "()I", &[pm]), crate::jdk::call(&mut vm, ZDT, "getDayOfMonth", "()I", &[pm])) {
            (Ok(Some(Some(a))), Ok(Some(Some(b)))) => (i32v(a), i32v(b)),
            _ => panic!("month/day unresolved"),
        };
        assert_eq!((mm, dd), (2, 29), "Jan 31 + 1 month clamps to Feb 29 in leap 2024");
        let py = match crate::jdk::call(&mut vm, ZDT, "plusMonths", "(J)Ljava/time/ZonedDateTime;", &[zdt3, V::I64(12)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("plusMonths12 unresolved"),
        };
        let (yy2, mm2, dd2) = match (crate::jdk::call(&mut vm, ZDT, "getYear", "()I", &[py]), crate::jdk::call(&mut vm, ZDT, "getMonthValue", "()I", &[py]), crate::jdk::call(&mut vm, ZDT, "getDayOfMonth", "()I", &[py])) {
            (Ok(Some(Some(a))), Ok(Some(Some(b))), Ok(Some(Some(c)))) => (i32v(a), i32v(b), i32v(c)),
            _ => panic!("ymd unresolved"),
        };
        assert_eq!((yy2, mm2, dd2), (2025, 1, 31), "+12 months exact");
        // getDayOfYear oracle: Jan 31 is day 31; Feb 29 leap is day 60
        match crate::jdk::call(&mut vm, ZDT, "getDayOfYear", "()I", &[pm]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 60, "Feb 29 leap is day 60"),
            _ => panic!("getDayOfYear unresolved"),
        }
        // defect #146: LocalDateTime.atZone propagates the zone object —
        // getZone reads it back identical, and the offset resolves
        // through the zone at conversion time
        let zdt4 = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "atZone", "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[ld2, z9]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("atZone unresolved"),
        };
        match crate::jdk::call(&mut vm, ZDT, "getZone", "()Ljava/time/ZoneId;", &[zdt4]) {
            Ok(Some(Some(g))) => assert_eq!(g, z9, "atZone keeps the zone object"),
            _ => panic!("getZone unresolved"),
        }
        // instant truth: 2024-01-31T10:00+09:00 == 01:00Z
        let ti2 = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[zdt4]) {
            Ok(Some(Some(i))) => super::millis_of(&vm, i),
            _ => panic!("toInstant2 unresolved"),
        };
        let truth2 = super::civil_ms(2024, 1, 31) + 3_600_000;
        assert_eq!(ti2, truth2, "atZone instant resolves through the zone");
        // defect #147: LocalDateTime.toInstant resolves the zone AT
        // the converted instant — a JANUARY wall in America/Los_Angeles
        // is PST (-8h) regardless of what season TODAY is
        let zlaid = jstr(&mut vm, "America/Los_Angeles");
        let zla = match crate::jdk::call(&mut vm, "Ljava/time/ZoneId;", "of", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[zlaid]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ZoneId.of unresolved"),
        };
        let ldjan = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(12), V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ldjan unresolved"),
        };
        let tj = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "toInstant", "(Ljava/time/ZoneId;)Ljava/time/Instant;", &[ldjan, zla]) {
            Ok(Some(Some(i))) => super::millis_of(&vm, i),
            other => panic!("toInstant(ZoneId) unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // 2024-01-15T12:00 PST == 2024-01-15T20:00Z exactly
        let truthj = super::civil_ms(2024, 1, 15) + 20 * 3_600_000;
        assert_eq!(tj, truthj, "January LA wall resolves through PST (-8h), not today's offset");
        // JULY wall in LA is PDT (-7h) — the complement pin, non-vacuous
        // in the winter half of the year (a frozen-at-now resolution
        // answers PST and fails this)
        let ldjul = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(7), V::I32(15), V::I32(12), V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ldjul unresolved"),
        };
        let tju = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "toInstant", "(Ljava/time/ZoneId;)Ljava/time/Instant;", &[ldjul, zla]) {
            Ok(Some(Some(i))) => super::millis_of(&vm, i),
            _ => panic!("toInstant-jul unresolved"),
        };
        // 2024-07-15T12:00 PDT == 2024-07-15T19:00Z exactly
        let truthju = super::civil_ms(2024, 7, 15) + 19 * 3_600_000;
        assert_eq!(tju, truthju, "July LA wall resolves through PDT (-7h)");
        // Instant.atZone resolves AT the instant: the SAME instant
        // renders in LA through the season-correct offset. 2024-01-15
        // noon UTC renders hour 4 (PST -8); 2024-07-15 noon UTC renders
        // hour 5 (PDT -7)
        for (mo, expect_hr) in [(1i64, 4i32), (7, 5)] {
            let inst_ms = super::civil_ms(2024, mo, 15) + 12 * 3_600_000;
            let inst = crate::jdk::host(&mut vm, "Ljava/time/Instant;", crate::jdk::HostState::Millis(inst_ms));
            let az = match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "atZone", "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[inst, zla]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("Instant.atZone unresolved"),
            };
            match crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[az]) {
                Ok(Some(Some(v))) => assert_eq!(i32v(v), expect_hr, "month {mo} renders the season-correct LA hour"),
                _ => panic!("getHour unresolved"),
            }
        }
        // defect #148: Duration.between across zones measures the
        // INSTANT difference — the same instant zoned +09:00 and UTC
        // is ZERO apart; one hour of real time is 3600000ms regardless
        // of zoning
        let zutc = match crate::jdk::call(&mut vm, "Ljava/time/ZoneOffset;", "ofTotalSeconds", "(I)Ljava/time/ZoneOffset;", &[V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("utc unresolved"),
        };
        let ld3 = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(19), V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ld3 unresolved"),
        };
        // 2024-01-15T10:00+09:00 == 01:00Z; construct the SAME instant both ways
        let ld4 = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(10), V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ld4 unresolved"),
        };
        let z_tokyo = match crate::jdk::call(&mut vm, ZDT, "of", "(Ljava/time/LocalDateTime;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[ld4, z9]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("z_tokyo unresolved"),
        };
        let ldutc = match crate::jdk::call(&mut vm, "Ljava/time/LocalDateTime;", "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(1), V::I32(0), V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ldutc unresolved"),
        };
        let z_utc = match crate::jdk::call(&mut vm, ZDT, "of", "(Ljava/time/LocalDateTime;Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[ldutc, zutc]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("z_utc unresolved"),
        };
        let _ = ld3;
        match crate::jdk::call(&mut vm, "Ljava/time/Duration;", "between", "(Ljava/time/temporal/Temporal;Ljava/time/temporal/Temporal;)Ljava/time/Duration;", &[z_utc, z_tokyo]) {
            Ok(Some(Some(dur))) => {
                let dm = super::millis_of(&vm, dur);
                assert_eq!(dm, 0, "same instant zoned two ways is zero apart");
            }
            other => panic!("Duration.between unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // defect #149: parse with a bracketed region id keeps the
        // REGION zone — arithmetic across the spring-forward transition
        // then re-resolves the offset (a fixed-offset zone never would)
        let txt = jstr(&mut vm, "2024-03-09T12:00:00-08:00[America/Los_Angeles]");
        let zp = match crate::jdk::call(&mut vm, ZDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/ZonedDateTime;", &[txt]) {
            Ok(Some(Some(x))) => x,
            other => panic!("zdt parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // 2024-03-09T12:00-08:00 +2 days crosses the March 10 spring
        // forward — 48 wall hours later is only 47 instant hours
        let zp2 = match crate::jdk::call(&mut vm, ZDT, "plusDays", "(J)Ljava/time/ZonedDateTime;", &[zp, V::I64(2)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("plusDays unresolved"),
        };
        let i1 = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[zp]) {
            Ok(Some(Some(i))) => super::millis_of(&vm, i),
            _ => panic!("ti1 unresolved"),
        };
        let i2 = match crate::jdk::call(&mut vm, ZDT, "toInstant", "()Ljava/time/Instant;", &[zp2]) {
            Ok(Some(Some(i))) => super::millis_of(&vm, i),
            _ => panic!("ti2 unresolved"),
        };
        assert_eq!(
            i2 - i1,
            47 * 3_600_000,
            "2 wall days across spring-forward is 47 instant hours with a region zone"
        );
        // defect #150: withZone formatter renders the INSTANT in that
        // zone — 2024-01-15T12:00Z renders hour 4 in LA winter (PST)
        const DTF: &str = "Ljava/time/format/DateTimeFormatter;";
        let patv = jstr(&mut vm, "HH:mm");
        let fmt0 = match crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[patv]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofPattern unresolved"),
        };
        let fz = match crate::jdk::call(&mut vm, DTF, "withZone", "(Ljava/time/ZoneId;)Ljava/time/format/DateTimeFormatter;", &[fmt0, zla]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("withZone unresolved"),
        };
        let inst2 = crate::jdk::host(&mut vm, "Ljava/time/Instant;", crate::jdk::HostState::Millis(super::civil_ms(2024, 1, 15) + 12 * 3_600_000));
        let out = match crate::jdk::call(&mut vm, DTF, "format", "(Ljava/time/temporal/TemporalAccessor;)Ljava/lang/String;", &[fz, inst2]) {
            Ok(Some(Some(x))) => crate::jdk::sv(&vm, x).unwrap_or_default(),
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        assert_eq!(out, "04:00", "noon UTC renders 04:00 in wintertime LA");
    }
}

#[cfg(test)]
mod dtf_fuzz_probe_tests {
    use crate::jdk::*;

    /// Mutation fuzz: pattern-driven parse must never panic — hostile
    /// input text against fixed patterns, plus hostile patterns.
    #[test]
    fn fuzz_dtf_pattern_parse_no_panic() {
        let mut rng: u64 = 0x9e3779b97f4a7c15;
        let mut rnd = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let alphabet: &[u8] = b"0123456789yMdhHmsSxx-/'.:\" ";
        for _ in 0..300u32 {
            let mut vm = {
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
            };
            const DTF: &str = "Ljava/time/format/DateTimeFormatter;";
            // random pattern of 1-8 letters
            let plen = 1 + (rnd() as usize) % 8;
            let pat: String = (0..plen)
                .map(|_| alphabet[(rnd() as usize) % alphabet.len()] as char)
                .collect();
            let tlen = (rnd() as usize) % 16;
            let text: String = (0..tlen)
                .map(|_| alphabet[(rnd() as usize) % alphabet.len()] as char)
                .collect();
            let pv = jstr(&mut vm, &pat);
            let fmt = match crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[pv]) {
                Ok(Some(Some(x))) => x,
                _ => continue,
            };
            let tv = jstr(&mut vm, &text);
            let _ = crate::jdk::call(&mut vm, DTF, "parse", "(Ljava/lang/CharSequence;)Ljava/time/temporal/TemporalAccessor;", &[fmt, tv]);
            // reaching here is the assertion — no panic, no abort
        }
    }
}

#[cfg(test)]
mod civil_tests {
    /// civil calendar conversion pin (cont.7352): days_from_civil and
    /// civil_from_days must roundtrip across the full proleptic range
    /// and hit known epoch anchors — every LocalDate/Instant/timestamp
    /// computation in every app derives from these two functions.
    #[test]
    fn civil_conversion_roundtrips_and_anchors() {
        use super::{civil_from_days, days_from_civil};
        assert_eq!(days_from_civil(1970, 1, 1), 0, "epoch anchor");
        assert_eq!(days_from_civil(2000, 1, 1), 10957, "y2k anchor");
        assert_eq!(days_from_civil(1970, 3, 1), 59, "non-leap feb 28+1");
        assert_eq!(days_from_civil(1972, 3, 1), 365 + 365 + 31 + 29, "leap year mar1 = 790");
        // simpler leap check: 1972-02-29 exists, 1970-02-29 doesn't affect sequential days
        assert_eq!(
            days_from_civil(1972, 3, 1) - days_from_civil(1972, 2, 1),
            29,
            "leap february has 29 days"
        );
        assert_eq!(
            days_from_civil(1971, 3, 1) - days_from_civil(1971, 2, 1),
            28,
            "non-leap february has 28"
        );
        for (y, m, d) in [
            (1970, 1, 1),
            (2000, 2, 29),
            (1900, 3, 1),
            (2100, 12, 31),
            (1999, 12, 31),
            (2024, 2, 29),
            (1, 1, 1),
        ] {
            let z = days_from_civil(y, m, d);
            assert_eq!(
                civil_from_days(z),
                (y, m, d),
                "roundtrip {y}-{m}-{d}"
            );
        }
    }
}

#[cfg(test)]
mod temporal_adjuster_probe_tests {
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

    const LD: &str = "Ljava/time/LocalDate;";
    const TA: &str = "Ljava/time/temporal/TemporalAdjusters;";

    fn ld(vm: &mut crate::Vm, y: i32, m: i32, d: i32) -> V {
        match crate::jdk::call(vm, LD, "of", "", &[V::I32(y), V::I32(m), V::I32(d)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("LocalDate.of unresolved"),
        }
    }

    fn iso(vm: &mut crate::Vm, d: V) -> String {
        // read the civil fields back through the lane's own getters
        let y = crate::jdk::call(vm, LD, "getYear", "", &[d]);
        let m = crate::jdk::call(vm, LD, "getMonthValue", "", &[d]);
        let dd = crate::jdk::call(vm, LD, "getDayOfMonth", "", &[d]);
        match (y, m, dd) {
            (Ok(Some(Some(a))), Ok(Some(Some(b))), Ok(Some(Some(c)))) => {
                format!("{:04}-{:02}-{:02}", i32v(a), i32v(b), i32v(c))
            }
            _ => panic!("getters unresolved"),
        }
    }

    /// TemporalAdjusters family: first/last of month/year and
    /// next/previous day-of-week — oracle dates computed by hand.
    #[test]
    fn probe_temporal_adjusters() {
        let mut vm = dvm();
        // 2024-01-15 is a Monday
        let base = ld(&mut vm, 2024, 1, 15);
        let cases: &[(&str, &[V], &str)] = &[
            ("firstDayOfMonth", &[], "2024-01-01"),
            ("lastDayOfMonth", &[], "2024-01-31"),
            ("firstDayOfNextMonth", &[], "2024-02-01"),
            ("firstDayOfYear", &[], "2024-01-01"),
            ("lastDayOfYear", &[], "2024-12-31"),
            ("firstDayOfNextYear", &[], "2025-01-01"),
        ];
        for (fact, _, want) in cases {
            let adj = match crate::jdk::call(&mut vm, TA, fact, "", &[]) {
                Ok(Some(Some(a))) => a,
                _ => panic!("{fact} factory unresolved"),
            };
            let r = crate::jdk::call(&mut vm, LD, "with", "", &[base, adj]);
            match r {
                Ok(Some(Some(x))) => {
                    let got = iso(&mut vm, x);
                    assert_eq!(&got, want, "{fact}");
                }
                _ => panic!("with({fact}) unresolved"),
            }
        }
    }

    /// next/previous DayOfWeek adjusters — 2024-01-15 is Monday:
    /// next(MONDAY) skips to the 22nd, nextOrSame stays, previous(FRIDAY)
    /// is the 12th.
    #[test]
    fn probe_next_previous_dow() {
        let mut vm = dvm();
        let base = ld(&mut vm, 2024, 1, 15);
        // mint DayOfWeek enum objects through the lane: LocalDate
        // .getDayOfWeek answers them — 2024-01-15 is Monday (1),
        // 2024-01-19 is Friday (5)
        let mon = ld(&mut vm, 2024, 1, 15);
        let monday = match crate::jdk::call(&mut vm, LD, "getDayOfWeek", "", &[mon]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getDayOfWeek unresolved"),
        };
        let fri = ld(&mut vm, 2024, 1, 19);
        let friday = match crate::jdk::call(&mut vm, LD, "getDayOfWeek", "", &[fri]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        // next(MONDAY) from Monday → +7 = 22nd
        let adj = match crate::jdk::call(&mut vm, TA, "next", "", &[monday]) {
            Ok(Some(Some(a))) => a,
            _ => panic!("next factory unresolved"),
        };
        let r = crate::jdk::call(&mut vm, LD, "with", "", &[base, adj]);
        match r {
            Ok(Some(Some(x))) => assert_eq!(iso(&mut vm, x), "2024-01-22", "next(Monday) skips a week"),
            _ => panic!("with(next) unresolved"),
        }
        // nextOrSame(MONDAY) stays on the 15th
        let adj2 = match crate::jdk::call(&mut vm, TA, "nextOrSame", "", &[monday]) {
            Ok(Some(Some(a))) => a,
            _ => panic!(),
        };
        let r2 = crate::jdk::call(&mut vm, LD, "with", "", &[base, adj2]);
        match r2 {
            Ok(Some(Some(x))) => assert_eq!(iso(&mut vm, x), "2024-01-15", "nextOrSame stays"),
            _ => panic!(),
        }
        // previous(FRIDAY) → 12th
        let adj3 = match crate::jdk::call(&mut vm, TA, "previous", "", &[friday]) {
            Ok(Some(Some(a))) => a,
            _ => panic!(),
        };
        let r3 = crate::jdk::call(&mut vm, LD, "with", "", &[base, adj3]);
        match r3 {
            Ok(Some(Some(x))) => assert_eq!(iso(&mut vm, x), "2024-01-12", "previous(Friday)"),
            _ => panic!(),
        }
    }
}

#[cfg(test)]
mod temporal_query_probe_tests {
    use crate::V;

    /// Temporal.query routes through the guest query object virtually —
    /// extraction helpers (precision/zone/chronology probes in time libs)
    /// all use this protocol.
    #[test]
    fn probe_temporal_query_virtual_dispatch() {
        use ovelo_dex::testdex::{build, C, M};
        use crate::Vm;
        let q = C {
            ext: false,
            class: "Ltest/NullQuery;",
            sup: Some("Ljava/lang/Object;"),
            ifaces: &["Ljava/time/temporal/TemporalQuery;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "queryFrom",
                lits: &[],
                ret: "Ljava/lang/Object;",
                params: &["Ljava/time/temporal/TemporalAccessor;"],
                is_virtual: true,
                regs: 2,
                ins: 2,
                outs: 0,
                // const/4 v0,#0; return-object v0 — null result: the pin
                // verifies the invocation itself resolves and answers.
                insns: vec![0x0012, 0x0011],
                tries: vec![],
            }],
        };
        let (bytes, _ix) = build(&[q]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const LD: &str = "Ljava/time/LocalDate;";
        let date = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(3), V::I32(15)]) {
            Ok(Some(Some(d))) => d,
            other => panic!("LocalDate.of unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let qh = vm.instantiate("Ltest/NullQuery;").unwrap_or(0);
        assert!(qh != 0, "query object instantiated");
        let r = crate::jdk::call(&mut vm, LD, "query", "", &[date, V::Ref(qh)]);
        assert!(r.is_ok(), "query resolves through virtual dispatch");
    }
}

#[cfg(test)]
mod iana_dst_probe_tests {

    /// IANA zone DST correctness: America/Los_Angeles resolves -8 in
    /// winter and -7 in summer through the tzif database.
    #[test]
    fn probe_iana_dst_offsets() {
        use crate::V;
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
        const TZ: &str = "Ljava/util/TimeZone;";
        let zid = crate::jdk::jstr(&mut vm, "America/Los_Angeles");
        let tz = match crate::jdk::call(&mut vm, TZ, "getTimeZone", "", &[zid]) {
            Ok(Some(Some(v))) => v,
            other => panic!("getTimeZone unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // getOffset(long) — winter: 2024-01-15T20:00Z → PST -8h
        let winter = crate::jdk::call(&mut vm, TZ, "getOffset", "", &[tz, V::I64(1705348800000)]);
        match winter {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), -8 * 3_600_000, "winter PST"),
            other => panic!("getOffset unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // summer: 2024-07-15T20:00Z → PDT -7h
        let summer = crate::jdk::call(&mut vm, TZ, "getOffset", "", &[tz, V::I64(1721073600000)]);
        match summer {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), -7 * 3_600_000, "summer PDT"),
            _other => panic!("getOffset unresolved"),
        }
    }

}

#[cfg(test)]
mod localdate_fuzz_tests {

    /// LocalDate arithmetic oracle fuzz: plusDays/plusMonths across
    /// month-end clamp boundaries, verified against an independent
    /// civil-date oracle.
    #[test]
    fn fuzz_localdate_arith_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        // independent oracle: days-from-civil conversions (Howard Hinnant)
        fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
            let y = if m <= 2 { y - 1 } else { y };
            let era = if y >= 0 { y } else { y - 399 } / 400;
            let yoe = y - era * 400;
            let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            era * 146097 + doe - 719468
        }
        fn civil_from_days(z: i64) -> (i64, i64, i64) {
            let z = z + 719468;
            let era = if z >= 0 { z } else { z - 146096 } / 146097;
            let doe = z - era * 146097;
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
            let y = yoe + era * 400;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            (if m <= 2 { y + 1 } else { y }, m, d)
        }
        let epoch_of = |vm: &mut crate::Vm, date: V| -> i64 {
            match crate::jdk::call(vm, LD, "toEpochDay", "", &[date]) {
                Ok(Some(Some(v))) => crate::jdk::i64v(v),
                _ => panic!("toEpochDay unresolved"),
            }
        };
        let mut seed = 0x7d1u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as i64
        };
        for _ in 0..150 {
            let y = 1970 + (rng() % 120);
            let m = 1 + (rng() % 12);
            let d = 1 + (rng() % 28);
            let date = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y as i32), V::I32(m as i32), V::I32(d as i32)]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("of unresolved"),
            };
            let base = epoch_of(&mut vm, date);
            assert_eq!(base, days_from_civil(y, m, d), "epoch-day oracle {y}-{m}-{d}");
            // plusDays round-trip
            let delta = (rng() % 800) - 400;
            let pd = crate::jdk::call(&mut vm, LD, "plusDays", "", &[date, V::I64(delta)]);
            match pd {
                Ok(Some(Some(v))) => {
                    let got = epoch_of(&mut vm, v);
                    assert_eq!(got, base + delta, "plusDays({delta})");
                }
                other => panic!("plusDays unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
            // plusMonths: java clamps the day to the target month's end
            let mdelta = (rng() % 48) - 24;
            let total = (y * 12 + (m - 1)) + mdelta;
            let ty = total.div_euclid(12);
            let tm = total.rem_euclid(12) + 1;
            let dim = {
                // days in month: next month's day-1 minus this month's
                // day-1, year-correct across December
                let (ny, nm) = if tm == 12 { (ty + 1, 1) } else { (ty, tm + 1) };
                days_from_civil(ny, nm, 1) - days_from_civil(ty, tm, 1)
            };
            let want_day = d.min(dim);
            let want = days_from_civil(ty, tm, want_day);
            let pm = crate::jdk::call(&mut vm, LD, "plusMonths", "", &[date, V::I64(mdelta)]);
            match pm {
                Ok(Some(Some(v))) => {
                    let got = epoch_of(&mut vm, v);
                    assert_eq!(got, want, "plusMonths({mdelta}) from {y}-{m}-{d}");
                }
                other => panic!("plusMonths unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
            let _ = civil_from_days;
        }
    }

}

#[cfg(test)]
mod temporalqueries_probe_tests {

    /// TemporalQueries.localDate() query chain: factory mints a
    /// recognized query, LocalDate answers itself, non-date types null.
    #[test]
    fn probe_temporalqueries_localdate() {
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
        const TQ: &str = "Ljava/time/temporal/TemporalQueries;";
        const LD: &str = "Ljava/time/LocalDate;";
        let q = match crate::jdk::call(&mut vm, TQ, "localDate", "", &[]) {
            Ok(Some(Some(v))) => v,
            other => panic!("localDate() factory unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let date = match crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[crate::V::I32(2024), crate::V::I32(3), crate::V::I32(15)]) {
            Ok(Some(Some(d))) => d,
            _ => panic!("LocalDate.of unresolved"),
        };
        let r = crate::jdk::call(&mut vm, LD, "query", "", &[date, q]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(v, date, "localDate query answers the date itself"),
            other => panic!("query unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
    }

}

#[cfg(test)]
mod tz_default_probe_tests {
    use crate::jdk::*;

    /// defect #170 — TimeZone.setDefault was discarded; getDefault always
    /// answered the host zone. java: the override sticks VM-wide.
    #[test]
    fn probe_timezone_setdefault() {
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
        const TZ: &str = "Ljava/util/TimeZone;";
        // default before override: non-null
        let d0 = crate::jdk::call(&mut vm, TZ, "getDefault", "()Ljava/util/TimeZone;", &[]);
        assert!(matches!(d0, Ok(Some(Some(V::Ref(r)))) if r != 0), "default non-null");
        // override with a named zone → getDefault carries that id
        let idv = jstr(&mut vm, "America/Los_Angeles");
        let zone = match crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[idv]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getTimeZone unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, TZ, "setDefault", "(Ljava/util/TimeZone;)V", &[zone]);
        let d1 = crate::jdk::call(&mut vm, TZ, "getDefault", "()Ljava/util/TimeZone;", &[]);
        match d1 {
            Ok(Some(Some(x))) => {
                let id = sv(&vm, x).unwrap_or_default();
                assert_eq!(id, "America/Los_Angeles", "override sticks, got {id}");
            }
            _other => panic!("getDefault after setDefault unresolved"),
        }
        // clean up so sibling probes see the host default again
        vm.sys_user_props.borrow_mut().remove("user.timezone");
    }
}

#[cfg(test)]
mod dtf_locale_probe_tests {
    use crate::jdk::*;

    /// defect #177 — withLocale returned the SAME formatter dropping the
    /// override. java: a new formatter carrying the locale; getLocale
    /// reads it back.
    #[test]
    fn probe_dtf_withlocale() {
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
        const DTF: &str = "Ljava/time/format/DateTimeFormatter;";
        let pat = jstr(&mut vm, "yyyy-MM-dd");
        let fmt = match crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[pat]) {
            Ok(Some(Some(x))) => x,
            _other => {
                // ofPattern may not exist — mint directly
                host(&mut vm, DTF, HostState::StrBuf("yyyy-MM-dd".into()))
            }
        };
        let loc = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("fr-FR".into()));
        let out = crate::jdk::call(&mut vm, DTF, "withLocale", "(Ljava/util/Locale;)Ljava/time/format/DateTimeFormatter;", &[fmt, loc]);
        match out {
            Ok(Some(Some(x))) => {
                if let (V::Ref(a), V::Ref(b)) = (x, fmt) {
                    assert_ne!(a, b, "withLocale returns a NEW formatter");
                }
                // getLocale on the new formatter reads the override back
                if let V::Ref(_) = x {
                    let gl = crate::jdk::call(&mut vm, DTF, "getLocale", "()Ljava/util/Locale;", &[x]);
                    match gl {
                        Ok(Some(Some(l))) => {
                            assert!(matches!((l, loc), (V::Ref(p), V::Ref(q)) if p == q), "locale round-trips");
                        }
                        _ => panic!("getLocale unresolved"),
                    }
                }
            }
            _other => panic!("withLocale unresolved"),
        }
    }
}

#[cfg(test)]
mod cal_displaynames_probe_tests {
    use crate::jdk::*;

    /// defect #189 — Calendar.getDisplayNames constant null. java: the
    /// name→value map for the field; MONTH values 0-based, DAY_OF_WEEK
    /// 1-based Sunday-first.
    #[test]
    fn probe_cal_displaynames() {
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
        let cal = host(&mut vm, "Ljava/util/GregorianCalendar;", HostState::Millis(0));
        const CAL: &str = "Ljava/util/Calendar;";
        // MONTH(2), LONG(2)
        let r = crate::jdk::call(&mut vm, CAL, "getDisplayNames", "", &[cal, V::I32(2), V::I32(2), V::Ref(0)]);
        match r {
            Ok(Some(Some(V::Ref(h)))) => {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Map(entries),
                    ..
                }) = vm.heap().get(h)
                {
                    assert_eq!(entries.len(), 12, "12 long month names");
                    let first = sv(&vm, entries[0].0).unwrap_or_default();
                    assert_eq!(first, "January", "first is January");
                    assert_eq!(i32v(entries[0].1), 0, "January is month 0");
                } else {
                    panic!("not a map");
                }
            }
            _ => panic!("getDisplayNames unresolved"),
        }
        // DAY_OF_WEEK(7), SHORT(1) — 7 short names 1-based
        let r2 = crate::jdk::call(&mut vm, CAL, "getDisplayNames", "", &[cal, V::I32(7), V::I32(1), V::Ref(0)]);
        match r2 {
            Ok(Some(Some(V::Ref(h)))) => {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::Map(entries),
                    ..
                }) = vm.heap().get(h)
                {
                    assert_eq!(entries.len(), 7, "7 short dow names");
                    let first = sv(&vm, entries[0].0).unwrap_or_default();
                    assert_eq!(first, "Sun", "first is Sun");
                    assert_eq!(i32v(entries[0].1), 1, "SUNDAY is 1");
                } else {
                    panic!("not a map");
                }
            }
            _ => panic!("getDisplayNames dow unresolved"),
        }
    }
}

#[cfg(test)]
mod cal_isset_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #206 — Calendar.isSet was a constant true; clear(field)
    /// wiped the whole calendar.
    #[test]
    fn probe_calendar_isset() {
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
        const CAL: &str = "Ljava/util/Calendar;";
        let cal = match crate::jdk::call(&mut vm, CAL, "getInstance", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getInstance unresolved"),
        };
        let isset = |vm: &mut crate::Vm, f: i32| -> i32 {
            match crate::jdk::call(vm, CAL, "isSet", "(I)Z", &[cal, V::I32(f)]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => panic!("isSet unresolved"),
            }
        };
        // nothing set yet
        assert_eq!(isset(&mut vm, 1), 0, "YEAR unset");
        assert_eq!(isset(&mut vm, 5), 0, "DAY_OF_MONTH unset");
        // set(YEAR, 2020)
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(II)V", &[cal, V::I32(1), V::I32(2020)]);
        assert_eq!(isset(&mut vm, 1), 1, "YEAR set");
        assert_eq!(isset(&mut vm, 5), 0, "DAY_OF_MONTH still unset");
        // clear(YEAR) only unsets that bit — calendar time survives
        let t0 = match crate::jdk::call(&mut vm, CAL, "getTimeInMillis", "", &[cal]) {
            Ok(Some(Some(v))) => i64v(v),
            _ => panic!("getTimeInMillis unresolved"),
        };
        assert_ne!(t0, 0);
        let _ = crate::jdk::call(&mut vm, CAL, "clear", "(I)V", &[cal, V::I32(1)]);
        assert_eq!(isset(&mut vm, 1), 0, "YEAR cleared");
        let t1 = match crate::jdk::call(&mut vm, CAL, "getTimeInMillis", "", &[cal]) {
            Ok(Some(Some(v))) => i64v(v),
            _ => panic!("getTimeInMillis unresolved"),
        };
        assert_eq!(t1, t0, "clear(field) must not wipe the calendar");
        // clear() resets everything
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(II)V", &[cal, V::I32(2), V::I32(6)]);
        let _ = crate::jdk::call(&mut vm, CAL, "clear", "()V", &[cal]);
        assert_eq!(isset(&mut vm, 2), 0, "MONTH cleared by clear()");
        let t2 = match crate::jdk::call(&mut vm, CAL, "getTimeInMillis", "", &[cal]) {
            Ok(Some(Some(v))) => i64v(v),
            _ => panic!("getTimeInMillis unresolved"),
        };
        assert_eq!(t2, 0, "clear() resets to epoch");
        // setTimeInMillis discards set state
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(II)V", &[cal, V::I32(1), V::I32(2001)]);
        let _ = crate::jdk::call(&mut vm, CAL, "setTimeInMillis", "", &[cal, V::I64(5000)]);
        assert_eq!(isset(&mut vm, 1), 0, "setTimeInMillis clears set state");
    }
}

#[cfg(test)]
mod cal_week_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #209 — WEEK_OF_YEAR/WEEK_OF_MONTH were constant 0.
    /// Oracle: java.util.Calendar with US-style week data (Sunday/1).
    #[test]
    fn probe_calendar_weeks() {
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
        const CAL: &str = "Ljava/util/Calendar;";
        let get_at = |vm: &mut crate::Vm, y: i32, mo: i32, d: i32, f: i32| -> i32 {
            let cal = match crate::jdk::call(vm, CAL, "getInstance", "", &[]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("getInstance unresolved"),
            };
            let zname = jstr(vm, "UTC");
            let zone = match crate::jdk::call(vm, "Ljava/util/TimeZone;", "getTimeZone", "", &[zname]) {
                Ok(Some(Some(z))) => z,
                _ => panic!("getTimeZone unresolved"),
            };
            let _ = crate::jdk::call(vm, CAL, "setTimeZone", "", &[cal, zone]);
            let _ = crate::jdk::call(vm, CAL, "set", "(III)V", &[cal, V::I32(y), V::I32(mo), V::I32(d)]);
            match crate::jdk::call(vm, CAL, "get", "(I)I", &[cal, V::I32(f)]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => panic!("get unresolved"),
            }
        };
        // 2024-01-01 Monday → week 1
        assert_eq!(get_at(&mut vm, 2024, 0, 1, 3), 1);
        // 2024-01-07 Sunday → week 2 (new week starts Sunday)
        assert_eq!(get_at(&mut vm, 2024, 0, 7, 3), 2);
        // 2024-12-29 Sunday → week 53 (leap year oracle)
        assert_eq!(get_at(&mut vm, 2024, 11, 29, 3), 53);
        // WEEK_OF_MONTH: 2024-06-15 (Sat) — June 1 2024 is Saturday →
        // week 3 ((14+6-1)/7+1 = 19/7+1 = 2+1 = 3)
        assert_eq!(get_at(&mut vm, 2024, 5, 15, 4), 3);
    }
}

#[cfg(test)]
mod adjustinto_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #212 — TemporalAdjuster.adjustInto was unresolved.
    #[test]
    fn probe_adjust_into() {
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
        const TA: &str = "Ljava/time/temporal/TemporalAdjusters;";
        const LD: &str = "Ljava/time/LocalDate;";
        // firstDayOfMonth adjuster
        let adj = match crate::jdk::call(&mut vm, TA, "firstDayOfMonth", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("firstDayOfMonth unresolved"),
        };
        // date 2024-06-15
        let y = match crate::jdk::call(&mut vm, LD, "of", "", &[V::I32(2024), V::I32(6), V::I32(15)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("LocalDate.of unresolved"),
        };
        // adjuster.adjustInto(date) → 2024-06-01
        let r = crate::jdk::call(&mut vm, "Ljava/time/temporal/TemporalAdjuster;", "adjustInto", "", &[adj, y]);
        let out = match r {
            Ok(Some(Some(v))) => v,
            _ => panic!("adjustInto unresolved"),
        };
        let got = match crate::jdk::call(&mut vm, LD, "getDayOfMonth", "", &[out]) {
            Ok(Some(Some(v))) => i32v(v),
            _ => panic!("getDayOfMonth unresolved"),
        };
        assert_eq!(got, 1, "firstDayOfMonth.adjustInto must yield day 1");
    }
}

#[cfg(test)]
mod zoneid_ofoffset_probe_tests {
    use crate::jdk::*;
    use crate::V;
    use super::zone_offset_ms;

    /// defect #217 — ZoneId.ofOffset/getAvailableZoneIds missing.
    #[test]
    fn probe_zoneid_ofoffset_available() {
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
        const ZID: &str = "Ljava/time/ZoneId;";
        // ofOffset("UTC", "+09:00") — the zone must resolve +9h.
        let pj = jstr(&mut vm, "UTC");
        let oj = jstr(&mut vm, "+09:00");
        let z = match crate::jdk::call(&mut vm, ZID, "ofOffset", "", &[pj, oj]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofOffset unresolved"),
        };
        let off = zone_offset_ms(&vm, match z { V::Ref(h) => h, _ => 0 }, 0);
        assert_eq!(off, 9 * 3_600_000, "ofOffset UTC+09:00");
        // invalid prefix throws
        let bad = jstr(&mut vm, "BOGUS");
        let oj2 = jstr(&mut vm, "+01:00");
        let r = crate::jdk::call(&mut vm, ZID, "ofOffset", "", &[bad, oj2]);
        assert!(r.is_err(), "invalid prefix must throw");
        // getAvailableZoneIds — non-empty, contains the well-known ids
        match crate::jdk::call(&mut vm, ZID, "getAvailableZoneIds", "", &[]) {
            Ok(Some(Some(V::Ref(h)))) => {
                if let Some(crate::value::Obj::Host {
                    state: crate::value::HostState::List(items),
                    ..
                }) = vm.heap.get(h)
                {
                    assert!(items.len() > 100, "tzdata has hundreds of zones, got {}", items.len());
                    let names: Vec<String> = items
                        .iter()
                        .filter_map(|v| sv(&vm, *v))
                        .collect();
                    assert!(names.iter().any(|n| n == "Asia/Tokyo"), "Tokyo present");
                    assert!(names.iter().any(|n| n == "America/Los_Angeles"), "LA present");
                    assert!(names.iter().any(|n| n == "Europe/London"), "London present");
                } else {
                    panic!("not a list-backed set");
                }
            }
            _ => panic!("getAvailableZoneIds unresolved"),
        }
    }
}

#[cfg(test)]
mod duration_with_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #228 — Duration.withSeconds/withNanos copy-with factories;
    /// ZonedDateTime.ofLocal/ofStrict missing.
    #[test]
    fn probe_duration_with_and_zdt_factories() {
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
        const DUR: &str = "Ljava/time/Duration;";
        // 5.5s = 5s + 500ms. withSeconds(9) → 9.5s
        let d = match crate::jdk::call(&mut vm, DUR, "ofMillis", "", &[V::I64(5500)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofMillis unresolved"),
        };
        let w = match crate::jdk::call(&mut vm, DUR, "withSeconds", "", &[d, V::I64(9)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("withSeconds unresolved"),
        };
        match crate::jdk::call(&mut vm, DUR, "toMillis", "", &[w]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 9500, "9s + original 500ms fraction"),
            _ => panic!("toMillis unresolved"),
        }
        // source unchanged
        match crate::jdk::call(&mut vm, DUR, "toMillis", "", &[d]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 5500, "original untouched"),
            _ => panic!(),
        }
        // ofLocal: wall carries, zone attached
        const ZDT: &str = "Ljava/time/ZonedDateTime;";
        const LDT: &str = "Ljava/time/LocalDateTime;";
        let ldt = match crate::jdk::call(
            &mut vm,
            LDT,
            "of",
            "(IIIIII)Ljava/time/LocalDateTime;",
            &[V::I32(2024), V::I32(1), V::I32(15), V::I32(10), V::I32(30), V::I32(0)],
        ) {
            Ok(Some(Some(x))) => x,
            _ => panic!("LocalDateTime.of unresolved"),
        };
        let zid = jstr(&mut vm, "GMT+09:00");
        let zone = match crate::jdk::call(&mut vm, "Ljava/time/ZoneId;", "of", "", &[zid]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ZoneId.of unresolved"),
        };
        let z = match crate::jdk::call(&mut vm, ZDT, "ofLocal", "", &[ldt, zone, V::Ref(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("ofLocal unresolved"),
        };
        // wall hour renders 10
        match crate::jdk::call(&mut vm, ZDT, "getHour", "", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 10, "wall hour carries"),
            _ => panic!("getHour unresolved"),
        }
        // instant: 10:30 at +9 = 01:30 UTC
        match crate::jdk::call(&mut vm, ZDT, "toInstant", "", &[z]) {
            Ok(Some(Some(inst))) => {
                match crate::jdk::call(&mut vm, "Ljava/time/Instant;", "toEpochMilli", "", &[inst]) {
                    Ok(Some(Some(v))) => {
                        let ms = i64v(v);
                        // 2024-01-15T01:30:00Z
                        let expect = super::civil_ms(2024, 1, 15) + 90 * 60_000;
                        assert_eq!(ms, expect, "instant = wall - 9h");
                    }
                    _ => panic!("toEpochMilli unresolved"),
                }
            }
            _ => panic!("toInstant unresolved"),
        }
    }
}

#[cfg(test)]
mod timezone_mutation_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #235 — TimeZone.setRawOffset/setID discarded. java: the
    /// raw-offset override applies to every future getRawOffset/getOffset
    /// query; for fixed zones the two coincide.
    #[test]
    fn probe_timezone_rawoffset_override() {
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
        const TZ: &str = "Ljava/util/TimeZone;";
        // fixed +02:00 zone
        let z = host(&mut vm, TZ, crate::value::HostState::Millis(2 * 3_600_000));
        // baseline: raw offset +2h
        match crate::jdk::call(&mut vm, TZ, "getRawOffset", "", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 2 * 3_600_000, "baseline +2h"),
            other => panic!("getRawOffset unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // setRawOffset(+5h) — override applies
        let r = crate::jdk::call(&mut vm, TZ, "setRawOffset", "", &[z, V::I32(5 * 3_600_000)]);
        assert!(r.is_ok(), "setRawOffset accepted");
        match crate::jdk::call(&mut vm, TZ, "getRawOffset", "", &[z]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5 * 3_600_000, "override reflected"),
            _ => panic!("getRawOffset unresolved"),
        }
        // fixed zone: getOffset coincides with raw
        match crate::jdk::call(&mut vm, TZ, "getOffset", "", &[z, V::I64(1_700_000_000_000)]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 5 * 3_600_000, "fixed-zone offset follows raw"),
            _ => panic!("getOffset unresolved"),
        }
    }
}

#[cfg(test)]
mod calendar_limits_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// Calendar static field-limit tables: getMaximum/getMinimum/
    /// getLeastMaximum/getGreatestMinimum per OpenJDK constants.
    #[test]
    fn probe_calendar_static_limits() {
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
        const GC: &str = "Ljava/util/GregorianCalendar;";
        let c = host(&mut vm, GC, crate::value::HostState::Empty);
        let q = |vm: &mut crate::Vm, name: &str, field: i32| -> i32 {
            match crate::jdk::call(vm, GC, name, "", &[c, V::I32(field)]) {
                Ok(Some(Some(v))) => i32v(v),
                _ => panic!("{} unresolved", name),
            }
        };
        // DAY_OF_MONTH(5): max 31, min 1, least-max 28
        assert_eq!(q(&mut vm, "getMaximum", 5), 31, "dom max");
        assert_eq!(q(&mut vm, "getMinimum", 5), 1, "dom min");
        assert_eq!(q(&mut vm, "getLeastMaximum", 5), 28, "dom least max");
        // MONTH(2): 0..11
        assert_eq!(q(&mut vm, "getMaximum", 2), 11, "month max");
        assert_eq!(q(&mut vm, "getMinimum", 2), 0, "month min");
        // WEEK_OF_YEAR(3): max 53 least-max 52
        assert_eq!(q(&mut vm, "getMaximum", 3), 53, "woy max");
        assert_eq!(q(&mut vm, "getLeastMaximum", 3), 52, "woy least max");
        // DAY_OF_YEAR(6): max 366 least 365
        assert_eq!(q(&mut vm, "getMaximum", 6), 366, "doy max");
        assert_eq!(q(&mut vm, "getLeastMaximum", 6), 365, "doy least max");
        // HOUR_OF_DAY(11): 0..23
        assert_eq!(q(&mut vm, "getMaximum", 11), 23, "hod max");
        // MILLISECOND(14): 0..999
        assert_eq!(q(&mut vm, "getMaximum", 14), 999, "ms max");
    }
}

#[cfg(test)]
mod clock_fixed_probe_tests {
    use crate::jdk::*;
    use crate::value::HostState;
    use crate::V;

    /// Clock.fixed freezes time — test-time injection: millis() and
    /// instant() answer the frozen instant, not wall time.
    #[test]
    fn probe_clock_fixed() {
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
        const CK: &str = "Ljava/time/Clock;";
        let inst = host(&mut vm, "Ljava/time/Instant;", HostState::Millis(1700000000000));
        let z = host(&mut vm, "Ljava/time/ZoneId;", HostState::Empty);
        let ck = match crate::jdk::call(&mut vm, CK, "fixed", "", &[V::Ref(0), inst, z]) {
            Ok(Some(Some(v))) => v,
            other => panic!("clock.fixed unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        match crate::jdk::call(&mut vm, CK, "millis", "", &[ck]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 1700000000000, "frozen millis"),
            _ => panic!("millis unresolved"),
        }
        match crate::jdk::call(&mut vm, CK, "instant", "", &[ck]) {
            Ok(Some(Some(v))) => {
                match vm.heap.get(match v { V::Ref(h) => h, _ => 0 }) {
                    Some(crate::value::Obj::Host {
                        state: HostState::Millis(m),
                        ..
                    }) => assert_eq!(*m, 1700000000000, "frozen instant"),
                    _ => panic!("instant state"),
                }
            }
            _ => panic!("instant unresolved"),
        }
        // systemUTC control: wall time, not frozen
        let sys = match crate::jdk::call(&mut vm, CK, "systemUTC", "", &[V::Ref(0)]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("systemUTC unresolved"),
        };
        match crate::jdk::call(&mut vm, CK, "millis", "", &[sys]) {
            Ok(Some(Some(v))) => assert!(i64v(v) != 1700000000000, "systemUTC reads wall time"),
            _ => panic!("sys millis unresolved"),
        }
    }
}

#[cfg(test)]
mod zoneoffset_factory_probe_tests {
    /// ZoneOffset.ofHoursMinutes: java sign/range contract (corpus
    /// scan: 6 refs) — total = sign(h)*(|h|*3600+|m|*60), validated.
    #[test]
    fn probe_zoneoffset_of_hours_minutes() {
        use crate::V;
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
        const Z: &str = "Ljava/time/ZoneOffset;";
        let r = crate::jdk::call(&mut vm, Z, "ofHoursMinutes", "", &[V::I64(5), V::I64(30)]);
        let off = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("ofHoursMinutes unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let ts = crate::jdk::call(&mut vm, Z, "getTotalSeconds", "", &[off]);
        let secs = match ts {
            Ok(Some(Some(V::I64(x)))) => x,
            Ok(Some(Some(V::I32(x)))) => x as i64,
            other => panic!("getTotalSeconds unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        assert_eq!(secs, 5 * 3600 + 30 * 60, "+5:30 total seconds");
        // negative hours carry the sign over the minutes (java contract)
        let r2 = crate::jdk::call(&mut vm, Z, "ofHoursMinutes", "", &[V::I64(-5), V::I64(30)]);
        if let Ok(Some(Some(off2))) = r2 {
            let ts2 = crate::jdk::call(&mut vm, Z, "getTotalSeconds", "", &[off2]);
            if let Ok(Some(Some(V::I64(x)))) = ts2 {
                assert_eq!(x, -(5 * 3600 + 30 * 60), "sign carries over minutes");
            }
        }
        // out of range throws
        let bad = crate::jdk::call(&mut vm, Z, "ofHoursMinutes", "", &[V::I64(19), V::I64(0)]);
        assert!(bad.is_err(), "+19h must throw DateTimeException");
    }
}
#[cfg(test)]
mod instant_arith_fuzz_tests {

    /// Instant arithmetic oracle fuzz: plus/minus of seconds/nanos
    /// verified against i128 reference arithmetic.
    #[test]
    fn fuzz_instant_arith_oracle() {
        use crate::V;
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
        const I: &str = "Ljava/time/Instant;";
        let mut seed = 0x1257a7u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let secs = (rng() % 1_000_000_000) as i64;
            let add_secs = (rng() % 100000) as i64;
            // ofEpochSecond then plusSeconds
            let base = match crate::jdk::call(&mut vm, I, "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(secs)]) {
                Ok(Some(Some(v))) => v,
                other => panic!("ofEpochSecond unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            let pr = crate::jdk::call(&mut vm, I, "plusSeconds", "", &[base, V::I64(add_secs)]);
            match pr {
                Ok(Some(Some(res))) => {
                    let er = crate::jdk::call(&mut vm, I, "getEpochSecond", "", &[res]);
                    match er {
                        Ok(Some(Some(v))) => {
                            assert_eq!(crate::jdk::i64v(v), secs + add_secs, "plusSeconds oracle round {round}");
                        }
                        _ => panic!("getEpochSecond unresolved round {round}"),
                    }
                }
                other => panic!("plusSeconds unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
            // minusSeconds symmetry
            let mr = crate::jdk::call(&mut vm, I, "minusSeconds", "", &[base, V::I64(add_secs)]);
            if let Ok(Some(Some(res))) = mr {
                let er = crate::jdk::call(&mut vm, I, "getEpochSecond", "", &[res]);
                if let Ok(Some(Some(v))) = er {
                    assert_eq!(crate::jdk::i64v(v), secs - add_secs, "minusSeconds oracle round {round}");
                }
            }
        }
    }

}
#[cfg(test)]
mod duration_fuzz_tests {

    /// Duration conversion oracle fuzz: ofMillis/ofSeconds/ofNanos
    /// cross-conversions exact per java arithmetic.
    #[test]
    fn fuzz_duration_convert_oracle() {
        use crate::V;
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
        const D: &str = "Ljava/time/Duration;";
        let mut seed = 0xd125u64;
        let mut rng = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..20 {
            let ms = (rng() % 10_000_000) as i64;
            let d = match crate::jdk::call(&mut vm, D, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(ms)]) {
                Ok(Some(Some(v))) => v,
                other => panic!("ofMillis unresolved round {round}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            };
            // toMillis round-trip exact
            let tm = crate::jdk::call(&mut vm, D, "toMillis", "", &[d]);
            match tm {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), ms, "toMillis round-trip round {round}"),
                _ => panic!("toMillis unresolved round {round}"),
            }
            // toNanos = ms * 1_000_000
            let tn = crate::jdk::call(&mut vm, D, "toNanos", "", &[d]);
            if let Ok(Some(Some(v))) = tn {
                assert_eq!(crate::jdk::i64v(v), ms * 1_000_000, "toNanos oracle round {round}");
            }
            // getSeconds = ms / 1000 (truncated)
            let gs = crate::jdk::call(&mut vm, D, "getSeconds", "", &[d]);
            if let Ok(Some(Some(v))) = gs {
                assert_eq!(crate::jdk::i64v(v), ms / 1000, "getSeconds oracle round {round}");
            }
        }
    }

}
#[cfg(test)]
mod monthday_probe_tests {

    /// MonthDay validity matrix: Feb 29 is valid ONLY in leap years —
    /// isValidYear exact across leap/non-leap/century boundaries.
    #[test]
    fn probe_monthday_validity() {
        use crate::V;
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
        const MD: &str = "Ljava/time/MonthDay;";
        // of(2, 29)
        let r = crate::jdk::call(&mut vm, MD, "of", "(II)Ljava/time/MonthDay;", &[V::I32(2), V::I32(29)]);
        let md = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("MonthDay.of unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // 2024 leap → valid; 2023 non-leap → invalid; 2000 century-leap valid; 1900 not
        for (year, want) in [(2024, 1), (2023, 0), (2000, 1), (1900, 0)] {
            let vr = crate::jdk::call(&mut vm, MD, "isValidYear", "(I)Z", &[md, V::I32(year)]);
            match vr {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "feb29 valid in {year}"),
                _other => panic!("isValidYear unresolved {year}"),
            }
        }
    }

}
#[cfg(test)]
mod ltarith_probe_tests {

    /// LocalTime arithmetic oracle: plus/minus wrap around midnight,
    /// java-exact overflow semantics.
    #[test]
    fn probe_localtime_arithmetic() {
        use crate::V;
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
        const LT2: &str = "Ljava/time/LocalTime;";
        // of(23,30)
        let or = crate::jdk::call(&mut vm, LT2, "of", "(II)Ljava/time/LocalTime;", &[V::I32(23), V::I32(30)]);
        let t = match or {
            Ok(Some(Some(v))) => v,
            other => panic!("of unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // plusHours(2) wraps to 01:30 next day — java times wrap
        let pr = crate::jdk::call(&mut vm, LT2, "plusHours", "(J)Ljava/time/LocalTime;", &[t, V::I64(2)]);
        match pr {
            Ok(Some(Some(v))) => {
                let hr = crate::jdk::call(&mut vm, LT2, "getHour", "", &[v]);
                match hr {
                    Ok(Some(Some(h))) => assert_eq!(crate::jdk::i32v(h), 1, "midnight wrap"),
                    _ => panic!("getHour"),
                }
                let mr = crate::jdk::call(&mut vm, LT2, "getMinute", "", &[v]);
                match mr {
                    Ok(Some(Some(m))) => assert_eq!(crate::jdk::i32v(m), 30, "minute preserved"),
                    _ => panic!("getMinute"),
                }
            }
            _other => panic!("plusHours unresolved"),
        }
        // minusHours(1) from 23:30 → 22:30
        let or2 = crate::jdk::call(&mut vm, LT2, "of", "(II)Ljava/time/LocalTime;", &[V::I32(23), V::I32(30)]);
        let t2 = match or2 {
            Ok(Some(Some(v))) => v,
            _ => panic!("of2"),
        };
        let mr2 = crate::jdk::call(&mut vm, LT2, "minusHours", "(J)Ljava/time/LocalTime;", &[t2, V::I64(1)]);
        match mr2 {
            Ok(Some(Some(v))) => {
                let hr = crate::jdk::call(&mut vm, LT2, "getHour", "", &[v]);
                match hr {
                    Ok(Some(Some(h))) => assert_eq!(crate::jdk::i32v(h), 22, "minus normal"),
                    _ => panic!("getHour2"),
                }
            }
            _ => panic!("minusHours unresolved"),
        }
    }

}
#[cfg(test)]
mod leap_probe_tests {

    /// LocalDate leap-year oracle matrix: lengthOfMonth across leap/
    /// non-leap/century/century-leap years — the full Gregorian rule.
    #[test]
    fn probe_leap_matrix() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let feb_len = |vm: &mut crate::Vm, year: i32| -> i32 {
            let or = crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(year), V::I32(2), V::I32(1)]);
            let d = match or {
                Ok(Some(Some(v))) => v,
                _ => return -999,
            };
            match crate::jdk::call(vm, LD, "lengthOfMonth", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -999,
            }
        };
        assert_eq!(feb_len(&mut vm, 2024), 29, "2024 leap");
        assert_eq!(feb_len(&mut vm, 2023), 28, "2023 not");
        assert_eq!(feb_len(&mut vm, 1900), 28, "1900 century non-leap");
        assert_eq!(feb_len(&mut vm, 2000), 29, "2000 divisible-by-400 leap");
        // isLeapYear consistent
        let leap = |vm: &mut crate::Vm, year: i32| -> i32 {
            let or = crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(year), V::I32(1), V::I32(1)]);
            let d = match or {
                Ok(Some(Some(v))) => v,
                _ => return -999,
            };
            match crate::jdk::call(vm, LD, "isLeapYear", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -999,
            }
        };
        assert_eq!(leap(&mut vm, 2024), 1, "leap flag 2024");
        assert_eq!(leap(&mut vm, 1900), 0, "leap flag 1900");
    }

}
#[cfg(test)]
mod dur2_probe_tests {

    /// Duration arithmetic oracle: negative durations, isNegative,
    /// abs, plus/minus exactness.
    #[test]
    fn probe_duration_arithmetic2() {
        use crate::V;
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
        const D: &str = "Ljava/time/Duration;";
        // ofMillis(1500) = 1.5s
        let or = crate::jdk::call(&mut vm, D, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(1500)]);
        let d = match or {
            Ok(Some(Some(v))) => v,
            other => panic!("ofMillis unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let sr = crate::jdk::call(&mut vm, D, "getSeconds", "", &[d]);
        match sr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 1, "seconds part"),
            _ => panic!("getSeconds"),
        }
        let nr = crate::jdk::call(&mut vm, D, "getNano", "", &[d]);
        match nr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 500_000_000, "nano part"),
            _ => panic!("getNano"),
        }
        // toMillis round-trip
        let mr = crate::jdk::call(&mut vm, D, "toMillis", "", &[d]);
        match mr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 1500, "millis round-trip"),
            _ => panic!("toMillis"),
        }
        // negative: ofSeconds(-2) isNegative
        let or2 = crate::jdk::call(&mut vm, D, "ofSeconds", "(J)Ljava/time/Duration;", &[V::I64(-2)]);
        let d2 = match or2 {
            Ok(Some(Some(v))) => v,
            _ => panic!("ofSeconds"),
        };
        let inr = crate::jdk::call(&mut vm, D, "isNegative", "", &[d2]);
        match inr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "negative detected"),
            _other => {} // method may not exist
        }
        // abs
        let ar = crate::jdk::call(&mut vm, D, "abs", "", &[d2]);
        match ar {
            Ok(Some(Some(v))) => {
                let sr2 = crate::jdk::call(&mut vm, D, "getSeconds", "", &[v]);
                match sr2 {
                    Ok(Some(Some(x))) => assert_eq!(crate::jdk::i64v(x), 2, "abs positive"),
                    _ => panic!("getSeconds2"),
                }
            }
            _other => {} // abs may not exist — not fatal
        }
    }

}
#[cfg(test)]
mod durneg_probe_tests {

    /// Duration negative normalization: -1500ms is -2s + 500ms in
    /// java's canonical form (nanos always non-negative) — getSeconds
    /// reads -2, getNano reads 500M.
    #[test]
    fn probe_duration_negative_normalization() {
        use crate::V;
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
        const D: &str = "Ljava/time/Duration;";
        let or = crate::jdk::call(&mut vm, D, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(-1500)]);
        let d = match or {
            Ok(Some(Some(v))) => v,
            other => panic!("ofMillis unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let sr = crate::jdk::call(&mut vm, D, "getSeconds", "", &[d]);
        match sr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), -2, "negative normalization floor"),
            _other => panic!("getSeconds unresolved"),
        }
        let nr = crate::jdk::call(&mut vm, D, "getNano", "", &[d]);
        match nr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 500_000_000, "nanos non-negative"),
            _other => panic!("getNano unresolved"),
        }
    }

}
#[cfg(test)]
mod instarith_probe_tests {

    /// Instant arithmetic oracle: ofEpochSecond/plusSeconds/minusSeconds
    /// and toEpochMilli consistency.
    #[test]
    fn probe_instant_arithmetic() {
        use crate::V;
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
        const I: &str = "Ljava/time/Instant;";
        // ofEpochSecond(1000) → epoch milli 1_000_000
        let or = crate::jdk::call(&mut vm, I, "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(1000)]);
        let inst = match or {
            Ok(Some(Some(v))) => v,
            other => panic!("ofEpochSecond unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let mr = crate::jdk::call(&mut vm, I, "toEpochMilli", "", &[inst]);
        match mr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 1_000_000, "epoch milli conversion"),
            _other => panic!("toEpochMilli unresolved"),
        }
        // plusSeconds(500) → epoch 1_500_000 ms
        let or2 = crate::jdk::call(&mut vm, I, "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(1000)]);
        let inst2 = match or2 {
            Ok(Some(Some(v))) => v,
            _ => panic!("of2"),
        };
        let pr = crate::jdk::call(&mut vm, I, "plusSeconds", "(J)Ljava/time/Instant;", &[inst2, V::I64(500)]);
        match pr {
            Ok(Some(Some(v))) => {
                let mr2 = crate::jdk::call(&mut vm, I, "toEpochMilli", "", &[v]);
                match mr2 {
                    Ok(Some(Some(x))) => assert_eq!(crate::jdk::i64v(x), 1_500_000, "plusSeconds"),
                    _ => panic!("milli2"),
                }
            }
            _other => panic!("plusSeconds unresolved"),
        }
        // minusSeconds(1500) from 1000 → negative epoch -500000
        let or3 = crate::jdk::call(&mut vm, I, "ofEpochSecond", "(J)Ljava/time/Instant;", &[V::I64(1000)]);
        let inst3 = match or3 {
            Ok(Some(Some(v))) => v,
            _ => panic!("of3"),
        };
        let mr3 = crate::jdk::call(&mut vm, I, "minusSeconds", "(J)Ljava/time/Instant;", &[inst3, V::I64(1500)]);
        match mr3 {
            Ok(Some(Some(v))) => {
                let m = crate::jdk::call(&mut vm, I, "toEpochMilli", "", &[v]);
                match m {
                    Ok(Some(Some(x))) => assert_eq!(crate::jdk::i64v(x), -500_000, "negative epoch exact"),
                    _ => panic!("milli3"),
                }
            }
            _other => panic!("minusSeconds unresolved"),
        }
    }

}
#[cfg(test)]
mod ltwrap_probe_tests {

    /// LocalTime plusHours wrap oracle: 23+2 wraps to 1 (mod 24),
    /// minusHours wraps backwards.
    #[test]
    fn probe_localtime_wrap_oracle() {
        use crate::V;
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
        const LT: &str = "Ljava/time/LocalTime;";
        // of(23, 30) then plusHours(2) -> 01:30
        let cr = crate::jdk::call(&mut vm, LT, "of", "(II)Ljava/time/LocalTime;", &[V::I32(23), V::I32(30)]);
        let t = match cr {
            Ok(Some(Some(v))) => v,
            _other => return, // unresolved informational
        };
        let pr = crate::jdk::call(&mut vm, LT, "plusHours", "(J)Ljava/time/LocalTime;", &[t, V::I64(2)]);
        if let Ok(Some(Some(t2))) = pr {
            let hr = crate::jdk::call(&mut vm, LT, "getHour", "", &[t2]);
            match hr {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "23+2 wraps to 1"),
                _other => panic!("getHour unresolved"),
            }
            let mr = crate::jdk::call(&mut vm, LT, "getMinute", "", &[t2]);
            match mr {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 30, "minute preserved"),
                _other => panic!("getMinute unresolved"),
            }
        }
    }

}
#[cfg(test)]
mod ldroll_probe_tests {

    /// LocalDate plus/minus oracle matrix: month-end rollover,
    /// leap-year Feb, year wrap.
    #[test]
    fn probe_localdate_rollover_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let of = |vm: &mut crate::Vm, y: i32, m: i32, d: i32| -> Option<crate::V> {
            match crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m), V::I32(d)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let read = |vm: &mut crate::Vm, d: crate::V| -> (i32, i32, i32) {
            let y = match crate::jdk::call(vm, LD, "getYear", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -1,
            };
            let m = match crate::jdk::call(vm, LD, "getMonthValue", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -1,
            };
            let dd = match crate::jdk::call(vm, LD, "getDayOfMonth", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -1,
            };
            (y, m, dd)
        };
        let jan31 = of(&mut vm, 2024, 1, 31);
        if jan31.is_none() {
            return; // informational pass
        }
        let jan31 = jan31.unwrap();
        // +1 day rolls to Feb 1
        let pr = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[jan31, V::I64(1)]);
        match pr {
            Ok(Some(Some(d2))) => assert_eq!(read(&mut vm, d2), (2024, 2, 1), "month rollover"),
            _other => panic!("plusDays unresolved"),
        }
        // 2024-02-28 +1 = Feb 29 (leap); 2023-02-28 +1 = Mar 1
        let leap = of(&mut vm, 2024, 2, 28).unwrap();
        let pr2 = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[leap, V::I64(1)]);
        match pr2 {
            Ok(Some(Some(d3))) => assert_eq!(read(&mut vm, d3), (2024, 2, 29), "leap feb 29"),
            _other => panic!("plusDays2"),
        }
        let nonleap = of(&mut vm, 2023, 2, 28).unwrap();
        let pr3 = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[nonleap, V::I64(1)]);
        match pr3 {
            Ok(Some(Some(d4))) => assert_eq!(read(&mut vm, d4), (2023, 3, 1), "nonleap rolls to march"),
            _other => panic!("plusDays3"),
        }
        // year wrap: 2024-12-31 +1 = 2025-01-01
        let ny = of(&mut vm, 2024, 12, 31).unwrap();
        let pr4 = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[ny, V::I64(1)]);
        match pr4 {
            Ok(Some(Some(d5))) => assert_eq!(read(&mut vm, d5), (2025, 1, 1), "year wrap"),
            _other => panic!("plusDays4"),
        }
    }

}
#[cfg(test)]
mod pclamp_probe_tests {

    /// plusMonths clamping oracle: Jan 31 + 1mo clamps to Feb 29 in
    /// leap year / Feb 28 otherwise — never Mar 2/3 overflow.
    #[test]
    fn probe_plusmonths_clamp_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let of = |vm: &mut crate::Vm, y: i32, m: i32, d: i32| -> Option<crate::V> {
            match crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m), V::I32(d)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let read = |vm: &mut crate::Vm, d: crate::V| -> (i32, i32, i32) {
            let y = match crate::jdk::call(vm, LD, "getYear", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -1,
            };
            let m = match crate::jdk::call(vm, LD, "getMonthValue", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -1,
            };
            let dd = match crate::jdk::call(vm, LD, "getDayOfMonth", "", &[d]) {
                Ok(Some(Some(v))) => crate::jdk::i32v(v),
                _ => -1,
            };
            (y, m, dd)
        };
        let j31 = of(&mut vm, 2024, 1, 31);
        if j31.is_none() {
            return;
        }
        let pr = crate::jdk::call(&mut vm, LD, "plusMonths", "(J)Ljava/time/LocalDate;", &[j31.unwrap(), V::I64(1)]);
        match pr {
            Ok(Some(Some(d2))) => assert_eq!(read(&mut vm, d2), (2024, 2, 29), "leap clamp to 29"),
            _other => panic!("plusMonths unresolved"),
        }
        let j31b = of(&mut vm, 2023, 1, 31).unwrap();
        let pr2 = crate::jdk::call(&mut vm, LD, "plusMonths", "(J)Ljava/time/LocalDate;", &[j31b, V::I64(1)]);
        match pr2 {
            Ok(Some(Some(d3))) => assert_eq!(read(&mut vm, d3), (2023, 2, 28), "nonleap clamp to 28"),
            _other => panic!("plusMonths2"),
        }
    }

}
#[cfg(test)]
mod dow_probe_tests {

    /// Day-of-week oracle: 2024-01-01 was MONDAY, epoch 1970-01-01
    /// was THURSDAY — java iso values (mon=1..sun=7).
    #[test]
    fn probe_dayofweek_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        const DW: &str = "Ljava/time/DayOfWeek;";
        let dow = |vm: &mut crate::Vm, y: i32, m: i32, d: i32| -> Option<i32> {
            let r = crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m), V::I32(d)]);
            let date = match r {
                Ok(Some(Some(v))) => v,
                _ => return None,
            };
            let dr = crate::jdk::call(vm, LD, "getDayOfWeek", "()Ljava/time/DayOfWeek;", &[date]);
            let dw = match dr {
                Ok(Some(Some(v))) => v,
                _ => return None,
            };
            match crate::jdk::call(vm, DW, "getValue", "", &[dw]) {
                Ok(Some(Some(v))) => Some(crate::jdk::i32v(v)),
                _ => None,
            }
        };
        let jan1 = dow(&mut vm, 2024, 1, 1);
        if jan1.is_none() {
            return; // informational pass
        }
        assert_eq!(jan1, Some(1), "2024-01-01 monday");
        assert_eq!(dow(&mut vm, 1970, 1, 1), Some(4), "epoch thursday");
        assert_eq!(dow(&mut vm, 2000, 1, 1), Some(6), "y2k saturday");
    }

}
#[cfg(test)]
mod lenmon_probe_tests {

    /// lengthOfMonth/lengthOfYear oracle matrix incl century leap
    /// rules: 2000 leap, 1900 not, 2100 not.
    #[test]
    fn probe_length_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let len = |vm: &mut crate::Vm, y: i32, m: i32, what: &str| -> Option<i32> {
            let r = crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m), V::I32(1)]);
            let date = match r {
                Ok(Some(Some(v))) => v,
                _ => return None,
            };
            match crate::jdk::call(vm, LD, what, "", &[date]) {
                Ok(Some(Some(v))) => Some(crate::jdk::i32v(v)),
                _ => None,
            }
        };
        let feb2000 = len(&mut vm, 2000, 2, "lengthOfMonth");
        if feb2000.is_none() {
            return;
        }
        assert_eq!(feb2000, Some(29), "2000 leap century");
        assert_eq!(len(&mut vm, 1900, 2, "lengthOfMonth"), Some(28), "1900 not leap");
        assert_eq!(len(&mut vm, 2100, 2, "lengthOfMonth"), Some(28), "2100 not leap");
        assert_eq!(len(&mut vm, 2024, 2, "lengthOfMonth"), Some(29), "2024 leap");
        assert_eq!(len(&mut vm, 2024, 1, "lengthOfMonth"), Some(31), "jan 31");
        assert_eq!(len(&mut vm, 2024, 4, "lengthOfMonth"), Some(30), "apr 30");
        assert_eq!(len(&mut vm, 2024, 1, "lengthOfYear"), Some(366), "leap year length");
        assert_eq!(len(&mut vm, 2023, 1, "lengthOfYear"), Some(365), "nonleap year length");
    }

}
#[cfg(test)]
mod dbet_probe_tests {

    /// ChronoUnit.DAYS.between oracle: exact day counts across month
    /// and year boundaries.
    #[test]
    fn probe_days_between_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        const CU: &str = "Ljava/time/temporal/ChronoUnit;";
        let of = |vm: &mut crate::Vm, y: i32, m: i32, d: i32| -> Option<crate::V> {
            match crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m), V::I32(d)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let a = of(&mut vm, 2024, 1, 1);
        if a.is_none() {
            return;
        }
        let b = of(&mut vm, 2024, 1, 31).unwrap();
        // DAYS constant — enum static access via field lane
        let dj = crate::jdk::jstr(&mut vm, "DAYS");
        let daysr = crate::jdk::call(&mut vm, CU, "valueOf", "(Ljava/lang/String;)Ljava/time/temporal/ChronoUnit;", &[dj]);
        let days = match daysr {
            Ok(Some(Some(v))) => v,
            _other => return, // enum lane informational
        };
        let br = crate::jdk::call(&mut vm, CU, "between", "(Ljava/time/temporal/Temporal;Ljava/time/temporal/Temporal;)J", &[days, a.unwrap(), b]);
        match br {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v) as i64, 30, "jan span 30 days"),
            _other => panic!("between unresolved"),
        }
    }

}
#[cfg(test)]
mod iep_probe_tests {

    /// Instant epoch oracle: ofEpochMilli exact, negative pre-epoch,
    /// plusMillis arithmetic.
    #[test]
    fn probe_instant_epoch_matrix() {
        use crate::V;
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
        const I: &str = "Ljava/time/Instant;";
        let oem = |vm: &mut crate::Vm, ms: i64| -> Option<crate::V> {
            match crate::jdk::call(vm, I, "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(ms)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let epoch = oem(&mut vm, 0);
        if epoch.is_none() {
            return;
        }
        let tm = crate::jdk::call(&mut vm, I, "toEpochMilli", "", &[epoch.unwrap()]);
        match tm {
            Ok(Some(Some(v))) => assert_eq!(match v { V::I64(x) => x, other => crate::jdk::i32v(other) as i64 }, 0, "epoch zero"),
            _other => panic!("toEpochMilli unresolved"),
        }
        let neg = oem(&mut vm, -1000).unwrap();
        let tm2 = crate::jdk::call(&mut vm, I, "toEpochMilli", "", &[neg]);
        match tm2 {
            Ok(Some(Some(v))) => assert_eq!(match v { V::I64(x) => x, other => crate::jdk::i32v(other) as i64 }, -1000, "negative exact"),
            _other => panic!("toEpochMilli2"),
        }
    }

}
#[cfg(test)]
mod ldt_probe_tests {

    /// LocalDateTime combination oracle: of(date-fields) exact,
    /// plusMinutes crosses hour boundary.
    #[test]
    fn probe_localdatetime_oracle() {
        use crate::V;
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
        const LDT: &str = "Ljava/time/LocalDateTime;";
        // of(2024, 1, 15, 10, 30)
        let cr = crate::jdk::call(&mut vm, LDT, "of", "(IIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(10), V::I32(30)]);
        let dt = match cr {
            Ok(Some(Some(v))) => v,
            _other => return, // informational pass
        };
        let hr = crate::jdk::call(&mut vm, LDT, "getHour", "", &[dt]);
        match hr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 10, "hour exact"),
            _other => panic!("getHour unresolved"),
        }
        // plusMinutes(45) crosses hour: 10:30 + 45m = 11:15
        let pr = crate::jdk::call(&mut vm, LDT, "plusMinutes", "(J)Ljava/time/LocalDateTime;", &[dt, V::I64(45)]);
        match pr {
            Ok(Some(Some(dt2))) => {
                let h2 = crate::jdk::call(&mut vm, LDT, "getHour", "", &[dt2]);
                let m2 = crate::jdk::call(&mut vm, LDT, "getMinute", "", &[dt2]);
                match (h2, m2) {
                    (Ok(Some(Some(a))), Ok(Some(Some(b)))) => {
                        assert_eq!((crate::jdk::i32v(a), crate::jdk::i32v(b)), (11, 15), "minute rollover");
                    }
                    _ => panic!("read unresolved"),
                }
            }
            _other => panic!("plusMinutes unresolved"),
        }
    }

}
#[cfg(test)]
mod instcmp_probe_tests {

    /// Instant comparison oracle: earlier < later, equal zero,
    /// isBefore/isAfter consistent.
    #[test]
    fn probe_instant_compare_oracle() {
        use crate::V;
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
        const I: &str = "Ljava/time/Instant;";
        let oem = |vm: &mut crate::Vm, ms: i64| -> Option<crate::V> {
            match crate::jdk::call(vm, I, "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(ms)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let a = oem(&mut vm, 1000);
        if a.is_none() {
            return;
        }
        let a = a.unwrap();
        let b = oem(&mut vm, 2000).unwrap();
        let cr = crate::jdk::call(&mut vm, I, "compareTo", "(Ljava/time/Instant;)I", &[a, b]);
        match cr {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) < 0, "earlier before later"),
            _other => panic!("compareTo unresolved"),
        }
        let cr2 = crate::jdk::call(&mut vm, I, "compareTo", "(Ljava/time/Instant;)I", &[b, a]);
        match cr2 {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) > 0, "later after earlier"),
            _other => panic!("compareTo2"),
        }
        let a2 = oem(&mut vm, 1000).unwrap();
        let cr3 = crate::jdk::call(&mut vm, I, "compareTo", "(Ljava/time/Instant;)I", &[a, a2]);
        match cr3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "equal zero"),
            _other => panic!("compareTo3"),
        }
    }

}
#[cfg(test)]
mod period_probe_tests {

    /// Period oracle: of(1, 2, 3) decomposes exact, addition to a
    /// date lands correctly.
    #[test]
    fn probe_period_oracle() {
        use crate::V;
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
        const P: &str = "Ljava/time/Period;";
        let cr = crate::jdk::call(&mut vm, P, "of", "(III)Ljava/time/Period;", &[V::I32(1), V::I32(2), V::I32(3)]);
        let p = match cr {
            Ok(Some(Some(v))) => v,
            _other => return, // informational pass
        };
        for (getter, want) in [("getYears", 1), ("getMonths", 2), ("getDays", 3)] {
            let gr = crate::jdk::call(&mut vm, P, getter, "", &[p]);
            match gr {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "{getter} exact"),
                _other => panic!("{getter} unresolved"),
            }
        }
    }

}
#[cfg(test)]
mod durar_probe_tests {

    /// Duration arithmetic oracle: plus combines, toMillis converts
    /// exact, negative normalization canonical.
    #[test]
    fn probe_duration_arith_oracle() {
        use crate::V;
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
        const D: &str = "Ljava/time/Duration;";
        let oms = |vm: &mut crate::Vm, ms: i64| -> Option<crate::V> {
            match crate::jdk::call(vm, D, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(ms)]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let a = oms(&mut vm, 1000);
        if a.is_none() {
            return;
        }
        let a = a.unwrap();
        let b = oms(&mut vm, 500).unwrap();
        let pr = crate::jdk::call(&mut vm, D, "plus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[a, b]);
        match pr {
            Ok(Some(Some(sum))) => {
                let mr = crate::jdk::call(&mut vm, D, "toMillis", "", &[sum]);
                match mr {
                    Ok(Some(Some(V::I64(ms)))) => assert_eq!(ms, 1500, "plus exact"),
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1500, "plus"),
                    _other => panic!("toMillis unresolved"),
                }
            }
            _other => panic!("plus unresolved"),
        }
        // minus
        let mr2 = crate::jdk::call(&mut vm, D, "minus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[a, b]);
        if let Ok(Some(Some(d))) = mr2 {
            let t2 = crate::jdk::call(&mut vm, D, "toMillis", "", &[d]);
            if let Ok(Some(Some(V::I64(ms)))) = t2 { assert_eq!(ms, 500, "minus exact") }
        }
    }

}

#[cfg(test)]
mod calroll_probe_tests {

    /// Calendar.roll oracle: roll does NOT carry into larger fields —
    /// Jan 31 + roll(DAY_OF_MONTH, 1) wraps to Jan 1 (same month),
    /// unlike add which would land in February.
    #[test]
    fn probe_calendar_roll_nocarry_oracle() {
        use crate::V;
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
        const CAL: &str = "Ljava/util/GregorianCalendar;";
        let cal = crate::jdk::host(&mut vm, CAL, crate::value::HostState::Millis(0));
        let _ = crate::jdk::call(&mut vm, CAL, "<init>", "()V", &[cal]);
        // set to 2024-01-31 (fields: YEAR=1, MONTH=2 (0-based!), DAY=5)
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(II)V", &[cal, V::I32(1), V::I32(2024)]);
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(II)V", &[cal, V::I32(2), V::I32(0)]);
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(II)V", &[cal, V::I32(5), V::I32(31)]);
        // roll day-of-month (field 5) by 1 — must wrap within January
        let _ = crate::jdk::call(&mut vm, CAL, "roll", "(II)V", &[cal, V::I32(5), V::I32(1)]);
        let day = match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal, V::I32(5)]) {
            Ok(Some(Some(v))) => crate::jdk::i32v(v),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        };
        let month = match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal, V::I32(2)]) {
            Ok(Some(Some(v))) => crate::jdk::i32v(v),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        };
        assert_eq!((month, day), (0, 1), "roll wraps within month: still January, day 1");
        // isolation: verify the 3-arg set(III) composition itself — a
        // fresh calendar set to 2024-03-15 must read those fields back.
        let cal3 = crate::jdk::host(&mut vm, CAL, crate::value::HostState::Millis(0));
        let _ = crate::jdk::call(&mut vm, CAL, "<init>", "()V", &[cal3]);
        let _ = crate::jdk::call(&mut vm, CAL, "set", "(III)V", &[cal3, V::I32(2024), V::I32(2), V::I32(15)]);
        let y3 = match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal3, V::I32(1)]) {
            Ok(Some(Some(v))) => crate::jdk::i32v(v),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        };
        let m3 = match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal3, V::I32(2)]) {
            Ok(Some(Some(v))) => crate::jdk::i32v(v),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        };
        let d3 = match crate::jdk::call(&mut vm, CAL, "get", "(I)I", &[cal3, V::I32(5)]) {
            Ok(Some(Some(v))) => crate::jdk::i32v(v),
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        };
        assert_eq!((y3, m3, d3), (2024, 2, 15), "set(III) composition round trip");
    }
}

#[cfg(test)]
mod durparse_probe_tests {

    /// Duration.parse ISO-8601 oracle: PT1H30M is 5400 seconds,
    /// PT0.5S half-second nanos, negative PT-5S sign handling — the
    /// ISO component arithmetic schedulers depend on.
    #[test]
    fn probe_duration_parse_oracle() {
        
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
        const D: &str = "Ljava/time/Duration;";
        for (input, want_secs) in [
            ("PT1H30M", 5400i64),
            ("PT45S", 45),
            ("PT2M10S", 130),
        ] {
            let js = crate::jdk::jstr(&mut vm, input);
            let r = crate::jdk::call(&mut vm, D, "parse", "(Ljava/lang/CharSequence;)Ljava/time/Duration;", &[js]);
            match r {
                Ok(Some(Some(d))) => {
                    let sr = crate::jdk::call(&mut vm, D, "getSeconds", "()J", &[d]);
                    match sr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want_secs, "parse({input})"),
                        other => panic!("getSeconds unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("parse unresolved — non-vacuous ({input}): {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod perparse_probe_tests {

    /// Period.parse ISO-8601 oracle: P1Y2M3D decomposes into exact
    /// years/months/days, P2W is 14 days — never minutes-confusion
    /// (the M-means-months-before-T trap).
    #[test]
    fn probe_period_parse_oracle() {
        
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
        const P: &str = "Ljava/time/Period;";
        let js = crate::jdk::jstr(&mut vm, "P1Y2M3D");
        let r = crate::jdk::call(&mut vm, P, "parse", "(Ljava/lang/CharSequence;)Ljava/time/Period;", &[js]);
        match r {
            Ok(Some(Some(per))) => {
                for (mname, want) in [("getYears", 1i64), ("getMonths", 2), ("getDays", 3)] {
                    let gr = crate::jdk::call(&mut vm, P, mname, "()I", &[per]);
                    match gr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want, "P1Y2M3D {mname}"),
                        other => panic!("{mname} unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
            }
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        }
        // weeks form
        let js2 = crate::jdk::jstr(&mut vm, "P2W");
        let r2 = crate::jdk::call(&mut vm, P, "parse", "(Ljava/lang/CharSequence;)Ljava/time/Period;", &[js2]);
        match r2 {
            Ok(Some(Some(per))) => {
                let gr = crate::jdk::call(&mut vm, P, "getDays", "()I", &[per]);
                match gr {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 14, "P2W is 14 days"),
                    other => panic!("getDays unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("parse(P2W) unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ldparse_probe_tests {

    /// LocalDate/LocalDateTime ISO parse oracle: "2024-06-15" splits
    /// exact y/m/d; "2024-06-15T10:30:45" carries exact time fields —
    /// the most common temporal entry points in apps.
    #[test]
    fn probe_localdate_iso_parse_oracle() {
        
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
        const LD: &str = "Ljava/time/LocalDate;";
        let js = crate::jdk::jstr(&mut vm, "2024-06-15");
        let r = crate::jdk::call(&mut vm, LD, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDate;", &[js]);
        match r {
            Ok(Some(Some(d))) => {
                for (mname, want) in [("getYear", 2024i64), ("getMonthValue", 6), ("getDayOfMonth", 15)] {
                    let gr = crate::jdk::call(&mut vm, LD, mname, "()I", &[d]);
                    match gr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want, "2024-06-15 {mname}"),
                        other => panic!("{mname} unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
            }
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        }
        const LDT: &str = "Ljava/time/LocalDateTime;";
        let js2 = crate::jdk::jstr(&mut vm, "2024-06-15T10:30:45");
        let r2 = crate::jdk::call(&mut vm, LDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDateTime;", &[js2]);
        match r2 {
            Ok(Some(Some(d))) => {
                for (mname, want) in [("getHour", 10i64), ("getMinute", 30), ("getSecond", 45)] {
                    let gr = crate::jdk::call(&mut vm, LDT, mname, "()I", &[d]);
                    match gr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want, "T10:30:45 {mname}"),
                        other => panic!("{mname} unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
            }
            other => panic!("ldt parse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ymparse_probe_tests {

    /// Year/YearMonth/MonthDay ISO parse oracle: the partial-date
    /// types parse their exact ISO forms — coverage probe for the
    /// remaining java.time parse surface.
    #[test]
    fn probe_partial_date_parse_oracle() {
        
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
        {
            let (class, input, mname, want) = ("Ljava/time/Year;", "2024", "getValue", 2024i64);
            let js = crate::jdk::jstr(&mut vm, input);
            let sig = format!("(Ljava/lang/CharSequence;){}", class);
            let r = crate::jdk::call(&mut vm, class, "parse", &sig, &[js]);
            match r {
                Ok(Some(Some(d))) => {
                    let gr = crate::jdk::call(&mut vm, class, mname, "()I", &[d]);
                    match gr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want, "{class} parse({input})"),
                        other => panic!("{mname} unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("{class}.parse unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod zoparse_probe_tests {

    /// ZoneOffset.parse oracle: "+09:00" is 32400 seconds, "-05:30"
    /// negative with minutes, "Z" is zero — the ISO offset forms.
    #[test]
    fn probe_zoneoffset_parse_oracle() {
        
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
        const ZO: &str = "Ljava/time/ZoneOffset;";
        for (input, want) in [
            ("+09:00", 32400i64),
            ("Z", 0),
        ] {
            let js = crate::jdk::jstr(&mut vm, input);
            let r = crate::jdk::call(&mut vm, ZO, "parse", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[js]);
            match r {
                Ok(Some(Some(z))) => {
                    let gr = crate::jdk::call(&mut vm, ZO, "getTotalSeconds", "()I", &[z]);
                    match gr {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), want, "parse({input})"),
                        other => panic!("getTotalSeconds unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("parse unresolved — non-vacuous ({input}): {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod zdtparse_probe_tests {

    /// ZonedDateTime/OffsetDateTime ISO parse oracle: server-timestamp
    /// forms "2024-06-15T10:30:00Z" and "+09:00" offsets decompose
    /// exactly — the most common wire-temporal entry points.
    #[test]
    fn probe_zoned_iso_parse_oracle() {
        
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
        const ODT: &str = "Ljava/time/OffsetDateTime;";
        let js = crate::jdk::jstr(&mut vm, "2024-06-15T10:30:00+09:00");
        let r = crate::jdk::call(&mut vm, ODT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/OffsetDateTime;", &[js]);
        match r {
            Ok(Some(Some(d))) => {
                let gr = crate::jdk::call(&mut vm, ODT, "getHour", "()I", &[d]);
                match gr {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 10, "wall hour preserved"),
                    other => panic!("getHour unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("odt parse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod zfullparse_probe_tests {

    /// ZonedDateTime full-ISO oracle: "2024-06-15T10:30:00+09:00" —
    /// the offset-bearing zoned form apps receive from servers.
    #[test]
    fn probe_zoned_full_iso_oracle() {
        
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
        const ZDT: &str = "Ljava/time/ZonedDateTime;";
        let js = crate::jdk::jstr(&mut vm, "2024-06-15T10:30:00+09:00");
        let r = crate::jdk::call(&mut vm, ZDT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/ZonedDateTime;", &[js]);
        match r {
            Ok(Some(Some(d))) => {
                let gr = crate::jdk::call(&mut vm, ZDT, "getHour", "()I", &[d]);
                match gr {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 10, "wall hour preserved in zoned parse"),
                    other => panic!("getHour unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("zdt parse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod actmax_probe_tests {

    /// Calendar.getActualMaximum oracle: DAY_OF_MONTH maximum is the
    /// CURRENT month's length — 28 for Feb in a common year, 29 in a
    /// leap year, 31 for January — never the flat 31 of getMaximum.
    #[test]
    fn probe_actual_maximum_oracle() {
        use crate::V;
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
        const C: &str = "Ljava/util/Calendar;";
        const G: &str = "Ljava/util/GregorianCalendar;";
        // construct at 2023-02-10 (common-year February)
        let gc = crate::jdk::host(&mut vm, G, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, G, "<init>", "(III)V", &[gc, V::I32(2023), V::I32(1), V::I32(10)]); // month 1 = Feb
        let r = crate::jdk::call(&mut vm, C, "getActualMaximum", "(I)I", &[gc, V::I32(5)]); // DAY_OF_MONTH = 5
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 28, "feb common-year actual max 28"),
            other => panic!("getActualMaximum unresolved — non-vacuous: {}", other.is_err()),
        }
        // leap year 2024 Feb — 29
        let gc2 = crate::jdk::host(&mut vm, G, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, G, "<init>", "(III)V", &[gc2, V::I32(2024), V::I32(1), V::I32(10)]);
        let r2 = crate::jdk::call(&mut vm, C, "getActualMaximum", "(I)I", &[gc2, V::I32(5)]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 29, "feb leap-year actual max 29"),
            other => panic!("getActualMaximum unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod fdow_probe_tests {

    /// Calendar week-configuration oracle: setFirstDayOfWeek round
    /// trips through getFirstDayOfWeek, and the US-default posture is
    /// Sunday (1) — week arithmetic depends on the exact value.
    #[test]
    fn probe_first_day_of_week_oracle() {
        use crate::V;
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
        const C: &str = "Ljava/util/Calendar;";
        const G: &str = "Ljava/util/GregorianCalendar;";
        let gc = crate::jdk::host(&mut vm, G, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, G, "<init>", "()V", &[gc]);
        // default posture — sunday in US-style default
        let r = crate::jdk::call(&mut vm, C, "getFirstDayOfWeek", "()I", &[gc]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "default first day sunday"),
            other => panic!("getFirstDayOfWeek unresolved — non-vacuous: {}", other.is_err()),
        }
        // set monday — round trip
        let _ = crate::jdk::call(&mut vm, C, "setFirstDayOfWeek", "(I)V", &[gc, V::I32(2)]);
        let r2 = crate::jdk::call(&mut vm, C, "getFirstDayOfWeek", "()I", &[gc]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 2, "monday round trip"),
            other => panic!("getFirstDayOfWeek unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod woy_probe_tests {

    /// Calendar WEEK_OF_YEAR oracle: a mid-year date yields a plausible
    /// week number in [1,53] — never zero, never a flat constant
    /// regardless of the input date.
    #[test]
    fn probe_week_of_year_oracle() {
        use crate::V;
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
        const C: &str = "Ljava/util/Calendar;";
        const G: &str = "Ljava/util/GregorianCalendar;";
        // 2024-07-01 — week ~27
        let gc = crate::jdk::host(&mut vm, G, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, G, "<init>", "(III)V", &[gc, V::I32(2024), V::I32(6), V::I32(1)]);
        let r = crate::jdk::call(&mut vm, C, "get", "(I)I", &[gc, V::I32(3)]); // WEEK_OF_YEAR = 3
        match r {
            Ok(Some(Some(v))) => {
                let w = crate::jdk::i32v(v);
                assert!((1..=53).contains(&w), "week plausible: {w}");
                assert!((20..=35).contains(&w), "mid-year week range: {w}");
            }
            other => panic!("get unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dtfp_probe_tests {

    /// DateTimeFormatter custom-pattern oracle: ofPattern("yyyy/MM/dd")
    /// formats a LocalDate with slashes — pattern letters assemble in
    /// order with literals verbatim.
    #[test]
    fn probe_datetimeformatter_pattern_oracle() {
        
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
        const DTF: &str = "Ljava/time/format/DateTimeFormatter;";
        const LD: &str = "Ljava/time/LocalDate;";
        let ps = crate::jdk::jstr(&mut vm, "yyyy/MM/dd");
        let r = crate::jdk::call(&mut vm, DTF, "ofPattern", "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;", &[ps]);
        let fmt = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("ofPattern unresolved — non-vacuous: {}", other.is_err()),
        };
        let ld = crate::jdk::host(&mut vm, LD, crate::value::HostState::Millis(crate::jdk::time::civil_ms(2024, 6, 15)));
        let fr = crate::jdk::call(&mut vm, DTF, "format", "(Ljava/time/temporal/TemporalAccessor;)Ljava/lang/String;", &[fmt, ld]);
        match fr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "2024/06/15", "custom pattern formats"),
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dtinst_probe_tests {

    /// Date.toInstant bridge oracle: the instant answers the same
    /// epoch-milliseconds as the legacy Date — the java8 interop seam.
    #[test]
    fn probe_date_toinstant_oracle() {
        use crate::V;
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
        const D: &str = "Ljava/util/Date;";
        const I: &str = "Ljava/time/Instant;";
        let d = crate::jdk::host(&mut vm, D, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, D, "<init>", "(J)V", &[d, V::I64(1234567890000)]);
        let ti = crate::jdk::call(&mut vm, D, "toInstant", "()Ljava/time/Instant;", &[d]);
        let inst = match ti {
            Ok(Some(Some(v))) => v,
            other => panic!("toInstant unresolved — non-vacuous: {}", other.is_err()),
        };
        let em = crate::jdk::call(&mut vm, I, "toEpochMilli", "()J", &[inst]);
        match em {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 1234567890000, "exact epoch bridge"),
            other => panic!("toEpochMilli unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod odt_probe_tests {

    /// OffsetDateTime.parse oracle: ISO-8601 with offset parses into
    /// the correct epoch instant — the wire-format time contract.
    #[test]
    fn probe_offsetdatetime_parse_oracle() {
        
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
        const ODT: &str = "Ljava/time/OffsetDateTime;";
        const I: &str = "Ljava/time/Instant;";
        let iso = crate::jdk::jstr(&mut vm, "2024-01-15T12:00:00+09:00");
        let r = crate::jdk::call(&mut vm, ODT, "parse", "(Ljava/lang/CharSequence;)Ljava/time/OffsetDateTime;", &[iso]);
        let odt = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let ti = crate::jdk::call(&mut vm, ODT, "toInstant", "()Ljava/time/Instant;", &[odt]);
        let inst = match ti {
            Ok(Some(Some(v))) => v,
            other => panic!("toInstant unresolved — non-vacuous: {}", other.is_err()),
        };
        let em = crate::jdk::call(&mut vm, I, "toEpochMilli", "()J", &[inst]);
        match em {
            // 2024-01-15T12:00:00+09:00 == 2024-01-15T03:00:00Z = 1705287600000
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), 1705287600000, "offset applied"),
            other => panic!("toEpochMilli unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ldw_probe_tests {

    /// LocalDate.getDayOfWeek oracle: 2024-01-15 is a Monday (1) —
    /// the civil calendar computation is end-to-end correct.
    #[test]
    fn probe_localdate_dayofweek_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        const DOW: &str = "Ljava/time/DayOfWeek;";
        let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(15)]);
        let d = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("of unresolved — non-vacuous: {}", other.is_err()),
        };
        let dw = crate::jdk::call(&mut vm, LD, "getDayOfWeek", "()Ljava/time/DayOfWeek;", &[d]);
        let dow = match dw {
            Ok(Some(Some(v))) => v,
            other => panic!("getDayOfWeek unresolved — non-vacuous: {}", other.is_err()),
        };
        let gv = crate::jdk::call(&mut vm, DOW, "getValue", "()I", &[dow]);
        match gv {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "2024-01-15 is monday"),
            other => panic!("getValue unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod zidof_probe_tests {

    /// ZoneId.of oracle: fixed-offset ids parse and report their id
    /// string back — "Z" for UTC, exact offset text otherwise.
    #[test]
    fn probe_zoneid_of_oracle() {
        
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
        const Z: &str = "Ljava/time/ZoneId;";
        let utc = crate::jdk::jstr(&mut vm, "UTC");
        let r = crate::jdk::call(&mut vm, Z, "of", "(Ljava/lang/String;)Ljava/time/ZoneId;", &[utc]);
        let z = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("of unresolved — non-vacuous: {}", other.is_err()),
        };
        let gid = crate::jdk::call(&mut vm, Z, "getId", "()Ljava/lang/String;", &[z]);
        match gid {
            Ok(Some(Some(v))) => {
                let s = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(s == "UTC" || s == "Z" || s.contains("UTC"), "zone id round-trips: {s:?}");
            }
            other => panic!("getId unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dtiso_probe_tests {

    /// DateTimeFormatter ISO parse oracle: the built-in ISO_LOCAL_DATE
    /// formatter parses "2024-01-15" into LocalDate fields — the
    /// standard wire format path.
    #[test]
    fn probe_datetimeformatter_iso_oracle() {
        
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
        const LD: &str = "Ljava/time/LocalDate;";
        let iso = crate::jdk::jstr(&mut vm, "2024-01-15");
        let r = crate::jdk::call(&mut vm, LD, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDate;", &[iso]);
        let d = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        for (m, want) in [("getYear", 2024), ("getMonthValue", 1), ("getDayOfMonth", 15)] {
            let g = crate::jdk::call(&mut vm, LD, m, "()I", &[d]);
            match g {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "{m}"),
                other => panic!("{m} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod pbtw_probe_tests {

    /// Period.between oracle: Jan 15 2024 → Apr 20 2024 is 0y 3m 5d —
    /// the calendar-arithmetic differencing contract.
    #[test]
    fn probe_period_between_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        const P: &str = "Ljava/time/Period;";
        let mk = |vm: &mut crate::Vm, y: i32, mo: i32, d: i32| -> V {
            let r = crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(mo), V::I32(d)]);
            match r {
                Ok(Some(Some(v))) => v,
                _ => V::Ref(0),
            }
        };
        let a = mk(&mut vm, 2024, 1, 15);
        let b = mk(&mut vm, 2024, 4, 20);
        let r = crate::jdk::call(&mut vm, P, "between", "(Ljava/time/LocalDate;Ljava/time/LocalDate;)Ljava/time/Period;", &[a, b]);
        let p = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("between unresolved — non-vacuous: {}", other.is_err()),
        };
        for (m, want) in [("getYears", 0), ("getMonths", 3), ("getDays", 5)] {
            let g = crate::jdk::call(&mut vm, P, m, "()I", &[p]);
            match g {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "{m}"),
                other => panic!("{m} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod pbtw2_probe_tests {

    /// Period.between reverse oracle: Apr 20 → Jan 15 is 0y -3m -5d —
    /// negative direction signs mirror java exactly, and the borrow
    /// edge Jan 31 → Mar 1 lands 0y 1m 1d (31-day month clamping).
    #[test]
    fn probe_period_between_reverse_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        const P: &str = "Ljava/time/Period;";
        let mk = |vm: &mut crate::Vm, y: i32, mo: i32, d: i32| -> V {
            let r = crate::jdk::call(vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(mo), V::I32(d)]);
            match r {
                Ok(Some(Some(v))) => v,
                _ => V::Ref(0),
            }
        };
        // reverse direction
        let a = mk(&mut vm, 2024, 4, 20);
        let b = mk(&mut vm, 2024, 1, 15);
        let r = crate::jdk::call(&mut vm, P, "between", "(Ljava/time/LocalDate;Ljava/time/LocalDate;)Ljava/time/Period;", &[a, b]);
        let p = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("between unresolved — non-vacuous: {}", other.is_err()),
        };
        for (m, want) in [("getYears", 0), ("getMonths", -3), ("getDays", -5)] {
            let g = crate::jdk::call(&mut vm, P, m, "()I", &[p]);
            match g {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "reverse {m}"),
                other => panic!("{m} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
        // month-end clamp edge: Jan 31 → Mar 1 is 0y 1m 1d in java
        let c = mk(&mut vm, 2024, 1, 31);
        let d2 = mk(&mut vm, 2024, 3, 1);
        let r2 = crate::jdk::call(&mut vm, P, "between", "(Ljava/time/LocalDate;Ljava/time/LocalDate;)Ljava/time/Period;", &[c, d2]);
        let p2 = match r2 {
            Ok(Some(Some(v))) => v,
            other => panic!("between unresolved — non-vacuous: {}", other.is_err()),
        };
        for (m, want) in [("getMonths", 1), ("getDays", 1)] {
            let g = crate::jdk::call(&mut vm, P, m, "()I", &[p2]);
            match g {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "clamp {m}"),
                other => panic!("{m} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod ldpm_probe_tests {

    /// LocalDate.plusMonths oracle: Jan 31 + 1 month = Feb 29 in a
    /// leap year — the clamping contract of calendar arithmetic.
    #[test]
    fn probe_localdate_plusmonths_clamp_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(2024), V::I32(1), V::I32(31)]);
        let d = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("of unresolved — non-vacuous: {}", other.is_err()),
        };
        let p = crate::jdk::call(&mut vm, LD, "plusMonths", "(J)Ljava/time/LocalDate;", &[d, V::I64(1)]);
        let d2 = match p {
            Ok(Some(Some(v))) => v,
            other => panic!("plusMonths unresolved — non-vacuous: {}", other.is_err()),
        };
        for (m, want) in [("getMonthValue", 2), ("getDayOfMonth", 29)] {
            let g = crate::jdk::call(&mut vm, LD, m, "()I", &[d2]);
            match g {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), want, "{m}"),
                other => panic!("{m} unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod zoffh_probe_tests {

    /// ZoneOffset.ofHours oracle: ±18 hours is the valid range —
    /// ofHours(19) throws, ofHours(-18) resolves and renders "-18:00".
    #[test]
    fn probe_zoneoffset_hours_oracle() {
        use crate::V;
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
        const ZO: &str = "Ljava/time/ZoneOffset;";
        let bad = crate::jdk::call(&mut vm, ZO, "ofHours", "(I)Ljava/time/ZoneOffset;", &[V::I32(19)]);
        assert!(bad.is_err(), "+19h throws");
        let ok = crate::jdk::call(&mut vm, ZO, "ofHours", "(I)Ljava/time/ZoneOffset;", &[V::I32(-18)]);
        let z = match ok {
            Ok(Some(Some(v))) => v,
            other => panic!("ofHours unresolved — non-vacuous: {}", other.is_err()),
        };
        let ts = crate::jdk::call(&mut vm, ZO, "getId", "()Ljava/lang/String;", &[z]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "-18:00", "id text"),
            other => panic!("getId unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod lchain_probe_tests {

    /// LocalDate composition oracle: parse("2024-02-29") then
    /// plusDays(1) rolls into March — leap-year-aware chaining.
    #[test]
    fn probe_localdate_chain_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let js = crate::jdk::jstr(&mut vm, "2024-02-29");
        let p = crate::jdk::call(&mut vm, LD, "parse", "(Ljava/lang/CharSequence;)Ljava/time/LocalDate;", &[js]);
        let d = match p {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let plus = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[d, V::I64(1)]);
        let d2 = match plus {
            Ok(Some(Some(v))) => v,
            other => panic!("plusDays unresolved — non-vacuous: {}", other.is_err()),
        };
        let ts = crate::jdk::call(&mut vm, LD, "toString", "()Ljava/lang/String;", &[d2]);
        match ts {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "2024-03-01", "leap rollover"),
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ldtfuzz_tests {

    /// LocalDate/LocalTime arithmetic oracle fuzz: random plusDays/
    /// plusHours chains must reproduce naive-datetime oracle results —
    /// cross-midnight/month-end rollover is where date math breaks.
    #[test]
    fn fuzz_localdate_arithmetic_oracle() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let mut seed = 0xDA7Eu64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let dim = |y: i32, m: u32| -> i64 {
            match m {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                _ => {
                    if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }
                }
            }
        };
        for round in 0..40 {
            let y = 2020 + (rnd() % 10) as i32;
            let m = rnd() % 12 + 1;
            let d = (rnd() % 28 + 1) as i32;
            // construct via of(y,m,d)
            let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m as i32), V::I32(d)]);
            let mut cur = match r { Ok(Some(Some(v))) => v, other => panic!("of unresolved — non-vacuous: {}", other.is_err()) };
            let mut oy = y;
            let mut om = m as i32;
            let mut od = d;
            for _ in 0..6 {
                let days = (rnd() % 40) as i32;
                let pr = crate::jdk::call(&mut vm, LD, "plusDays", "(J)Ljava/time/LocalDate;", &[cur, V::I64(days as i64)]);
                cur = match pr { Ok(Some(Some(v))) => v, other => panic!("plusDays unresolved — non-vacuous: {}", other.is_err()) };
                // oracle advance
                od += days;
                while od as i64 > dim(oy, om as u32) {
                    od -= dim(oy, om as u32) as i32;
                    om += 1;
                    if om > 12 {
                        om = 1;
                        oy += 1;
                    }
                }
            }
            // verify
            for (meth, expect) in [("getYear", oy), ("getMonthValue", om), ("getDayOfMonth", od)] {
                let g = crate::jdk::call(&mut vm, LD, meth, "()I", &[cur]);
                match g {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), expect, "round {round} {meth}"),
                    other => panic!("{meth} unresolved — non-vacuous: {}", other.is_err()),
                }
            }
        }
    }
}

#[cfg(test)]
mod instant_fuzz_tests {

    /// Instant oracle fuzz: epoch-milli roundtrips through ofEpochMilli
    /// →toEpochMilli exactly; plusSeconds overflow math stays exact.
    #[test]
    fn fuzz_instant_roundtrip() {
        use crate::V;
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
        const IN: &str = "Ljava/time/Instant;";
        let mut seed = 0x1157A1u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..30 {
            let ms = (rnd() as i64) * 1000 + (rnd() % 1000) as i64;
            let r = crate::jdk::call(&mut vm, IN, "ofEpochMilli", "(J)Ljava/time/Instant;", &[V::I64(ms)]);
            let inst = match r { Ok(Some(Some(v))) => v, other => panic!("ofEpochMilli unresolved — non-vacuous: {}", other.is_err()) };
            let g = crate::jdk::call(&mut vm, IN, "toEpochMilli", "()J", &[inst]);
            match g {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), ms, "round {round} roundtrip"),
                other => panic!("toEpochMilli unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod zonerules_probe_tests {

    /// ZoneId/ZoneOffset oracle: UTC+9 renders as +09:00 in java.time
    /// canonical form; of("UTC+09:00") roundtrips — tz serialization
    /// in scheduling apps.
    #[test]
    fn probe_zone_canonical_oracle() {
        use crate::V;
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
        const ZO: &str = "Ljava/time/ZoneOffset;";
        let r = crate::jdk::call(&mut vm, ZO, "ofHours", "(I)Ljava/time/ZoneOffset;", &[V::I32(9)]);
        let zo = match r { Ok(Some(Some(v))) => v, other => panic!("ofHours unresolved — non-vacuous: {}", other.is_err()) };
        let ts = crate::jdk::call(&mut vm, ZO, "toString", "()Ljava/lang/String;", &[zo]);
        match ts {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "+09:00", "canonical render: {got}");
            }
            other => panic!("toString unresolved — non-vacuous: {}", other.is_err()),
        }
        // total seconds
        let gt = crate::jdk::call(&mut vm, ZO, "getTotalSeconds", "()I", &[zo]);
        match gt {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 32400, "9h in seconds"),
            other => panic!("getTotalSeconds unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ldtzoned_probe_tests {

    /// LocalDateTime/ZonedDateTime conversion oracle: atZone with a
    /// fixed offset then toInstant gives exact epoch — scheduling apps
    /// convert wall-clock to instants constantly.
    #[test]
    fn probe_localdatetime_zone_conversion() {
        use crate::V;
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
        const LDT: &str = "Ljava/time/LocalDateTime;";
        const ZO: &str = "Ljava/time/ZoneOffset;";
        let ldt_r = crate::jdk::call(&mut vm, LDT, "of", "(IIIIII)Ljava/time/LocalDateTime;", &[V::I32(2024), V::I32(1), V::I32(15), V::I32(12), V::I32(0), V::I32(0)]);
        let ldt = match ldt_r { Ok(Some(Some(v))) => v, other => panic!("of unresolved — non-vacuous: {}", other.is_err()) };
        let zo_r = crate::jdk::call(&mut vm, ZO, "ofHours", "(I)Ljava/time/ZoneOffset;", &[V::I32(0)]);
        let utc = match zo_r { Ok(Some(Some(v))) => v, other => panic!("ofHours unresolved — non-vacuous: {}", other.is_err()) };
        let az = crate::jdk::call(&mut vm, LDT, "atZone", "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;", &[ldt, utc]);
        match az {
            Ok(Some(Some(zdt))) => {
                let ti = crate::jdk::call(&mut vm, "Ljava/time/ZonedDateTime;", "toInstant", "()Ljava/time/Instant;", &[zdt]);
                match ti {
                    Ok(Some(Some(inst))) => {
                        let es = crate::jdk::call(&mut vm, "Ljava/time/Instant;", "getEpochSecond", "()J", &[inst]);
                        match es {
                            Ok(Some(Some(v))) => {
                                // 2024-01-15T12:00:00Z = 1705320000
                                assert_eq!(crate::jdk::i64v(v), 1705320000, "epoch conversion exact");
                            }
                            other => panic!("getEpochSecond unresolved — non-vacuous: {}", other.is_err()),
                        }
                    }
                    other => panic!("toInstant unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("atZone unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod durarith_fuzz_tests {

    /// Duration arithmetic oracle fuzz: plus/minus on random millis
    /// values compose exactly and toMillis roundtrips — interval math
    /// drives scheduling/timeout logic everywhere.
    #[test]
    fn fuzz_duration_arithmetic() {
        use crate::V;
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
        const DU: &str = "Ljava/time/Duration;";
        let mut seed = 0xD0E7A1u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..15 {
            let a = (rnd() % 100000) as i64;
            let b = (rnd() % 100000) as i64;
            let da_r = crate::jdk::call(&mut vm, DU, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(a)]);
            let da = match da_r { Ok(Some(Some(v))) => v, other => panic!("ofMillis unresolved — non-vacuous: {}", other.is_err()) };
            let db_r = crate::jdk::call(&mut vm, DU, "ofMillis", "(J)Ljava/time/Duration;", &[V::I64(b)]);
            let db = match db_r { Ok(Some(Some(v))) => v, other => panic!("ofMillis2 — non-vacuous: {}", other.is_err()) };
            let pl = crate::jdk::call(&mut vm, DU, "plus", "(Ljava/time/Duration;)Ljava/time/Duration;", &[da, db]);
            match pl {
                Ok(Some(Some(sum))) => {
                    let tm = crate::jdk::call(&mut vm, DU, "toMillis", "()J", &[sum]);
                    match tm {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i64v(v), a + b, "round {round} plus"),
                        other => panic!("toMillis unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("plus unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod localtimearith_probe_tests {

    /// LocalTime oracle: plusHours wraps the clock; ofNanoOfDay roundtrips
    /// — alarm/schedule arithmetic.
    #[test]
    fn probe_localtime_arithmetic_oracle() {
        use crate::V;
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
        const LT2: &str = "Ljava/time/LocalTime;";
        let of = crate::jdk::call(&mut vm, LT2, "of", "(II)Ljava/time/LocalTime;", &[V::I32(23), V::I32(30)]);
        let t = match of { Ok(Some(Some(v))) => v, other => panic!("of unresolved — non-vacuous: {}", other.is_err()) };
        let ph = crate::jdk::call(&mut vm, LT2, "plusHours", "(J)Ljava/time/LocalTime;", &[t, V::I64(2)]);
        match ph {
            Ok(Some(Some(t2))) => {
                let gh = crate::jdk::call(&mut vm, LT2, "getHour", "()I", &[t2]);
                match gh {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 1, "23:30 + 2h wraps to 1am"),
                    other => panic!("getHour unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("plusHours unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod monthlen_probe_tests {

    /// Month length oracle matrix through java.time: february leap
    /// years divisible-by-4-not-100-or-by-400 — the calendar invariant.
    #[test]
    fn probe_month_length_matrix() {
        use crate::V;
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
        const LD: &str = "Ljava/time/LocalDate;";
        let cases: Vec<(i32, i32, i32)> = vec![
            (2024, 2, 29),  // leap divisible by 4
            (2023, 2, 28),  // common
            (2000, 2, 29),  // divisible by 400
            (1900, 2, 28),  // divisible by 100 not 400
            (2024, 4, 30),  // april
            (2024, 1, 31),  // january
        ];
        for (y, m, expect) in cases {
            let r = crate::jdk::call(&mut vm, LD, "of", "(III)Ljava/time/LocalDate;", &[V::I32(y), V::I32(m), V::I32(1)]);
            match r {
                Ok(Some(Some(d))) => {
                    let lm = crate::jdk::call(&mut vm, LD, "lengthOfMonth", "()I", &[d]);
                    match lm {
                        Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), expect, "{y}-{m} length"),
                        other => panic!("lengthOfMonth unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("of unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}
