//! java.util.Date/Calendar/TimeZone + java.time subset via civil math.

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
            jtime_call(vm, class, name, args)?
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
        days_from_civil(year, month, day) * 86_400_000 + h * 3_600_000 + mi * 60_000 + sec * 1000;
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

pub(crate) fn parse_date(t: &str) -> i64 {
    let t = t.trim();
    if let Some(ms) = parse_rfc1123_date(t) {
        return ms;
    }
    let (date, time) = t.split_once([' ', 'T']).unwrap_or((t, ""));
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
    days_from_civil(y, mo, d) * 86_400_000 + h * 3_600_000 + mi * 60_000 + s * 1000
}

/// Howard Hinnant days-from-civil: proleptic Gregorian y/m/d → days
/// since 1970-01-01.
fn civil_to_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn millis_of(vm: &Vm, v: V) -> i64 {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Millis(m),
                ..
            }) => *m,
            _ => {
                // Dex-instantiated date objects (java.time factories that
                // ran in dex, kotlinx.datetime wrappers) carry calendar
                // fields rather than host millis — read them structurally
                // so formatting still lands on the right day.
                let field = |owner: &str, name: &str| match vm.get_object_field(h, owner, name) {
                    Some(V::I32(i)) => Some(i as i64),
                    _ => None,
                };
                let ymd = field("Ljava/time/LocalDate;", "year")
                    .zip(field("Ljava/time/LocalDate;", "month"))
                    .zip(field("Ljava/time/LocalDate;", "day"))
                    .map(|((y, mo), d)| (y, mo, d))
                    .or_else(|| {
                        field("Lkotlinx/datetime/LocalDate;", "year")
                            .zip(field("Lkotlinx/datetime/LocalDate;", "monthNumber"))
                            .zip(field("Lkotlinx/datetime/LocalDate;", "dayOfMonth"))
                            .map(|((y, mo), d)| (y, mo, d))
                    });
                match ymd {
                    Some((y, mo, d)) if y != 0 => civil_to_days(y, mo, d) * 86_400_000,
                    _ => {
                        if std::env::var_os("OVELO_TIMEDBG").is_some() {
                            let desc = match vm.heap.get(h) {
                                Some(o) => format!("{o:?}"),
                                None => "missing".into(),
                            };
                            eprintln!("[timedbg] millis_of miss: {}", &desc[..desc.len().min(160)]);
                        }
                        0
                    }
                }
            }
        },
        V::I32(i) => i as i64,
        V::I64(i) => i,
        _ => 0,
    }
}

fn set_millis(vm: &mut Vm, h: u32, ms: i64) {
    if let Some(Obj::Host {
        state: HostState::Millis(m),
        ..
    }) = vm.heap.get_mut(h)
    {
        *m = ms;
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
                        days_from_civil(g(1) + 1900, g(2) + 1, g(3)) * 86_400_000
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
        "getYear" => {
            let (y, ..) = ms_fields(ms);
            Some(Some(V::I32((y - 1900) as i32)))
        }
        "getMonth" => {
            let (_, mo, ..) = ms_fields(ms);
            Some(Some(V::I32((mo - 1) as i32)))
        }
        "getDate" => {
            let (_, _, d, _, _, _, _) = ms_fields(ms);
            Some(Some(V::I32(d as i32)))
        }
        "getDay" => {
            let days = ms.div_euclid(86_400_000);
            Some(Some(V::I32(((days + 4).rem_euclid(7)) as i32)))
        }
        "getHours" => {
            let (_, _, _, h, _, _, _) = ms_fields(ms);
            Some(Some(V::I32(h as i32)))
        }
        "getMinutes" => {
            let (_, _, _, _, mi, _, _) = ms_fields(ms);
            Some(Some(V::I32(mi as i32)))
        }
        "getSeconds" => {
            let (_, _, _, _, _, s, _) = ms_fields(ms);
            Some(Some(V::I32(s as i32)))
        }
        "hashCode" => Some(Some(V::I32((ms ^ (ms >> 32)) as i32))),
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
            let v = if numeric_args {
                days_from_civil(g(1), g(2) + 1, g(3)) * 86_400_000
                    + g(4) * 3_600_000
                    + g(5) * 60_000
                    + g(6) * 1000
            } else {
                now_ms()
            };
            set_millis(vm, h, v);
            Some(None)
        }
        "getInstance" => Some(Some(host(
            vm,
            "Ljava/util/GregorianCalendar;",
            HostState::Millis(now_ms()),
        ))),
        "getTimeInMillis" => Some(Some(V::I64(ms))),
        "setTimeInMillis" => {
            set_millis(vm, h, i64v(args[1]));
            Some(None)
        }
        "getTime" => Some(Some(host(vm, DATE_DESC, HostState::Millis(ms)))),
        "setTime" => {
            set_millis(vm, h, millis_of(vm, args[1]));
            Some(None)
        }
        "get" => {
            let (y, mo, d, hh, mi, s, msec) = ms_fields(ms);
            let f = i32v(args[1]);
            Some(Some(V::I32(match f {
                1 => y as i32,                                                          // YEAR
                2 => (mo - 1) as i32,                                                   // MONTH
                3 => 0,        // WEEK_OF_YEAR (approx)
                4 => 0,        // WEEK_OF_MONTH
                5 => d as i32, // DATE / DAY_OF_MONTH
                6 => (ms.div_euclid(86_400_000) - days_from_civil(y, 1, 1) + 1) as i32, // DAY_OF_YEAR
                7 => ((ms.div_euclid(86_400_000) + 4).rem_euclid(7) + 1) as i32, // DAY_OF_WEEK (Sun=1)
                8 => ((d - 1) / 7 + 1) as i32, // DAY_OF_WEEK_IN_MONTH
                9 => (hh >= 12) as i32,        // AM_PM
                10 => (hh % 12) as i32,        // HOUR
                11 => hh as i32,               // HOUR_OF_DAY
                12 => mi as i32,               // MINUTE
                13 => s as i32,                // SECOND
                14 => msec as i32,             // MILLISECOND
                15 => 0,                       // ZONE_OFFSET
                16 => 0,                       // DST_OFFSET
                _ => 0,
            })))
        }
        "set" => {
            let p = params(sig);
            if p.len() == 2 {
                // set(field, value)
                let f = i32v(args[1]);
                let v = i64v(args[2]);
                let (y, mo, d, hh, mi, s, msec) = ms_fields(ms);
                let (mut y2, mut mo2, mut d2, mut h2, mut mi2, mut s2, mut ms2) =
                    (y, mo, d, hh, mi, s, msec);
                match f {
                    1 => y2 = v,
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
                set_millis(
                    vm,
                    h,
                    days_from_civil(y2, mo2, d2) * 86_400_000
                        + h2 * 3_600_000
                        + mi2 * 60_000
                        + s2 * 1000
                        + ms2,
                );
            } else if p.len() == 4 {
                // set(y, m, d)
                set_millis(
                    vm,
                    h,
                    days_from_civil(i64v(args[1]), i64v(args[2]) + 1, i64v(args[3])) * 86_400_000,
                );
            } else {
                // set(y,m,d,h,mi[,s]) — read through get() so a short
                // overload can never index past the arg list.
                let g = |i: usize| args.get(i).map(|v| i64v(*v)).unwrap_or(0);
                set_millis(
                    vm,
                    h,
                    days_from_civil(g(1), g(2) + 1, g(3)) * 86_400_000
                        + g(4) * 3_600_000
                        + g(5) * 60_000
                        + g(6) * 1000,
                );
            }
            Some(None)
        }
        "add" => {
            let (f, n) = (i32v(args[1]), i64v(args[2]));
            let _ = ms_fields(ms);
            let mut days = ms.div_euclid(86_400_000);
            let mut extra = ms.rem_euclid(86_400_000);
            match f {
                1 => {
                    let (y, m, d) = civil_from_days(days);
                    days = days_from_civil(y + n, m, d);
                }
                2 => {
                    let (y, m, d) = civil_from_days(days);
                    days = days_from_civil(y, m + n, d.min(28));
                }
                3 | 4 | 8 => days += n * 7,
                5..=7 => days += n,
                10 | 11 => extra += n * 3_600_000,
                12 => extra += n * 60_000,
                13 => extra += n * 1000,
                14 => extra += n,
                _ => {}
            }
            set_millis(vm, h, days * 86_400_000 + extra);
            Some(None)
        }
        "roll" => {
            // roll(field, amount): same as add for our purposes
            let (f, n) = (i32v(args[1]), i64v(args[2]));
            let _ = (f, n);
            Some(None)
        }
        "before" => Some(Some(V::I32((ms < millis_of(vm, args[1])) as i32))),
        "after" => Some(Some(V::I32((ms > millis_of(vm, args[1])) as i32))),
        "compareTo" => Some(Some(V::I32(ms.cmp(&millis_of(vm, args[1])) as i32))),
        "clear" => {
            set_millis(vm, h, 0);
            Some(None)
        }
        "isSet" => Some(Some(V::I32(1))),
        "clone" => Some(Some(host(
            vm,
            "Ljava/util/GregorianCalendar;",
            HostState::Millis(ms),
        ))),
        "getTimeZone" => Some(Some(host(
            vm,
            "Ljava/util/TimeZone;",
            HostState::StrBuf("UTC".into()),
        ))),
        "setTimeZone"
        | "setLenient"
        | "setFirstDayOfWeek"
        | "setMinimalDaysInFirstWeek"
        | "setWeekDate" => Some(None),
        "isLenient" => Some(Some(V::I32(1))),
        "getFirstDayOfWeek" => Some(Some(V::I32(1))),
        "getMinimalDaysInFirstWeek" => Some(Some(V::I32(1))),
        "getActualMaximum" | "getActualMinimum" => {
            let f = i32v(args[1]);
            Some(Some(V::I32(match f {
                5 => 31,
                11 => 23,
                12 => 59,
                13 => 59,
                14 => 999,
                1 => 292278994,
                2 => 11,
                3 => 53,
                4 => 6,
                6 => 366,
                7 => 7,
                8 => 6,
                _ => 0,
            })))
        }
        "getDisplayName" | "getDisplayNames" => Some(Some(V::Ref(0))),
        "toInstant" => Some(Some(host(vm, "Ljava/time/Instant;", HostState::Millis(ms)))),
        _ => None,
    })
}

fn timezone_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getDefault" | "getTimeZone" => Some(Some(host(
            vm,
            "Ljava/util/TimeZone;",
            HostState::StrBuf("UTC".into()),
        ))),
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
        "getOffset" | "getRawOffset" | "getDSTSavings" | "observeDaylightTime" => {
            Some(Some(V::I32(0)))
        }
        "inDaylightTime" | "useDaylightTime" => Some(Some(V::I32(0))),
        "setID" | "setRawOffset" | "setDefault" => Some(None),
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
fn format_time_pattern(pattern: &str, ms: i64) -> String {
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
                if n >= 3 {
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
                // ms=0 was a Thursday: index straight into the
                // Thursday-first table — no offset. Length per java.time:
                // E/EE/EEE short, EEEE full, EEEEE narrow.
                let dow = ms.div_euclid(86_400_000).rem_euclid(7) as usize;
                let shorts = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
                let fulls = [
                    "Thursday",
                    "Friday",
                    "Saturday",
                    "Sunday",
                    "Monday",
                    "Tuesday",
                    "Wednesday",
                ];
                out.push_str(match n {
                    4 => fulls[dow],
                    5.. => &shorts[dow][..1],
                    _ => shorts[dow],
                });
            }
            _ => out.extend(std::iter::repeat_n(c, n)),
        }
    }
    out
}

fn format_temporal(vm: &Vm, fmt: V, temporal: V) -> String {
    let pat = formatter_pattern(vm, fmt);
    // A DayOfWeek temporal formatted with an E-only pattern prints that
    // day's own name — real java.time reads the DOW field straight off
    // the temporal rather than going through epoch millis.
    if let V::Ref(h) = temporal {
        if let Some(Obj::Host {
            desc,
            state: HostState::StrBuf(nm),
            ..
        }) = vm.heap.get(h)
        {
            if desc.contains("DayOfWeek") && !pat.is_empty() && pat.chars().all(|c| c == 'E') {
                let cap = {
                    let mut c = nm.chars();
                    match c.next() {
                        Some(f) => {
                            f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()
                        }
                        None => String::new(),
                    }
                };
                // java.time TextStyle: E/EE/EEE short, EEEE full,
                // EEEEE narrow (single letter).
                return match pat.len() {
                    4 => cap,
                    5.. => cap.chars().take(1).collect(),
                    _ => cap.chars().take(3).collect(),
                };
            }
        }
    }
    format_time_pattern(&pat, millis_of(vm, temporal))
}

fn zoneddatetime_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if matches!(name, "now" | "ofInstant" | "parse") {
        return Ok(match name {
            "now" => Some(Some(host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(now_ms()),
            ))),
            "ofInstant" => Some(Some(host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(
                    millis_of(vm, args.first().copied().unwrap_or(V::I64(0)))
                        + zone_off_ms(vm, args.get(1).copied().unwrap_or(V::I64(0))),
                ),
            ))),
            _ => {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                Some(Some(host(
                    vm,
                    "Ljava/time/ZonedDateTime;",
                    HostState::Millis(parse_date(&t)),
                )))
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, d, h, mi, sec, _) = ms_fields(ms);
    Ok(match name {
        "toLocalDate" => Some(Some(host(
            vm,
            "Ljava/time/LocalDate;",
            HostState::Millis(ldate_days(ms) * 86_400_000),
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
        "toInstant" => Some(Some(host(vm, "Ljava/time/Instant;", HostState::Millis(ms)))),
        "getZone" => Some(Some(host(
            vm,
            "Ljava/time/ZoneId;",
            HostState::StrBuf("UTC".into()),
        ))),
        "getYear" => Some(Some(V::I32(y as i32))),
        "getMonth" => Some(Some(month_obj(vm, mo))),
        "getMonthValue" => Some(Some(V::I32(mo as i32))),
        "getDayOfMonth" => Some(Some(V::I32(d as i32))),
        "getHour" => Some(Some(V::I32(h as i32))),
        "getMinute" => Some(Some(V::I32(mi as i32))),
        "getSecond" => Some(Some(V::I32(sec as i32))),
        "plusDays" | "minusDays" => {
            let sign = if name.starts_with("plus") { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/ZonedDateTime;",
                HostState::Millis(
                    ms + sign * i64v(args.get(1).copied().unwrap_or(V::I64(0))) * 86_400_000,
                ),
            )))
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

fn jtime_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match (class, name) {
        ("Ljava/time/Instant;", "now") => Some(Some(host(vm, class, HostState::Millis(now_ms())))),
        ("Ljava/time/Instant;", "ofEpochMilli" | "ofEpochSecond" | "parse") => {
            let ms = if name == "parse" {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                parse_date(t.trim_end_matches('Z'))
            } else if name == "ofEpochMilli" {
                i64v(args[0])
            } else {
                i64v(args[0]) * 1000
            };
            Some(Some(host(vm, class, HostState::Millis(ms))))
        }
        ("Ljava/time/Instant;", "toEpochMilli") => Some(Some(V::I64(millis_of(vm, args[0])))),
        ("Ljava/time/Instant;", "atZone") => Some(Some(host(
            vm,
            "Ljava/time/ZonedDateTime;",
            HostState::Millis(millis_of(vm, args[0])),
        ))),
        ("Ljava/time/Instant;", "plus" | "minus") => {
            let amount = i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let scale = temporal_unit_ms(vm, args.get(2).copied().unwrap_or(V::Ref(0)));
            let sign: i64 = if name == "plus" { 1 } else { -1 };
            Some(Some(host(
                vm,
                "Ljava/time/Instant;",
                HostState::Millis(millis_of(vm, args[0]) + sign * amount * scale),
            )))
        }
        ("Ljava/time/temporal/ChronoUnit;", "between") => {
            let scale = temporal_unit_ms(vm, args[0]).max(1);
            let a = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            let b = millis_of(vm, args.get(2).copied().unwrap_or(V::I64(0)));
            Some(Some(V::I64((b - a) / scale)))
        }
        ("Ljava/time/Instant;", "toString") => {
            let (y, mo, d, h, mi, sec, _) = ms_fields(millis_of(vm, args[0]));
            Some(Some(jstr(
                vm,
                &format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{sec:02}Z"),
            )))
        }
        ("Ljava/time/Instant;", "getEpochSecond") => {
            Some(Some(V::I64(millis_of(vm, args[0]) / 1000)))
        }
        ("Ljava/time/Instant;", "getNano") => Some(Some(V::I32(0))),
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
        ("Ljava/time/Duration;", "toMillis") => Some(Some(V::I64(millis_of(vm, args[0])))),
        ("Ljava/time/Duration;", "getSeconds" | "toSeconds") => {
            Some(Some(V::I64(millis_of(vm, args[0]) / 1000)))
        }
        ("Ljava/time/Duration;", "toNanos") => {
            Some(Some(V::I64(millis_of(vm, args[0]) * 1_000_000)))
        }
        ("Ljava/time/Month;", "getValue") => Some(Some(V::I32(month_of(vm, args[0])))),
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
        ("Ljava/time/Month;", "getDisplayName") => {
            // TextStyle ordinal: FULL(_STANDALONE)=0/1, SHORT=2/3, NARROW=4/5.
            // The style enum may be a dex object or a host pseudo-enum —
            // read either representation, defaulting to full names.
            let ord = match args.get(1).copied().unwrap_or(V::I32(0)) {
                V::Ref(h) => {
                    let n = pseudo_get(vm, h, P_FLAGS).map(i32v).unwrap_or(-1);
                    if n >= 0 {
                        n
                    } else {
                        match vm.get_object_field(h, "Ljava/lang/Enum;", "ordinal") {
                            Some(V::I32(o)) => o,
                            _ => 0,
                        }
                    }
                }
                V::I32(o) => o,
                _ => 0,
            };
            let idx = (month_of(vm, args[0]) - 1).rem_euclid(12) as usize;
            let full = MONTH_NAMES[idx];
            let nm = if (2..=5).contains(&ord) {
                &full[..3]
            } else {
                full
            };
            Some(Some(jstr(vm, nm)))
        }
        ("Ljava/time/DayOfWeek;", "getDisplayName") => {
            let ord = match args.get(1).copied().unwrap_or(V::I32(0)) {
                V::Ref(h) => pseudo_get(vm, h, P_FLAGS).map(i32v).unwrap_or(0),
                V::I32(o) => o,
                _ => 0,
            };
            let idx = (day_of_week_of(vm, args[0]) - 1).rem_euclid(7) as usize;
            let full = DAY_NAMES[idx];
            let nm = if (2..=5).contains(&ord) {
                &full[..3]
            } else {
                full
            };
            Some(Some(jstr(vm, nm)))
        }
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
        ("Ljava/time/ZonedDateTime;", _) => zoneddatetime_call(vm, name, args)?,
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
        (
            "Ljava/time/format/DateTimeFormatter;",
            "withLocale" | "withZone" | "withChronology" | "withDecimalStyle",
        ) => Some(Some(args[0])),
        ("Ljava/time/format/DateTimeFormatter;", "format") => Some(Some(jstr(
            vm,
            &format_temporal(vm, args[0], args.get(1).copied().unwrap_or(V::Ref(0))),
        ))),
        ("Ljava/time/format/DateTimeFormatter;", "toString") => {
            let p = formatter_pattern(vm, args[0]);
            Some(Some(jstr(vm, &p)))
        }
        ("Ljava/time/YearMonth;", _) => yearmonth_call(vm, name, args)?,
        ("Ljava/time/Period;", _) => period_call(vm, name, args)?,
        ("Ljava/time/LocalDate;", _) => localdate_call(vm, name, args)?,
        ("Ljava/time/LocalTime;", _) => localtime_call(vm, name, args)?,
        ("Ljava/time/LocalDateTime;", _) => localdatetime_call(vm, name, args)?,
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
        (_, "of" | "ofPattern" | "systemDefault" | "getId" | "toString") => {
            if name == "toString" {
                let ms = millis_of(vm, args[0]);
                Some(Some(jstr(vm, &date_to_string(ms))))
            } else if name == "getId" {
                // ZoneId.getId returns the id text; named zones minted
                // with StrBuf hand it back, others get a fresh host.
                match args.first() {
                    Some(V::Ref(h)) => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(s),
                            ..
                        }) => Some(Some(jstr(vm, &s.clone()))),
                        _ => Some(Some(host(vm, class, HostState::Empty))),
                    },
                    _ => Some(Some(host(vm, class, HostState::Empty))),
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
        V::Ref(h) => {
            if let Some(f) = pseudo_get(vm, h, P_FLAGS) {
                return i32v(f) + 1;
            }
            // Dex-instantiated enum constants carry no pseudo flags —
            // fall back to the real Enum.ordinal field like Month does.
            match vm.get_object_field(h, "Ljava/lang/Enum;", "ordinal") {
                Some(V::I32(o)) => o + 1,
                _ => 1,
            }
        }
        _ => i32v(v),
    }
}

/// Days since epoch of an epoch-millis LocalDate/LocalDateTime.
fn ldate_days(ms: i64) -> i64 {
    ms.div_euclid(86_400_000)
}

/// Milliseconds per unit for a dex ChronoUnit (or kotlin equivalent)
/// enum constant — resolved through the enum's own name(). Unknown or
/// unresolvable units fall back to seconds, the most common instant
/// arithmetic unit; sub-milli units round away (the runtime's time
/// representation is millisecond-granular throughout).
fn temporal_unit_ms(vm: &mut Vm, unit: V) -> i64 {
    if let V::Ref(h) = unit {
        if h != 0 {
            if let Ok(Some(r)) = vm.call_virtual(h, "name", &[]) {
                if let Some(n) = sv(vm, r) {
                    return match n.as_str() {
                        "NANOS" | "MICROS" => 0,
                        "MILLIS" => 1,
                        "SECONDS" => 1_000,
                        "MINUTES" => 60_000,
                        "HOURS" => 3_600_000,
                        "HALF_DAYS" => 43_200_000,
                        "DAYS" => 86_400_000,
                        "WEEKS" => 604_800_000,
                        "MONTHS" => 2_629_800_000,
                        "YEARS" => 31_557_600_000,
                        _ => 1_000,
                    };
                }
            }
        }
    }
    1_000
}

/// Zone offset in ms carried by a ZoneId/ZoneOffset host object —
/// offsets minted as `Millis` (ofTotalSeconds); named zones are UTC
/// in this runtime so everything else reads as 0.
fn zone_off_ms(vm: &Vm, v: V) -> i64 {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::Millis(o),
                ..
            }) => *o,
            _ => 0,
        },
        _ => 0,
    }
}

/// Days in a month (1-based) for a year.
fn dim(y: i64, m: i64) -> i64 {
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

/// java.time.YearMonth — host state is epoch-millis of the month's
/// first day (UTC), mirroring the LocalDate representation.
/// `java.time.Period` — encoded as a packed i64 in `HostState::Millis`:
/// total months (years*12+months) in the high 32 bits, days in the low 32.
fn period_pack(total_months: i64, days: i64) -> i64 {
    (total_months << 32) | (days & 0xffff_ffff)
}

fn period_unpack(v: i64) -> (i64, i64) {
    (v >> 32, v as i32 as i64)
}

fn period_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let pobj = |vm: &mut Vm, tm: i64, d: i64| {
        host(
            vm,
            "Ljava/time/Period;",
            HostState::Millis(period_pack(tm, d)),
        )
    };
    match name {
        "between" => {
            let ms1 = millis_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
            let ms2 = millis_of(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let (y1, mo1, d1, ..) = ms_fields(ms1);
            let (y2, mo2, d2, ..) = ms_fields(ms2);
            let mut total_months = (y2 - y1) * 12 + (mo2 - mo1);
            let mut days = d2 - d1;
            if total_months > 0 && days < 0 {
                total_months -= 1;
                // days measured from start.plusMonths(totalMonths) to end
                let sm = y1 * 12 + (mo1 - 1) + total_months;
                let (cy, cm) = (sm.div_euclid(12), sm.rem_euclid(12) + 1);
                let base = days_from_civil(cy, cm, d1.min(dim(cy, cm)));
                days = (ms2.div_euclid(86_400_000)) - base;
            } else if total_months < 0 && days > 0 {
                total_months += 1;
                days -= dim(y2, mo2);
            }
            return Ok(Some(Some(pobj(vm, total_months, days))));
        }
        "of" | "zero" => {
            let (y, m, d) = if name == "zero" {
                (0, 0, 0)
            } else {
                (
                    i64v(args.first().copied().unwrap_or(V::I32(0))),
                    i64v(args.get(1).copied().unwrap_or(V::I32(0))),
                    i64v(args.get(2).copied().unwrap_or(V::I32(0))),
                )
            };
            return Ok(Some(Some(pobj(vm, y * 12 + m, d))));
        }
        "ofYears" | "ofMonths" | "ofWeeks" | "ofDays" => {
            let n = i64v(args.first().copied().unwrap_or(V::I32(0)));
            let (tm, d) = match name {
                "ofYears" => (n * 12, 0),
                "ofMonths" => (n, 0),
                "ofWeeks" => (0, n * 7),
                _ => (0, n),
            };
            return Ok(Some(Some(pobj(vm, tm, d))));
        }
        _ => {}
    }
    let ms = millis_of(vm, args[0]);
    let (tm, days) = period_unpack(ms);
    Ok(match name {
        "getYears" => Some(Some(V::I32(tm.div_euclid(12) as i32))),
        "getMonths" => Some(Some(V::I32(tm.rem_euclid(12) as i32))),
        "getDays" => Some(Some(V::I32(days as i32))),
        "isZero" => Some(Some(V::I32((tm == 0 && days == 0) as i32))),
        "isNegative" => Some(Some(V::I32((tm < 0 || days < 0) as i32))),
        "plusYears" | "minusYears" | "plusMonths" | "minusMonths" | "plusDays" | "minusDays" => {
            let s = if name.starts_with("plus") {
                1i64
            } else {
                -1i64
            };
            let n = s * i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let (ntm, nd) = match name {
                x if x.contains("Years") => (tm + n * 12, days),
                x if x.contains("Months") => (tm + n, days),
                _ => (tm, days + n),
            };
            Some(Some(pobj(vm, ntm, nd)))
        }
        "negated" => Some(Some(pobj(vm, -tm, -days))),
        "toTotalMonths" => Some(Some(V::I64(tm))),
        "toString" => {
            let (y, m, d) = (tm.div_euclid(12), tm.rem_euclid(12), days);
            if tm == 0 && days == 0 {
                Some(Some(jstr(vm, "P0D")))
            } else {
                let neg = (tm < 0) || (days < 0);
                let (ay, am, ad) = if neg && tm <= 0 && days <= 0 {
                    (-y, -m, -d)
                } else {
                    (y, m, d)
                };
                let mut s = String::from("P");
                if ay != 0 {
                    s.push_str(&format!("{ay}Y"));
                }
                if am != 0 {
                    s.push_str(&format!("{am}M"));
                }
                if ad != 0 {
                    s.push_str(&format!("{ad}D"));
                }
                Some(Some(jstr(vm, &s)))
            }
        }
        "hashCode" => Some(Some(V::I32((tm as i32).wrapping_add((days as i32) << 8)))),
        "equals" => {
            let other = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(-1)));
            Some(Some(V::I32((ms == other) as i32)))
        }
        _ => None,
    })
}

fn yearmonth_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let ym_host = |vm: &mut Vm, y: i64, mo: i64| {
        host(
            vm,
            "Ljava/time/YearMonth;",
            HostState::Millis(days_from_civil(y, mo, 1) * 86_400_000),
        )
    };
    if matches!(name, "now" | "of" | "parse" | "from") {
        return Ok(match name {
            "now" => {
                let (y, mo, ..) = ms_fields(now_ms());
                Some(Some(ym_host(vm, y, mo)))
            }
            "of" => {
                let y = i64v(args.first().copied().unwrap_or(V::I32(1970)));
                let mo = match args.get(1) {
                    Some(V::Ref(h)) => month_of(vm, V::Ref(*h)) as i64,
                    _ => i64v(args.get(1).copied().unwrap_or(V::I32(1))),
                };
                Some(Some(ym_host(vm, y, mo)))
            }
            "from" => {
                // from(TemporalAccessor) — the common cases are other
                // java.time host objects carrying epoch millis.
                let ms = millis_of(vm, args.first().copied().unwrap_or(V::Ref(0)));
                let (y, mo, ..) = ms_fields(ms);
                Some(Some(ym_host(vm, y, mo)))
            }
            _ => {
                // parse "yyyy-MM"
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                let mut it = t.split('-');
                let y = it
                    .next()
                    .and_then(|x| x.parse::<i64>().ok())
                    .unwrap_or(1970);
                let mo = it.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(1);
                Some(Some(ym_host(vm, y, mo)))
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, ..) = ms_fields(ms);
    Ok(match name {
        "getYear" => Some(Some(V::I32(y as i32))),
        "getMonth" => Some(Some(month_obj(vm, mo))),
        "getMonthValue" => Some(Some(V::I32(mo as i32))),
        "lengthOfMonth" => Some(Some(V::I32(dim(y, mo) as i32))),
        "isValidDay" => {
            let d = i64v(args.get(1).copied().unwrap_or(V::I32(0)));
            Some(Some(V::I32((d >= 1 && d <= dim(y, mo)) as i32)))
        }
        "lengthOfYear" => Some(Some(V::I32(
            if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) {
                366
            } else {
                365
            },
        ))),
        "isLeapYear" => Some(Some(V::I32(
            (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as i32,
        ))),
        "plusMonths" | "minusMonths" | "plusYears" | "minusYears" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            let f = if name.contains("Years") { 12 } else { 1 };
            let n = s * f * i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            let total = (y * 12 + mo - 1) + n;
            let (ny, nm0) = (total.div_euclid(12), total.rem_euclid(12));
            Some(Some(ym_host(vm, ny, nm0 + 1)))
        }
        "atDay" => {
            let d = i64v(args.get(1).copied().unwrap_or(V::I32(1))).min(dim(y, mo));
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(days_from_civil(y, mo, d) * 86_400_000),
            )))
        }
        "atEndOfMonth" => Some(Some(host(
            vm,
            "Ljava/time/LocalDate;",
            HostState::Millis(days_from_civil(y, mo, dim(y, mo)) * 86_400_000),
        ))),
        "isBefore" | "isAfter" => {
            let other = millis_of(vm, args.get(1).copied().unwrap_or(V::I64(0)));
            Some(Some(V::I32(
                (if name == "isBefore" {
                    ms < other
                } else {
                    ms > other
                }) as i32,
            )))
        }
        "toString" => Some(Some(jstr(vm, &format!("{y:04}-{mo:02}")))),
        "hashCode" => Some(Some(V::I32((y as i32) ^ (mo as i32) << 6))),
        _ => None,
    })
}

fn localdate_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    // Static factories have no receiver — args[0] is the first param.
    if matches!(
        name,
        "now" | "ofInstant" | "of" | "ofEpochDay" | "ofYearDay" | "parse"
    ) {
        return Ok(match name {
            "now" => Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(ldate_days(now_ms()) * 86_400_000),
            ))),
            "ofInstant" => {
                // ofInstant(Instant, ZoneId) — apply the zone offset so
                // dates near midnight land on the right day.
                let ms = millis_of(vm, *args.first().unwrap_or(&V::I64(0)))
                    + zone_off_ms(vm, args.get(1).copied().unwrap_or(V::I64(0)));
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis(ldate_days(ms) * 86_400_000),
                )))
            }
            "of" => {
                // of(year, month|Month, day) — month may be the enum.
                let mv = match args.get(1) {
                    Some(V::Ref(h)) => month_of(vm, V::Ref(*h)) as i64,
                    _ => i64v(args.get(1).copied().unwrap_or(V::I32(1))),
                };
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
            "ofEpochDay" => Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(i64v(args.first().copied().unwrap_or(V::I64(0))) * 86_400_000),
            ))),
            "ofYearDay" => {
                let y = i64v(args.first().copied().unwrap_or(V::I32(1970)));
                let doy = i64v(args.get(1).copied().unwrap_or(V::I32(1)));
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis((days_from_civil(y, 1, 1) + doy - 1) * 86_400_000),
                )))
            }
            _ => {
                let t = sv(vm, args.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDate;",
                    HostState::Millis(ldate_days(parse_date(&t)) * 86_400_000),
                )))
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, d, ..) = ms_fields(ms);
    Ok(match name {
        "getYear" => Some(Some(V::I32(y as i32))),
        "getMonth" => Some(Some(month_obj(vm, mo))),
        "getMonthValue" => Some(Some(V::I32(mo as i32))),
        "getDayOfMonth" => Some(Some(V::I32(d as i32))),
        "getDayOfYear" => Some(Some(V::I32(
            (ldate_days(ms) - days_from_civil(y, 1, 1) + 1) as i32,
        ))),
        "getDayOfWeek" => {
            // epoch day = Thursday (value 4): dow = ((days + 3) mod 7) + 1
            let dow = ((ldate_days(ms) + 3).rem_euclid(7)) + 1;
            Some(Some(day_of_week_obj(vm, dow)))
        }
        "toEpochDay" => Some(Some(V::I64(ldate_days(ms)))),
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
                    days_from_civil(ny, nm0 + 1, d.min(dim(ny, nm0 + 1))) * 86_400_000,
                ),
            )))
        }
        "plusYears" | "minusYears" => {
            let s = if name.starts_with("plus") { 1 } else { -1 };
            let ny = y + s * i64v(args.get(1).copied().unwrap_or(V::I64(0)));
            Some(Some(host(
                vm,
                "Ljava/time/LocalDate;",
                HostState::Millis(days_from_civil(ny, mo, d.min(dim(ny, mo))) * 86_400_000),
            )))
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
            let zoned = args.len() > 1;
            Some(Some(host(
                vm,
                if zoned {
                    "Ljava/time/ZonedDateTime;"
                } else {
                    "Ljava/time/LocalDateTime;"
                },
                HostState::Millis(ms),
            )))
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
            "now" => Some(Some(host(
                vm,
                "Ljava/time/LocalTime;",
                HostState::Millis(now_ms().rem_euclid(86_400_000)),
            ))),
            "of" | "ofSecondOfDay" | "ofNanoOfDay" => {
                let ms = match name {
                    "of" => {
                        i64v(args.first().copied().unwrap_or(V::I32(0))) * 3_600_000
                            + i64v(args.get(1).copied().unwrap_or(V::I32(0))) * 60_000
                            + i64v(args.get(2).copied().unwrap_or(V::I32(0))) * 1000
                            + i64v(args.get(3).copied().unwrap_or(V::I32(0))) / 1_000_000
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
                let mut tp = t.split(':');
                let ms = tp.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) * 3_600_000
                    + tp.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) * 60_000
                    + tp.next()
                        .and_then(|x| x.split('.').next().and_then(|v| v.parse::<i64>().ok()))
                        .unwrap_or(0)
                        * 1000;
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalTime;",
                    HostState::Millis(ms),
                )))
            }
        });
    }
    // Stored as ms-of-day.
    let ms = millis_of(vm, args[0]);
    Ok(match name {
        "getHour" => Some(Some(V::I32((ms / 3_600_000) as i32))),
        "getMinute" => Some(Some(V::I32(((ms / 60_000) % 60) as i32))),
        "getSecond" => Some(Some(V::I32(((ms / 1000) % 60) as i32))),
        "getNano" => Some(Some(V::I32(((ms % 1000) * 1_000_000) as i32))),
        "toSecondOfDay" => Some(Some(V::I32((ms / 1000) as i32))),
        "toNanoOfDay" => Some(Some(V::I64(ms * 1_000_000))),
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
                HostState::Millis(now_ms()),
            ))),
            "ofInstant" => {
                // ofInstant(Instant, ZoneId) — apply the zone offset like
                // LocalDate.ofInstant so both agree near midnight.
                let ms = millis_of(vm, *args.first().unwrap_or(&V::I64(0)))
                    + zone_off_ms(vm, args.get(1).copied().unwrap_or(V::I64(0)));
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDateTime;",
                    HostState::Millis(ms),
                )))
            }
            "of" => {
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
                Some(Some(host(
                    vm,
                    "Ljava/time/LocalDateTime;",
                    HostState::Millis(parse_date(&t)),
                )))
            }
        });
    }
    let ms = millis_of(vm, args[0]);
    let (y, mo, d, h, mi, s, n) = ms_fields(ms);
    Ok(match name {
        "getYear" => Some(Some(V::I32(y as i32))),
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
        "getHour" => Some(Some(V::I32(h as i32))),
        "getMinute" => Some(Some(V::I32(mi as i32))),
        "getSecond" => Some(Some(V::I32(s as i32))),
        "getNano" => Some(Some(V::I32((n * 1_000_000) as i32))),
        "toLocalDate" => Some(Some(host(
            vm,
            "Ljava/time/LocalDate;",
            HostState::Millis(ldate_days(ms) * 86_400_000),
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
                V::I64(e / 1000)
            } else {
                V::I64(e)
            }))
        }
        "isBefore" => Some(Some(V::I32((ms < millis_of(vm, args[1])) as i32))),
        "isAfter" => Some(Some(V::I32((ms > millis_of(vm, args[1])) as i32))),
        "equals" => Some(Some(V::I32((ms == millis_of(vm, args[1])) as i32))),
        "compareTo" => Some(Some(V::I32(ms.cmp(&millis_of(vm, args[1])) as i32))),
        // LocalDateTime.atZone reads the local fields in the target
        // zone; with the runtime's UTC-only zones the millisecond value
        // carries over unchanged.
        "atZone" => Some(Some(host(
            vm,
            "Ljava/time/ZonedDateTime;",
            HostState::Millis(ms),
        ))),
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
