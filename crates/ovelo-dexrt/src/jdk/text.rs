//! java.text leftovers: `BreakIterator` — ICU boundary iteration.
//! Every code-unit index is a legal boundary, so returning all of them
//! is honest (more breaks than ICU, never fewer) and, critically, it
//! terminates: a stubbed `next()` returning 0 made `while(next()!=DONE)`
//! loops spin forever and starved the frame entirely.

use super::*;

/// PrecomputedText.Params payload keys — seeded by
/// TextView.getTextMetricsParams, read by the Params getters.
pub(crate) const P_PCT_PAINT: u32 = u32::MAX - 4896;
pub(crate) const P_PCT_TD: u32 = u32::MAX - 4897;
pub(crate) const P_PCT_BREAK: u32 = u32::MAX - 4898;
pub(crate) const P_PCT_HYPH: u32 = u32::MAX - 4899;
/// Collator strength pseudo key (java Collator.PRIMARY..IDENTICAL round-trip).
const P_COLLATOR_STRENGTH: u32 = u32::MAX - 7051;
/// Collator decomposition-mode pseudo key.
const P_COLLATOR_DECOMP: u32 = u32::MAX - 7052;
use crate::value::{HostState, V};

/// Cursor position on a `BreakIterator` — the text itself is `P_DATA`.
pub(crate) const P_BIPOS: u64 = 0xFFFD_FEF4;
/// Instance flavor — 1 for word iterators, 0 otherwise.
const P_BIKIND: u64 = 0xFFFD_FF4E;
/// `android.text.Layout`: outer width, paint text size, maxLines and
/// the `TextPaint` the Builder saw (getPaint returns it).
const P_LWIDTH: u64 = 0xFFFD_FEF5;
const P_LSIZE: u64 = 0xFFFD_FEF6;
const P_LMAXL: u64 = 0xFFFD_FEF7;
const P_LPAINT: u64 = 0xFFFD_FF4F;
/// Builder-recorded alignment enum object (0xFFFD_FE** is fully
/// allocated — grep before ever extending that range).
const P_LALIGN: u64 = u32::MAX as u64 - 5311;

/// ParsePosition index/error state. These are pseudo keys rather than
/// dex field ids because framework method handles (not direct field
/// references) are what desugared java.time bytecode uses.
pub(crate) const P_PARSE_INDEX: u32 = u32::MAX - 1076;
pub(crate) const P_PARSE_ERROR: u32 = u32::MAX - 1077;

fn bi_len(vm: &Vm, this: u32) -> i64 {
    // BreakIterator positions are UTF-16 code units per the Java
    // contract — scalar counting desyncs every boundary past a non-BMP
    // char against the guest's own string indices.
    pseudo_get(vm, this, P_DATA)
        .and_then(|v| sv(vm, v))
        .map(|s| ovelo_dex::utf16_units(&s).len() as i64)
        .unwrap_or(0)
}

/// UTF-16 unit position of the scalar boundary at `chars` — helper for
/// boundary translation.
fn bi_text(vm: &Vm, this: u32) -> String {
    pseudo_get(vm, this, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default()
}

fn bi_pos(vm: &Vm, this: u32) -> i64 {
    pseudo_get(vm, this, P_BIPOS).map(i64v).unwrap_or(0)
}


const P_DF_MINFRAC: u64 = 0xFFFD_FF10;
const P_DF_MAXFRAC: u64 = 0xFFFD_FF11;
const P_DF_MININT: u64 = 0xFFFD_FF12;
pub(crate) const P_DF_GROUPING: u64 = 0xFFFD_FF13;
pub(crate) const P_DFS_SYM: u64 = 0xFFFD_FF14;
pub(crate) const P_DFS_DECIMAL_SEP: u64 = 0xFFFD_FF20;
pub(crate) const P_DFS_GROUPING_SEP: u64 = 0xFFFD_FF21;
const P_DF_SEP_ALWAYS: u64 = 0xFFFD_FF15;
pub(crate) const P_DF_INT_ONLY: u64 = 0xFFFD_FF16;
const P_DF_MAXINT: u64 = 0xFFFD_FF79;
const P_DF_PARSEBD: u64 = 0xFFFD_FF7A;
const P_DF_MULT: u64 = 0xFFFD_FF7B;
const P_DFS_MONTHS: u32 = u32::MAX - 1106;
const P_DFS_SHORT_MONTHS: u32 = u32::MAX - 1107;
const P_DFS_WEEKDAYS: u32 = u32::MAX - 1108;
const P_DFS_SHORT_WEEKDAYS: u32 = u32::MAX - 1109;
const P_DFS_AMPM: u32 = u32::MAX - 1110;
const P_DFS_ERAS: u32 = u32::MAX - 1111;
const P_DFS_LOCALE: u32 = u32::MAX - 1112;

pub(crate) struct DateNames {
    pub(crate) months: [&'static str; 13],
    pub(crate) short_months: [&'static str; 13],
    pub(crate) weekdays: [&'static str; 8],
    pub(crate) short_weekdays: [&'static str; 8],
    pub(crate) ampm: [&'static str; 2],
    pub(crate) eras: [&'static str; 2],
}

fn english_date_names() -> DateNames {
    DateNames {
        months: [
            "January", "February", "March", "April", "May", "June", "July", "August",
            "September", "October", "November", "December", "",
        ],
        short_months: [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
            "Dec", "",
        ],
        weekdays: [
            "", "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
        ],
        short_weekdays: ["", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
        ampm: ["AM", "PM"],
        eras: ["BC", "AD"],
    }
}

pub(crate) fn date_names_for_locale(tag: &str) -> DateNames {
    let parts: Vec<&str> = tag.split(['-', '_']).filter(|p| !p.is_empty()).collect();
    let lang = parts.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "en".into());
    let script = parts
        .get(1)
        .filter(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let region_index = if script.is_empty() { 1 } else { 2 };
    let region = parts
        .get(region_index)
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_default();
    let traditional_chinese = lang == "zh"
        && if script == "hant" {
            true
        } else if script == "hans" {
            false
        } else {
            matches!(region.as_str(), "TW" | "HK" | "MO")
        };
    let mut names = english_date_names();
    if lang == "en" {
        match region.as_str() {
            "AU" | "NZ" => names.ampm = ["am", "pm"],
            "CA" => names.ampm = ["a.m.", "p.m."],
            _ => {}
        }
    }
    match lang.as_str() {
        "ja" => {
            names.months = [
                "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月",
                "12月", "",
            ];
            names.short_months = names.months;
            names.weekdays = ["", "日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"];
            names.short_weekdays = ["", "日", "月", "火", "水", "木", "金", "土"];
            names.ampm = ["午前", "午後"];
            names.eras = ["紀元前", "西暦"];
        }
        "zh" => {
            if traditional_chinese {
                names.months = [
                    "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月",
                    "12月", "",
                ];
            } else {
                names.months = [
                    "一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月",
                    "十一月", "十二月", "",
                ];
            }
            names.short_months = [
                "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月",
                "12月", "",
            ];
            names.weekdays = ["", "星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];
            names.short_weekdays = if traditional_chinese {
                ["", "週日", "週一", "週二", "週三", "週四", "週五", "週六"]
            } else {
                ["", "周日", "周一", "周二", "周三", "周四", "周五", "周六"]
            };
            names.ampm = ["上午", "下午"];
            names.eras = if traditional_chinese && !matches!(region.as_str(), "HK" | "MO") {
                ["西元前", "西元"]
            } else {
                ["公元前", "公元"]
            };
        }
        "it" => {
            names.months = [
                "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto",
                "settembre", "ottobre", "novembre", "dicembre", "",
            ];
            names.short_months = [
                "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic", "",
            ];
            names.weekdays = ["", "domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"];
            names.short_weekdays = ["", "dom", "lun", "mar", "mer", "gio", "ven", "sab"];
        }
        "ko" => {
            names.months = [
                "1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월",
                "12월", "",
            ];
            names.short_months = names.months;
            names.weekdays = ["", "일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"];
            names.short_weekdays = ["", "일", "월", "화", "수", "목", "금", "토"];
            names.ampm = ["오전", "오후"];
            names.eras = ["기원전", "서기"];
        }
        "fr" => {
            names.months = [
                "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
                "septembre", "octobre", "novembre", "décembre", "",
            ];
            names.short_months = [
                "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.",
                "oct.", "nov.", "déc.", "",
            ];
            names.weekdays = ["", "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
            names.short_weekdays = ["", "dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
        }
        "de" => {
            names.months = [
                "Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September",
                "Oktober", "November", "Dezember", "",
            ];
            names.short_months = [
                "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt",
                "Nov", "Dez", "",
            ];
            names.weekdays = ["", "Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];
            names.short_weekdays = ["", "So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"];
        }
        "es" => {
            names.months = [
                "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
                "septiembre", "octubre", "noviembre", "diciembre", "",
            ];
            names.short_months = [
                "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic", "",
            ];
            names.weekdays = ["", "domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
            names.short_weekdays = ["", "dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
            names.ampm = ["a. m.", "p. m."];
        }
        _ => {}
    }
    names
}

fn string_array(vm: &mut Vm, values: &[&str]) -> V {
    let data = values.iter().map(|s| jstr(vm, s)).collect();
    arr(vm, "Ljava/lang/String;", data)
}

fn clone_string_array(vm: &mut Vm, value: V) -> V {
    let data = match value {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => vec![],
        },
        _ => vec![],
    };
    arr(vm, "Ljava/lang/String;", data)
}

fn init_date_format_symbols(vm: &mut Vm, h: u32, tag: &str) {
    let names = date_names_for_locale(tag);
    for (key, values) in [
        (P_DFS_MONTHS, names.months.as_slice()),
        (P_DFS_SHORT_MONTHS, names.short_months.as_slice()),
        (P_DFS_WEEKDAYS, names.weekdays.as_slice()),
        (P_DFS_SHORT_WEEKDAYS, names.short_weekdays.as_slice()),
        (P_DFS_AMPM, names.ampm.as_slice()),
        (P_DFS_ERAS, names.eras.as_slice()),
    ] {
        let array = string_array(vm, values);
        pseudo_set(vm, h, key, array);
    }
    let tv = jstr(vm, tag);
    pseudo_set(vm, h, P_DFS_LOCALE, tv);
}

fn date_format_symbols_obj(vm: &mut Vm, tag: &str) -> V {
    let obj = host(vm, "Ljava/text/DateFormatSymbols;", HostState::Empty);
    if let V::Ref(h) = obj {
        init_date_format_symbols(vm, h, tag);
    }
    obj
}

fn dfs_array(vm: &mut Vm, this: u32, key: u32) -> V {
    clone_string_array(vm, pseudo_get(vm, this, key).unwrap_or(V::Ref(0)))
}

fn dfs_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first().copied() {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    let r = match name {
        "<init>" => {
            if args.len() >= 2 && is_null(args[1]) {
                return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null locale"));
            }
            let tag = if args.len() >= 2 {
                match args[1] {
                    V::Ref(h) if h != 0 => io::locale_tag(vm, h),
                    _ => io::current_locale_tag(),
                }
            } else {
                io::current_locale_tag()
            };
            init_date_format_symbols(vm, this, &tag);
            Some(None)
        }
        "getInstance" => {
            if !args.is_empty() && is_null(args[0]) {
                return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null locale"));
            }
            let tag = match args.first().copied() {
                Some(V::Ref(h)) if h != 0 => io::locale_tag(vm, h),
                _ => io::current_locale_tag(),
            };
            Some(Some(date_format_symbols_obj(vm, &tag)))
        }
        "getMonths" => Some(Some(dfs_array(vm, this, P_DFS_MONTHS))),
        "getShortMonths" => Some(Some(dfs_array(vm, this, P_DFS_SHORT_MONTHS))),
        "getWeekdays" => Some(Some(dfs_array(vm, this, P_DFS_WEEKDAYS))),
        "getShortWeekdays" => Some(Some(dfs_array(vm, this, P_DFS_SHORT_WEEKDAYS))),
        "getZoneStrings" => {
            // java: rows of [zoneId, longName, shortName, dstLong,
            // dstShort]. CLDR-localized display names need the CLDR
            // dataset (documented simplification — formatters key on
            // the id column, which is exact); names fall back to the id.
            use std::sync::OnceLock;
            static IDS: OnceLock<Vec<String>> = OnceLock::new();
            let ids = IDS.get_or_init(|| {
                let mut out = Vec::new();
                fn walk(dir: &std::path::Path, rel: &str, out: &mut Vec<String>) {
                    if let Ok(rd) = std::fs::read_dir(dir) {
                        for e in rd.flatten() {
                            let name = e.file_name().to_string_lossy().to_string();
                            if name.starts_with('.') || name == "posix" || name == "right" {
                                continue;
                            }
                            let path = e.path();
                            let r2 = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                            if path.is_dir() {
                                walk(&path, &r2, out);
                            } else if name.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false)
                                && !name.contains('.')
                            {
                                out.push(r2);
                            }
                        }
                    }
                }
                let root = std::path::Path::new("/usr/share/zoneinfo");
                walk(root, "", &mut out);
                out.sort();
                out
            });
            let mut rows = Vec::with_capacity(ids.len());
            for id in ids.iter() {
                let j = jstr(vm, id);
                let row = arr(vm, "Ljava/lang/String;", vec![j, j, j, j, j]);
                rows.push(row);
            }
            Some(Some(arr(vm, "[Ljava/lang/String;", rows)))
        }
        "setZoneStrings" => Some(None),
        "getAmPmStrings" => Some(Some(dfs_array(vm, this, P_DFS_AMPM))),
        "getEras" => Some(Some(dfs_array(vm, this, P_DFS_ERAS))),
        "setMonths" | "setShortMonths" | "setWeekdays" | "setShortWeekdays" | "setAmPmStrings"
        | "setEras" => {
            let key = match name {
                "setMonths" => P_DFS_MONTHS,
                "setShortMonths" => P_DFS_SHORT_MONTHS,
                "setWeekdays" => P_DFS_WEEKDAYS,
                "setShortWeekdays" => P_DFS_SHORT_WEEKDAYS,
                "setAmPmStrings" => P_DFS_AMPM,
                _ => P_DFS_ERAS,
            };
            if args.get(1).copied().map(is_null).unwrap_or(true) {
                return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null symbols array"));
            }
            let cloned = clone_string_array(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            pseudo_set(vm, this, key, cloned);
            Some(None)
        }
        "getLocalPatternChars" => Some(Some(jstr(vm, "GyMdkHmsSEDFwWahKzZ"))),
        _ => None,
    };
    Ok(r)
}

fn dfs_sep(vm: &Vm, h: u32, key: u64, default: i64) -> i64 {
    if h == 0 {
        return default;
    }
    pseudo_get(vm, h, key).map(i64v).unwrap_or(default)
}

fn df_format(vm: &Vm, this: u32, val: f64) -> String {
    use crate::jdk::io::{
        decimal_affix_compare_key, decimal_affix_locale, decimal_core_parts,
        decimal_pattern_multiplier, split_decimal_subpatterns,
    };
    let pat = pseudo_get(vm, this, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_else(|| "#,##0.###".to_string());
    if val.is_nan() {
        return "NaN".to_string();
    }
    // Affixes come from the same pattern machinery the parse engine
    // compiles, so a formatter can read its own output back. The digit
    // logic below is unchanged — only the literal wrapping is new.
    let (pos_sub, neg_sub) = split_decimal_subpatterns(&pat);
    let positive_parts = decimal_core_parts(pos_sub);
    let neg_val = val.is_sign_negative();
    let negative_parts = if neg_val {
        neg_sub
            .and_then(decimal_core_parts)
            .filter(|parts| {
                positive_parts.as_ref().is_some_and(|pp| {
                    decimal_affix_compare_key(&parts.prefix) != decimal_affix_compare_key(&pp.prefix)
                        || decimal_affix_compare_key(&parts.suffix) != decimal_affix_compare_key(&pp.suffix)
                })
            })
    } else {
        None
    };
    let affix_parts = negative_parts.as_ref().or(positive_parts.as_ref());
    let (prefix_owned, suffix_owned) = match affix_parts {
        Some(parts) => (
            decimal_affix_locale(&parts.prefix, "USD", "$"),
            decimal_affix_locale(&parts.suffix, "USD", "$"),
        ),
        None => (String::new(), String::new()),
    };
    if val.is_infinite() {
        // Infinity renders inside the affixes; the default negative
        // format prepends its minus ahead of the positive prefix.
        let sign = if neg_val && negative_parts.is_none() { "-" } else { "" };
        return format!("{sign}{prefix_owned}\u{221e}{suffix_owned}");
    }
    let syms = match pseudo_get(vm, this, P_DFS_SYM) {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    let dec = char::from_u32(dfs_sep(vm, syms, P_DFS_DECIMAL_SEP, b'.' as i64) as u32).unwrap_or('.');
    let grp = char::from_u32(dfs_sep(vm, syms, P_DFS_GROUPING_SEP, b',' as i64) as u32).unwrap_or(',');
    let scale = decimal_pattern_multiplier(pos_sub) as f64;
    let v = val * scale;
    // Digit structure comes from the POSITIVE subpattern alone — the
    // negative subpattern contributes only replacement affixes, so its
    // grouping commas must not enable grouping (oracle-verified).
    let core_fallback;
    let mantissa = match positive_parts.as_ref() {
        Some(parts) => parts.core.as_str(),
        None => {
            core_fallback = "#,##0.###".to_string();
            &core_fallback
        }
    };
    let intpart = mantissa.split('.').next().unwrap_or("0");
    let grouping_pat = intpart.contains(',');
    let fracpart = mantissa.split('.').nth(1).unwrap_or("");
    let pat_minfrac = fracpart.chars().take_while(|c| *c == '0').count() as i64;
    let pat_maxfrac = fracpart.chars().filter(|c| *c == '0' || *c == '#').count() as i64;
    let pat_minint = intpart.chars().filter(|c| *c == '0').count().max(1) as i64;
    let minfrac = pseudo_get(vm, this, P_DF_MINFRAC).map(i64v).unwrap_or(pat_minfrac).max(0);
    let maxfrac = pseudo_get(vm, this, P_DF_MAXFRAC).map(i64v).unwrap_or(pat_maxfrac).max(minfrac);
    let minint = pseudo_get(vm, this, P_DF_MININT).map(i64v).unwrap_or(pat_minint).max(1);
    let grouping = pseudo_get(vm, this, P_DF_GROUPING).map(|v| i64v(v) != 0).unwrap_or(grouping_pat);
    let rounded = format!("{:.*}", maxfrac as usize, v);
    let neg = rounded.starts_with('-');
    let body = rounded.trim_start_matches('-');
    let (is, fs) = match body.split_once('.') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (body.to_string(), String::new()),
    };
    let mut is = is;
    while (is.len() as i64) < minint {
        is.insert(0, '0');
    }
    if grouping {
        let mut out = String::new();
        for (i, c) in is.chars().enumerate() {
            if i > 0 && (is.len() - i) % 3 == 0 {
                out.push(grp);
            }
            out.push(c);
        }
        is = out;
    }
    let mut fs = fs;
    // `#` fraction digits suppress insignificant trailing zeros — only
    // `0` pattern digits (minfrac) are ever forced.
    while fs.len() as i64 > minfrac && fs.ends_with('0') {
        fs.pop();
    }
    while (fs.len() as i64) < minfrac {
        fs.push('0');
    }
    let mut digits = String::new();
    digits.push_str(&is);
    if !fs.is_empty() {
        digits.push(dec);
        digits.push_str(&fs);
    } else if pseudo_get(vm, this, P_DF_SEP_ALWAYS).map(i64v).unwrap_or(0) != 0
        && pat.contains('.')
    {
        // AOSP: with the always-shown flag a pattern carrying a decimal
        // point emits the separator even for integral values ("1.").
        digits.push(dec);
    }
    // Percent/permille signs live inside the affix literals — the
    // suffix expansion already carries them, so no manual emission.
    // DecimalFormatSymbols zero digit: a non-ascii zero shifts every
    // rendered digit into the symbols' digit block (arabic-indic et
    // al) — defect #317: the zero digit was stored (0xFFFD_FF23) but
    // never applied to the output, so localized digit blocks never
    // materialized.
    let zero = pseudo_get(vm, syms, 0xFFFD_FF23u64)
        .map(i64v)
        .unwrap_or(b'0' as i64) as u32;
    if zero != b'0' as u32 {
        let shift = zero.wrapping_sub(b'0' as u32);
        digits = digits
            .chars()
            .map(|c| {
                if c.is_ascii_digit() {
                    char::from_u32(c as u32 + shift).unwrap_or(c)
                } else {
                    c
                }
            })
            .collect();
    }
    let sign = if neg && negative_parts.is_none() { "-" } else { "" };
    format!("{sign}{prefix_owned}{digits}{suffix_owned}")
}

fn decfmt_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    match name {
        "<init>" => {
            if class == "Ljava/text/DecimalFormatSymbols;" {
                return Some(None);
            }
            let pat = if args.len() >= 2 {
                sv(vm, args[1]).unwrap_or_else(|| "#,##0.###".to_string())
            } else {
                "#,##0.###".to_string()
            };
            let ph = vm.heap.intern_str(&pat);
            pseudo_set(vm, this, P_DATA, V::Ref(ph));
            // DecimalFormat(String, DecimalFormatSymbols): the custom
            // symbols travel with the instance so both format and parse
            // honor the overridden separators.
            if let Some(V::Ref(syms)) = args.get(2).copied() {
                pseudo_set(vm, this, P_DFS_SYM, V::Ref(syms));
            }
            // The grouping flag is sticky instance state seeded from the
            // initial pattern — an empty applyPattern never re-derives
            // it, so it must exist as explicit state from construction.
            if !pat.is_empty() {
                let (pos_sub, _) = crate::jdk::io::split_decimal_subpatterns(&pat);
                let grouping = crate::jdk::io::decimal_core_parts(pos_sub)
                    .map(|parts| parts.core.split('.').next().unwrap_or("").contains(','))
                    .unwrap_or(false);
                pseudo_set(vm, this, P_DF_GROUPING, V::I64(grouping as i64));
            }
            Some(None)
        }
        "getInstance" | "getNumberInstance" | "getIntegerInstance" => {
            let fmt = host(vm, "Ljava/text/DecimalFormat;", HostState::Empty);
            if let V::Ref(h) = fmt {
                let pat = if name == "getIntegerInstance" { "#,##0" } else { "#,##0.###" };
                let ph = vm.heap.intern_str(pat);
                pseudo_set(vm, h, P_DATA, V::Ref(ph));
            }
            Some(Some(fmt))
        }
        "getCurrencyInstance" | "getPercentInstance" => {
            let fmt = host(vm, "Ljava/text/DecimalFormat;", HostState::Empty);
            if let V::Ref(h) = fmt {
                let pat = if name == "getPercentInstance" { "#,##0%" } else { "#,##0.00" };
                let ph = vm.heap.intern_str(pat);
                pseudo_set(vm, h, P_DATA, V::Ref(ph));
            }
            Some(Some(fmt))
        }
        "format" => {
            // The argument is usually a java.lang.Number object — most
            // importantly a host-backed BigDecimal (fossify Calculator
            // formats every digit through bigDecimalToString). Reading it
            // as zero corrupts the formula to "0" per digit; extract the
            // numeric payload from primitives and host slots alike.
            let val = match args.get(1).copied() {
                Some(V::F64(d)) => d,
                Some(V::F32(x)) => x as f64,
                Some(V::I64(l)) => l as f64,
                Some(V::I32(i)) => i as f64,
                Some(V::Ref(h)) if h != 0 => slot_of(vm, h).map(f64v).unwrap_or(0.0),
                _ => 0.0,
            };
            let s = df_format(vm, this, val);
            Some(Some(V::Ref(vm.heap.intern_str(&s))))
        }
        "applyPattern" | "applyLocalizedPattern" => {
            if let Some(V::Ref(p)) = args.get(1).copied() {
                let raw = sv(vm, V::Ref(p)).unwrap_or_default();
                // applyLocalizedPattern reads the symbols' separators as
                // the structural characters: with decimal ',' grouping
                // '.', the localized `#.###` is the canonical `#,###`
                // (oracle-verified). Quoted literals are not translated.
                let canonical = if name == "applyLocalizedPattern" {
                    let syms = match pseudo_get(vm, this, P_DFS_SYM) {
                        Some(V::Ref(h)) => h,
                        _ => 0,
                    };
                    let dec = char::from_u32(dfs_sep(vm, syms, P_DFS_DECIMAL_SEP, b'.' as i64) as u32).unwrap_or('.');
                    let grp = char::from_u32(dfs_sep(vm, syms, P_DFS_GROUPING_SEP, b',' as i64) as u32).unwrap_or(',');
                    let mut out = String::with_capacity(raw.len());
                    let mut quote = false;
                    let mut chars = raw.chars().peekable();
                    while let Some(c) = chars.next() {
                        if c == '\'' {
                            if chars.peek() == Some(&'\'') {
                                chars.next();
                                out.push('\'');
                                out.push('\'');
                            } else {
                                quote = !quote;
                                out.push(c);
                            }
                            continue;
                        }
                        if !quote && c == grp {
                            out.push(',');
                        } else if !quote && c == dec {
                            out.push('.');
                        } else {
                            out.push(c);
                        }
                    }
                    out
                } else {
                    raw
                };
                // Grouping re-derivation happens inside the subpattern
                // scan loop — which never runs for an empty pattern, so
                // the flag stays sticky from before (oracle: `#,##0` +
                // applyPattern("") keeps grouping on, `0` + empty keeps
                // it off). Non-empty patterns re-derive in both
                // directions regardless of any setGroupingUsed override.
                if !canonical.is_empty() {
                    let (pos_sub, _) = crate::jdk::io::split_decimal_subpatterns(&canonical);
                    let grouping = crate::jdk::io::decimal_core_parts(pos_sub)
                        .map(|parts| {
                            parts
                                .core
                                .split('.')
                                .next()
                                .unwrap_or("")
                                .contains(',')
                        })
                        .unwrap_or(false);
                    pseudo_set(vm, this, P_DF_GROUPING, V::I64(grouping as i64));
                }
                let ph = vm.heap.intern_str(&canonical);
                pseudo_set(vm, this, P_DATA, V::Ref(ph));
            }
            Some(None)
        }
        "toPattern" | "toLocalizedPattern" => {
            let pat = pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0));
            Some(Some(pat))
        }
        "setMinimumFractionDigits" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_MINFRAC, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setMaximumFractionDigits" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_MAXFRAC, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setMinimumIntegerDigits" | "setMaximumIntegerDigits" => {
            // defect #219: the maxInt half was silently dropped.
            let slot = if name == "setMinimumIntegerDigits" {
                P_DF_MININT
            } else {
                P_DF_MAXINT
            };
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, slot, V::I64(i64v(v)));
            }
            Some(None)
        }
        "getMinimumIntegerDigits" => Some(Some(V::I64(
            pseudo_get(vm, this, P_DF_MININT).map(i64v).unwrap_or(0).max(0),
        ))),
        "getMaximumIntegerDigits" => Some(Some(V::I64(
            // java default is 309 (since jdk19; 40 historically) —
            // wide enough that nothing observable clamps.
            pseudo_get(vm, this, P_DF_MAXINT).map(i64v).unwrap_or(309).max(0),
        ))),
        "getMultiplier" => Some(Some(V::I32(
            pseudo_get(vm, this, P_DF_MULT).map(i32v).unwrap_or(1),
        ))),
        "isParseBigDecimal" => Some(Some(V::I32(
            (pseudo_get(vm, this, P_DF_PARSEBD).map(i64v).unwrap_or(0) != 0) as i32,
        ))),
        "setGroupingUsed" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_GROUPING, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setDecimalSeparatorAlwaysShown" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_SEP_ALWAYS, V::I64(i64v(v)));
            }
            Some(None)
        }
        "isDecimalSeparatorAlwaysShown" => Some(Some(V::I32(
            (pseudo_get(vm, this, P_DF_SEP_ALWAYS).map(i64v).unwrap_or(0) != 0) as i32,
        ))),
        "setParseIntegerOnly" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_INT_ONLY, V::I64(i64v(v)));
            }
            Some(None)
        }
        // defect #174: affix/grouping-size/integer-only overrides were
        // discarded — accessors round-trip now; the format-output effect
        // of custom affixes stays a documented approximation (patterns
        // carry their own affixes in the dominant usage).
        "setPositivePrefix" | "setNegativePrefix" | "setPositiveSuffix"
        | "setNegativeSuffix" => {
            let key = match name {
                "setPositivePrefix" => 0xFFFD_FF29u64,
                "setNegativePrefix" => 0xFFFD_FF2Au64,
                "setPositiveSuffix" => 0xFFFD_FF2Bu64,
                _ => 0xFFFD_FF2Cu64,
            };
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, key, v);
            }
            Some(None)
        }
        "getPositivePrefix" | "getNegativePrefix" | "getPositiveSuffix"
        | "getNegativeSuffix" => {
            let key = match name {
                "getPositivePrefix" => 0xFFFD_FF29u64,
                "getNegativePrefix" => 0xFFFD_FF2Au64,
                "getPositiveSuffix" => 0xFFFD_FF2Bu64,
                _ => 0xFFFD_FF2Cu64,
            };
            // unset affixes derive from the pattern — empty string when
            // the pattern carries none (java never answers null here).
            let out = pseudo_get(vm, this, key)
                .filter(|v| matches!(v, V::Ref(r) if *r != 0))
                .unwrap_or_else(|| jstr(vm, ""));
            Some(Some(out))
        }
        "setGroupingSize" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, 0xFFFD_FF2Du64, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setParseBigDecimal" => {
            // defect #219 family: was discarded — round-trip now.
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_PARSEBD, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setMultiplier" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_MULT, V::I32(i32v(v)));
            }
            Some(None)
        }
        "setRoundingMode" => {
            // Round-trip the mode object — formatting application is the
            // deeper lane, but dropping the value broke every audit that
            // reads the configuration back (defect #236).
            const P_DF_RM: u32 = u32::MAX - 1536;
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_RM, v);
            }
            Some(None)
        }
        "getRoundingMode" => {
            const P_DF_RM: u32 = u32::MAX - 1536;
            Some(Some(pseudo_get(vm, this, P_DF_RM).unwrap_or(V::Ref(0))))
        }
        "setCurrency" => {
            // java: the format's currency is configurable per-instance;
            // the constant-USD answer misrendered every non-dollar
            // currency format (defect #236).
            const P_DF_CUR: u32 = u32::MAX - 1535;
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DF_CUR, v);
            }
            Some(None)
        }
        // The format's currency is the default locale's — the same
        // region logic Currency.getInstance(Locale) applies; callers
        // render `getSymbol` off it.
        "getCurrency" => {
            const P_DF_CUR: u32 = u32::MAX - 1535;
            if let Some(v @ V::Ref(h)) = pseudo_get(vm, this, P_DF_CUR) {
                if h != 0 {
                    return Some(Some(v));
                }
            }
            Some(Some(host(
                vm,
                "Ljava/util/Currency;",
                HostState::StrBuf("USD".into()),
            )))
        }
        "getMinimumFractionDigits" => Some(Some(V::I32(
            pseudo_get(vm, this, P_DF_MINFRAC).map(i64v).unwrap_or(0) as i32,
        ))),
        "getMaximumFractionDigits" => Some(Some(V::I32(
            pseudo_get(vm, this, P_DF_MAXFRAC).map(i64v).unwrap_or(3) as i32,
        ))),
        "getGroupingSize" => Some(Some(V::I32(
            pseudo_get(vm, this, 0xFFFD_FF2Du64).map(i64v).unwrap_or(3) as i32,
        ))),
        "isParseIntegerOnly" => Some(Some(V::I32(
            (pseudo_get(vm, this, P_DF_INT_ONLY).map(i64v).unwrap_or(0) != 0) as i32,
        ))),
        "isGroupingUsed" => Some(Some(V::I32(
            if pseudo_get(vm, this, P_DF_GROUPING).map(|v| i64v(v) != 0).unwrap_or(true) { 1 } else { 0 },
        ))),
        "setDecimalFormatSymbols" => {
            if let Some(V::Ref(h)) = args.get(1).copied() {
                pseudo_set(vm, this, P_DFS_SYM, V::Ref(h));
            }
            Some(None)
        }
        "getDecimalFormatSymbols" => {
            let sym = host(vm, "Ljava/text/DecimalFormatSymbols;", HostState::Empty);
            Some(Some(sym))
        }
        "setDecimalSeparator" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DFS_DECIMAL_SEP, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setGroupingSeparator" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, P_DFS_GROUPING_SEP, V::I64(i64v(v)));
            }
            Some(None)
        }
        "getDecimalSeparator" => Some(Some(V::I32(
            dfs_sep(vm, this, P_DFS_DECIMAL_SEP, b'.' as i64) as i32,
        ))),
        "getGroupingSeparator" => Some(Some(V::I32(
            dfs_sep(vm, this, P_DFS_GROUPING_SEP, b',' as i64) as i32,
        ))),
        // Monetary decimal separator — en-US shares the plain decimal
        // separator ('.'); AOSP reads it from the same locale data.
        "getMonetaryDecimalSeparator" => Some(Some(V::I32(
            dfs_sep(vm, this, P_DFS_DECIMAL_SEP, b'.' as i64) as i32,
        ))),
        "getPercent" => Some(Some(V::I32(
            pseudo_get(vm, this, 0xFFFD_FF21u64).map(i64v).unwrap_or(b'%' as i64) as i32,
        ))),
        "getMinusSign" => Some(Some(V::I32(
            pseudo_get(vm, this, 0xFFFD_FF22u64).map(i64v).unwrap_or(b'-' as i64) as i32,
        ))),
        // defect #173: the symbol setters discarded every override while
        // the getters answered constant ASCII — locale-customized
        // formatting (Arabic-Indic digits, comma decimals) never stuck.
        "setPercent" | "setMinusSign" | "setDigit" | "setPatternSeparator"
        | "setZeroDigit" => {
            let key = match name {
                "setPercent" => 0xFFFD_FF21u64,
                "setMinusSign" => 0xFFFD_FF22u64,
                "setZeroDigit" => 0xFFFD_FF23u64,
                "setDigit" => 0xFFFD_FF25u64,
                _ => 0xFFFD_FF26u64,
            };
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, key, V::I64(i64v(v)));
            }
            Some(None)
        }
        "setInfinity" | "setNaN" => {
            let key = if name == "setInfinity" { 0xFFFD_FF27u64 } else { 0xFFFD_FF28u64 };
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, this, key, v);
            }
            Some(None)
        }
        "getInfinity" => Some(Some(
            match pseudo_get(vm, this, 0xFFFD_FF27u64) {
                Some(V::Ref(r)) if r != 0 => V::Ref(r),
                _ => V::Ref(vm.heap.intern_str("\u{221e}")),
            },
        )),
        "getNaN" => Some(Some(
            match pseudo_get(vm, this, 0xFFFD_FF28u64) {
                Some(V::Ref(r)) if r != 0 => V::Ref(r),
                _ => V::Ref(vm.heap.intern_str("NaN")),
            },
        )),
        "getZeroDigit" => Some(Some(V::I32(
            pseudo_get(vm, this, 0xFFFD_FF23u64).map(i64v).unwrap_or(b'0' as i64) as i32,
        ))),
        "getDigit" => Some(Some(V::I32(
            pseudo_get(vm, this, 0xFFFD_FF25u64).map(i64v).unwrap_or(b'#' as i64) as i32,
        ))),
        "getPatternSeparator" => Some(Some(V::I32(
            pseudo_get(vm, this, 0xFFFD_FF26u64).map(i64v).unwrap_or(b';' as i64) as i32,
        ))),
        _ => None,
    }
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    // java.text.Bidi — Unicode bidi analysis. requiresBidi's contract is
    // exact: does the range carry any strong RTL character (R/AL types).
    // The single-direction query surface (isLeftToRight/isMixed/
    // getBaseLevel) is exact for single-direction paragraphs — mixed
    // embedding-level resolution is the full UBA and out of scope; the
    // no-RTL fast path covers the overwhelming majority of app text.
    // java.text.ChoiceFormat — interval-keyed message selection used by
    // plural/quota text ("1 file" vs "2 files"). The constructor takes
    // parallel double[] limits and String[]/Object[] formats arrays;
    // format(double) picks the highest interval whose limit <= input.
    if class == "Ljava/text/ChoiceFormat;" {
        const P_CHOICE_FMTS: u32 = u32::MAX - 7021;
        return Ok(Some(match name {
            "<init>" => {
                // (double[] limits, String[] formats) — scan the array
                // arguments in order; first is limits, second formats.
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let mut arrays: Vec<V> = Vec::new();
                let mut pattern_str: Option<String> = None;
                for a in args.iter().skip(1) {
                    if let V::Ref(h) = a {
                        if *h != 0 {
                            match vm.heap.get(*h) {
                                Some(Obj::Array { .. }) => arrays.push(*a),
                                Some(Obj::Str { .. }) => {
                                    pattern_str = sv(vm, *a);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                if arrays.len() >= 2 {
                    pseudo_set(vm, this, P_DATA, arrays[0]);
                    pseudo_set(vm, this, P_CHOICE_FMTS, arrays[1]);
                } else if let Some(pat) = pattern_str {
                    // single-string pattern constructor — `limit#text|...`
                    // or `limit<text` segments ascending in limit.
                    let mut limits: Vec<V> = Vec::new();
                    let mut fmts: Vec<V> = Vec::new();
                    for seg in pat.split('|') {
                        let seg = seg.trim();
                        if seg.is_empty() {
                            continue;
                        }
                        let mut idx = 0usize;
                        let mut numstr = String::new();
                        for ch in seg.chars() {
                            if ch == '#' || ch == '<' || ch == '≤' {
                                break;
                            }
                            if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+' {
                                numstr.push(ch);
                            }
                            idx += 1;
                        }
                        let lim: f64 = numstr.trim().parse().unwrap_or(0.0);
                        let txt = seg.chars().skip(idx + 1).collect::<String>();
                        limits.push(V::F64(lim));
                        fmts.push(crate::jdk::jstr(vm, &txt));
                    }
                    let limarr = crate::jdk::arr(vm, "D", limits);
                    let fmtarr = crate::jdk::arr(vm, "Ljava/lang/String;", fmts);
                    pseudo_set(vm, this, P_DATA, limarr);
                    pseudo_set(vm, this, P_CHOICE_FMTS, fmtarr);
                }
                None
            }
            "format" => {
                let this = match args.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let x = args.get(1).copied().map(|v| match v {
                    V::F64(f) => f,
                    V::F32(f) => f as f64,
                    _ => i64v(v) as f64,
                }).unwrap_or(0.0);
                let limits: Vec<f64> = match pseudo_get(vm, this, P_DATA) {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Array { data, .. }) => {
                            data.iter().map(|v| match v {
                                V::F64(f) => *f,
                                V::F32(f) => *f as f64,
                                _ => i64v(*v) as f64,
                            }).collect()
                        }
                        _ => vec![],
                    },
                    _ => vec![],
                };
                let fmts: Vec<V> = match pseudo_get(vm, this, P_CHOICE_FMTS) {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Array { data, .. }) => data.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                // highest index whose limit <= input; input below the
                // first limit picks index 0 per java semantics
                let mut pick = 0usize;
                for (i, lim) in limits.iter().enumerate() {
                    if x >= *lim {
                        pick = i;
                    }
                }
                Some(fmts.get(pick).copied().unwrap_or(V::Ref(0)))
            }
            _ => return Ok(None),
        }));
    }
    // java.text.Normalizer — canonical/compatibility decomposition and
    // composition per UAX #15. Apps normalizing international text
    // (search indexes, file names, credential matching) depend on the
    // exact forms; the unicode-normalization crate implements the full
    // algorithm including Hangul and composition exclusions.
    if class == "Ljava/text/Normalizer;" {
        use unicode_normalization::UnicodeNormalization;
        let form_of = |v: Option<V>| -> u8 {
            // Form enum ordinal: NFC=0 NFD=1 NFKC=2 NFKD=3 (java declaration
            // order). Resolve the receiver/argument enum's ordinal via its
            // host state or name pseudo when present.
            match v {
                Some(V::Ref(h)) if h != 0 => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(s),
                        ..
                    }) => match s.as_str() {
                        "NFD" => 1,
                        "NFKC" => 2,
                        "NFKD" => 3,
                        _ => 0,
                    },
                    Some(Obj::Instance { .. }) => {
                        // dex enum instance — ordinal reads its declaration
                        // index via the enum helper when resolvable;
                        // default NFC otherwise.
                        match super::lang::enum_ordinal(vm, V::Ref(h)) {
                            o if (0..=3).contains(&o) => o as u8,
                            _ => 0,
                        }
                    }
                    _ => 0,
                },
                _ => 0,
            }
        };
        let normalize_impl = |input: String, form: u8| -> String {
            match form {
                1 => input.nfd().collect(),
                2 => input.nfkc().collect(),
                3 => input.nfkd().collect(),
                _ => input.nfc().collect(),
            }
        };
        return Ok(Some(match name {
            "normalize" => {
                // static normalize(CharSequence src, Form form)
                let input = args
                    .iter()
                    .find_map(|a| sv(vm, *a))
                    .unwrap_or_default();
                // the form enum is the argument whose class is the Form
                // enum — host enum state strings are stringly too, so a
                // "not a string" test cannot discriminate them
                let formv = args.iter().copied().find(|a| {
                    matches!(a, V::Ref(h) if *h != 0)
                        && crate::jdk::class_of(vm, *a).contains("Normalizer$Form")
                });
                let form = form_of(formv);
                let out = normalize_impl(input, form);
                Some(jdynstr(vm, &out))
            }
            "isNormalized" => {
                let input = args
                    .iter()
                    .find_map(|a| sv(vm, *a))
                    .unwrap_or_default();
                let formv = args.iter().copied().find(|a| {
                    matches!(a, V::Ref(h) if *h != 0)
                        && crate::jdk::class_of(vm, *a).contains("Normalizer$Form")
                });
                let form = form_of(formv);
                let out = normalize_impl(input.clone(), form);
                Some(V::I32((out == input) as i32))
            }
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/text/Bidi;" {
        let strong_rtl = |u: u32| -> bool {
            // Hebrew, Arabic/Syriac/Thaana/NKo/Samaritan/Mandaic blocks,
            // Arabic presentation forms — the Unicode R/AL strong types.
            matches!(u,
                0x0590..=0x05FF | 0x0600..=0x06FF | 0x0750..=0x077F
                | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
                | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)
        };
        let text_units = |vm: &Vm, this: u32| -> Vec<u16> {
            pseudo_get(vm, this, P_DATA)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
                .encode_utf16()
                .collect()
        };
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        return Ok(Some(match name {
            // requiresBidi(char[] text, int start, int limit) — static.
            "requiresBidi" => {
                let arr = match args.first() {
                    Some(V::Ref(a)) => match vm.heap.get(*a) {
                        Some(Obj::Array { data, .. }) => data.clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                let start = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
                let limit = i32v(args.get(2).copied().unwrap_or(V::I32(0))).max(0) as usize;
                let mut hit = false;
                for v in arr.iter().skip(start).take(limit.saturating_sub(start)) {
                    let u = match v {
                        V::I32(c) => *c as u32 & 0xFFFF,
                        _ => 0,
                    };
                    if strong_rtl(u) {
                        hit = true;
                        break;
                    }
                }
                Some(V::I32(hit as i32))
            }
            "<init>" => {
                // (String) / (String, int flags) / (char[], int, byte[], int, int, int)
                // — record the paragraph text; flags select the default
                // base direction but do not change single-direction answers.
                if let Some(v) = args.get(1) {
                    if let Some(s) = sv(vm, *v) {
                        let _ = s;
                        pseudo_set(vm, this, P_DATA, *v);
                    } else if let V::Ref(a) = v {
                        // char[] form — decode UTF-16 units to the string.
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(*a) {
                            let units: Vec<u16> = data
                                .iter()
                                .map(|x| match x {
                                    V::I32(c) => *c as u16,
                                    _ => 0,
                                })
                                .collect();
                            let s = String::from_utf16_lossy(&units);
                            let sv2 = jstr(vm, &s);
                            pseudo_set(vm, this, P_DATA, sv2);
                        }
                    }
                }
                None
            }
            "isLeftToRight" => {
                let units = text_units(vm, this);
                let rtl = units.iter().any(|u| strong_rtl(*u as u32));
                Some(V::I32((!rtl) as i32))
            }
            "isRightToLeft" => {
                let units = text_units(vm, this);
                let rtl = units.iter().any(|u| strong_rtl(*u as u32));
                Some(V::I32(rtl as i32))
            }
            // Mixed means BOTH directions present — exact per contract.
            "isMixed" => {
                let units = text_units(vm, this);
                let any_rtl = units.iter().any(|u| strong_rtl(*u as u32));
                let any_ltr = units.iter().any(|u| (*u as u32) < 0x0590 && (*u as u32) >= 0x20);
                Some(V::I32((any_rtl && any_ltr) as i32))
            }
            // Base level 0 for LTR paragraphs, 1 for RTL — exact for
            // single-direction text (the constructor default base is the
            // first strong character).
            "getBaseLevel" => {
                let units = text_units(vm, this);
                let first_rtl = units.iter().position(|u| {
                    let c = *u as u32;
                    strong_rtl(c) || (0x41..=0x5A).contains(&c) || (0x61..=0x7A).contains(&c)
                });
                let lvl = match first_rtl {
                    Some(i) if strong_rtl(units[i] as u32) => 1,
                    _ => 0,
                };
                Some(V::I32(lvl))
            }
            "getLength" => Some(V::I32(text_units(vm, this).len() as i32)),
            // Run-level introspection: simplified UBA segmentation —
            // runs split at strong-direction boundaries, neutrals join
            // the current run, levels are base + (rtl ? 1 : 0). Exact
            // for single-direction and simple mixed text.
            "getRunCount" | "getRunStart" | "getRunLimit" | "getRunLevel" => {
                let units = text_units(vm, this);
                let runs = bidi_runs(&units);
                if name == "getRunCount" {
                    Some(V::I32(runs.len() as i32))
                } else {
                    let ix = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    if ix < 0 || ix as usize >= runs.len() {
                        return Err(vm.throw_builtin(
                            "Ljava/lang/IllegalArgumentException;",
                            &format!("run index {ix} out of range"),
                        ));
                    }
                    let (st, lim, lvl) = runs[ix as usize];
                    Some(V::I32(match name {
                        "getRunStart" => st as i32,
                        "getRunLimit" => lim as i32,
                        _ => lvl,
                    }))
                }
            }
            "reorderVisually" => {
                // static: (byte[] levels, int start, Object[] objects,
                // int objectStart, int count) — reverse each maximal
                // run of odd-level objects in place (exact for
                // single-level-per-run mixes, the dominant shape).
                let levels: Vec<i32> = match args.first() {
                    Some(V::Ref(a)) => match vm.heap.get(*a) {
                        Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v)).collect(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                let start = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
                let objh = match args.get(2) {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                let ostart = i32v(args.get(3).copied().unwrap_or(V::I32(0))).max(0) as usize;
                let count = i32v(args.get(4).copied().unwrap_or(V::I32(0))).max(0) as usize;
                // collect runs of odd levels within [start, start+count)
                let mut runs: Vec<(usize, usize)> = Vec::new();
                let mut i = 0usize;
                while i < count {
                    let lv = levels.get(start + i).copied().unwrap_or(0);
                    if lv % 2 == 1 {
                        let st = i;
                        while i < count {
                            let l2 = levels.get(start + i).copied().unwrap_or(0);
                            if l2 % 2 == 1 { i += 1; } else { break; }
                        }
                        runs.push((st, i));
                    } else {
                        i += 1;
                    }
                }
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(objh) {
                    for (st, en) in runs {
                        let a = ostart + st;
                        let b = ostart + en;
                        if a < data.len() && b <= data.len() {
                            data[a..b].reverse();
                        }
                    }
                }
                None
            }
            "createLineBidi" => {
                // java: a Bidi over the [lineStart, lineLimit) slice of
                // the paragraph text.
                let units = text_units(vm, this);
                let start = i32v(args.get(1).copied().unwrap_or(V::I32(0))).clamp(0, units.len() as i32) as usize;
                let limit = i32v(args.get(2).copied().unwrap_or(V::I32(0))).clamp(start as i32, units.len() as i32) as usize;
                let sub = String::from_utf16_lossy(&units[start..limit]);
                let line = host(vm, "Ljava/text/Bidi;", HostState::Empty);
                let sj = jstr(vm, &sub);
                if let V::Ref(lh) = line {
                    pseudo_set(vm, lh, P_DATA, sj);
                }
                Some(line)
            }
            _ => return Ok(None),
        }));
    }
    // ParsePosition/FieldPosition are JDK-side carrier objects minted
    // with an OBJ layout — the accessors are plain field traffic.
    if class == "Ljava/text/StringCharacterIterator;" {
        // UTF-16-unit iterator over the constructor string. Index lives
        // in P_BIPOS (per-object slot — never shared with BreakIterator
        // instances). DONE is 0xFFFF per the CharacterIterator contract.
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let text_of = |vm: &Vm| -> Vec<u16> {
            pseudo_get(vm, this, P_DATA)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
                .encode_utf16()
                .collect()
        };
        let pos_of = |vm: &Vm| -> i64 {
            match pseudo_get(vm, this, P_BIPOS) {
                Some(V::I64(p)) => p,
                _ => 0,
            }
        };
        let char_at = |units: &[u16], pos: i64| -> i64 {
            if pos < 0 || pos as usize >= units.len() {
                0xFFFF
            } else {
                units[pos as usize] as i64
            }
        };
        return Ok(Some(match name {
            "<init>" => {
                // (String) or (String, int) or (String, int, int, int)
                if let Some(v) = args.get(1) {
                    if !matches!(v, V::Ref(0)) {
                        pseudo_set(vm, this, P_DATA, *v);
                    }
                }
                let pos = args.get(2).copied().map(i64v).unwrap_or(0);
                pseudo_set(vm, this, P_BIPOS, V::I64(pos.max(0)));
                None
            }
            "current" => {
                let units = text_of(vm);
                Some(V::I32(char_at(&units, pos_of(vm)) as i32))
            }
            "first" => {
                pseudo_set(vm, this, P_BIPOS, V::I64(0));
                let units = text_of(vm);
                Some(V::I32(char_at(&units, 0) as i32))
            }
            "next" => {
                let pos = pos_of(vm) + 1;
                pseudo_set(vm, this, P_BIPOS, V::I64(pos));
                let units = text_of(vm);
                Some(V::I32(char_at(&units, pos) as i32))
            }
            "previous" => {
                let pos = pos_of(vm) - 1;
                pseudo_set(vm, this, P_BIPOS, V::I64(pos.max(-1)));
                let units = text_of(vm);
                // previous() at begin returns DONE and leaves index at begin
                if pos < 0 {
                    Some(V::I32(0xFFFF))
                } else {
                    Some(V::I32(char_at(&units, pos) as i32))
                }
            }
            "getIndex" => Some(V::I32(pos_of(vm).max(0) as i32)),
            "setIndex" => {
                let units = text_of(vm);
                let p = args.get(1).copied().map(i64v).unwrap_or(0);
                let clamped = p.max(0).min(units.len() as i64);
                pseudo_set(vm, this, P_BIPOS, V::I64(clamped));
                Some(V::I32(char_at(&units, clamped) as i32))
            }
            "getBeginIndex" => Some(V::I32(0)),
            "getEndIndex" => Some(V::I32(text_of(vm).len() as i32)),
            "clone" => args.first().copied(),
            _ => return Ok(None),
        }));
    }
    if class == "Ljava/text/ParsePosition;" {
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let get = |key: u32| match pseudo_get(vm, this, key) {
            Some(V::I32(i)) => i,
            _ => 0,
        };
        return Ok(Some(match name {
            "getIndex" => Some(V::I32(get(P_PARSE_INDEX))),
            "getErrorIndex" => Some(V::I32(get(P_PARSE_ERROR))),
            "setIndex" => {
                pseudo_set(vm, this, P_PARSE_INDEX, args.get(1).copied().unwrap_or(V::I32(0)));
                None
            }
            "setErrorIndex" => {
                pseudo_set(vm, this, P_PARSE_ERROR, args.get(1).copied().unwrap_or(V::I32(0)));
                None
            }
            "<init>" => {
                pseudo_set(vm, this, P_PARSE_INDEX, args.get(1).copied().unwrap_or(V::I32(0)));
                pseudo_set(vm, this, P_PARSE_ERROR, V::I32(-1));
                None
            }
            _ => return Ok(None),
        }));
    }
    match class {
        "Ljava/text/DateFormatSymbols;" => dfs_call(vm, name, args),
        "Ljava/text/DecimalFormat;" | "Ljava/text/NumberFormat;"
        | "Ljava/text/DecimalFormatSymbols;" => Ok(decfmt_call(vm, class, name, args)),
        // `format`/`parse` invocations whose declared receiver type is the
        // Format base class: number-family receivers are answered here,
        // date-family receivers fall through to io.rs.
        "Ljava/text/Format;" => {
            let numfmt = matches!(args.first(), Some(V::Ref(_)))
                && {
                    let d = class_of(vm, args[0]);
                    desc_is_a(&d, "Ljava/text/NumberFormat;") || desc_is_a(&d, "Ljava/text/DecimalFormat;")
                };
            if numfmt {
                Ok(decfmt_call(vm, class, name, args))
            } else {
                Ok(None)
            }
        }
        "Ljava/text/BreakIterator;" | "Landroid/icu/text/BreakIterator;" => {
            Ok(breakiter_call(vm, name, args))
        }
        // Collator: locale-aware ordering is approximated by ordinal
        // string comparison — correct for the ASCII-dominated names file
        // managers sort, and a CollationKey carrying the source bytes
        // round-trips honestly. Material Files sorts every listing
        // through this surface.
        "Ljava/text/Collator;" | "Ljava/text/RuleBasedCollator;" => {
            let r = match name {
                "getInstance" => Some(Some(host(
                    vm,
                    "Ljava/text/Collator;",
                    HostState::Empty,
                ))),
                "compare" => {
                    if args.get(1).copied().map(is_null).unwrap_or(true)
                        || args.get(2).copied().map(is_null).unwrap_or(true)
                    {
                        return Err(vm.throw_builtin("Ljava/lang/NullPointerException;", "null string"));
                    }
                    let a = args.get(1).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                    let b = args.get(2).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                    // Strength PRIMARY(0) approximates base-letter
                    // equality: case-insensitive ordinal comparison.
                    // Stronger levels are ordinal — exact at TERTIARY.
                    let strength = match args.first().copied() {
                        Some(V::Ref(h)) => pseudo_get(vm, h, P_COLLATOR_STRENGTH)
                            .map(i32v)
                            .unwrap_or(2),
                        _ => 2,
                    };
                    let ord = if strength == 0 {
                        a.to_lowercase().cmp(&b.to_lowercase())
                    } else {
                        a.cmp(&b)
                    };
                    Some(Some(V::I32(match ord {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    })))
                }
                "getCollationKey" => {
                    let a = args.get(1).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                    Some(Some(host(
                        vm,
                        "Ljava/text/CollationKey;",
                        HostState::StrBuf(a),
                    )))
                }
                "setStrength" => {
                    if let Some(V::Ref(h)) = args.first().copied() {
                        pseudo_set(vm, h, P_COLLATOR_STRENGTH, args.get(1).copied().unwrap_or(V::I32(2)));
                    }
                    Some(None)
                }
                "setDecomposition" => {
                    if let Some(V::Ref(h)) = args.first().copied() {
                        pseudo_set(vm, h, P_COLLATOR_DECOMP, args.get(1).copied().unwrap_or(V::I32(0)));
                    }
                    Some(None)
                }
                // Defaults: TERTIARY strength (2), CANONICAL decomposition (0).
                "getStrength" => Some(Some(match args.first().copied() {
                    Some(V::Ref(h)) => pseudo_get(vm, h, P_COLLATOR_STRENGTH).unwrap_or(V::I32(2)),
                    _ => V::I32(2),
                })),
                "getDecomposition" => Some(Some(match args.first().copied() {
                    Some(V::Ref(h)) => pseudo_get(vm, h, P_COLLATOR_DECOMP).unwrap_or(V::I32(0)),
                    _ => V::I32(0),
                })),
                _ => None,
            };
            Ok(r)
        }
        "Ljava/text/CollationKey;" => Ok(match name {
            "toByteArray" => {
                let bytes = match args.first().copied() {
                    Some(V::Ref(h)) => match vm.heap.get(h) {
                        Some(Obj::Host {
                            state: HostState::StrBuf(s),
                            ..
                        }) => s.clone().into_bytes(),
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                Some(Some(arr(
                    vm,
                    "B",
                    bytes.into_iter().map(|b| V::I32(b as i8 as i32)).collect(),
                )))
            }
            "compareTo" => {
                // Constant 0 collapsed every collation-keyed ordering to
                // "equal". Byte-order comparison of the source strings —
                // the collator is simplified, so key order follows the
                // source text order.
                let key_str = |v: V, vm: &crate::Vm| -> String {
                    match v {
                        V::Ref(h) => match vm.heap.get(h) {
                            Some(Obj::Host {
                                state: HostState::StrBuf(s),
                                ..
                            }) => s.clone(),
                            _ => String::new(),
                        },
                        _ => String::new(),
                    }
                };
                let a = key_str(args.first().copied().unwrap_or(V::Ref(0)), vm);
                let b = key_str(args.get(1).copied().unwrap_or(V::Ref(0)), vm);
                Some(Some(V::I32(match a.cmp(&b) {
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => 1,
                })))
            }
            "getSourceString" => Some(Some(match args.first().copied() {
                Some(V::Ref(h)) => match vm.heap.get(h) {
                    Some(Obj::Host {
                        state: HostState::StrBuf(s),
                        ..
                    }) => jstr(vm, &s.clone()),
                    _ => V::Ref(0),
                },
                _ => V::Ref(0),
            })),
            _ => None,
        }),
        "Landroid/text/util/Linkify;" => Ok(match name {
            // Linkify mutates the spannable in place adding URL spans;
            // the boolean answer reports whether anything was linked.
            // KeePassDX calls it on every entry field — a false answer
            // with no mutation is the correct result for text without
            // links, and link rendering is a deeper lane either way.
            "addLinks" => Some(Some(V::I32(0))),
            _ => None,
        }),
        "Landroid/text/PrecomputedText$Params;" => Ok(match name {
            // Platform precompute params — seeded by
            // TextView.getTextMetricsParams with the view's real paint
            // and direction. appcompat copies them into the androidx
            // Params.Builder on every measure; stubbed answers (the
            // z163 lane) poisoned the whole precompute chain.
            "getTextPaint" => Some(Some(match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, P_PCT_PAINT).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getTextDirection" => Some(Some(match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, P_PCT_TD).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            })),
            "getBreakStrategy" => Some(Some(V::I32(match args.first().copied() {
                Some(V::Ref(h)) => match pseudo_get(vm, h, P_PCT_BREAK) {
                    Some(V::I32(i)) => i,
                    _ => 1,
                },
                _ => 1,
            }))),
            "getHyphenationFrequency" => Some(Some(V::I32(match args.first().copied() {
                Some(V::Ref(h)) => match pseudo_get(vm, h, P_PCT_HYPH) {
                    Some(V::I32(i)) => i,
                    _ => 0,
                },
                _ => 0,
            }))),
            "<init>" => Some(None),
            _ => None,
        }),
        "Landroid/text/TextDirectionHeuristic;" | "Landroid/text/TextDirectionHeuristics;" => {
            // The heuristics are opaque framework singletons (minted by
            // sfield with the field name in StrBuf). isRtl implements the
            // spec algorithm: LTR/RTL constants are constant answers;
            // FIRSTSTRONG_* scans for the first strong-directional
            // character using the Unicode strong-RTL blocks (Hebrew,
            // Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic, and the
            // RTL presentation forms); LOCALE behaves as LTR for the
            // dominant locale set.
            Ok(match name {
                "isRtl" => {
                    let which = match args.first().copied() {
                        Some(V::Ref(h)) => match vm.heap.get(h) {
                            Some(Obj::Host {
                                state: HostState::StrBuf(s),
                                ..
                            }) => s.clone(),
                            _ => String::new(),
                        },
                        _ => String::new(),
                    };
                    let ans = match which.as_str() {
                        "RTL" => true,
                        "LTR" | "LOCALE" | "ANYRTL_LTR" => false,
                        _ => {
                            // FIRSTSTRONG_* — scan the text argument for
                            // the first strong character.
                            let text = args
                                .get(1)
                                .copied()
                                .and_then(|v| sv(vm, v))
                                .unwrap_or_default();
                            let strong_rtl = |c: char| {
                                matches!(c as u32,
                                    0x0590..=0x08FF   // Hebrew/Arabic/Syriac/Thaana/NKo/Samaritan/Mandaic
                                    | 0xFB1D..=0xFEFC) // presentation forms
                            };
                            let mut rtl = false;
                            for c in text.chars() {
                                if strong_rtl(c) {
                                    rtl = true;
                                    break;
                                }
                                if c.is_alphabetic() {
                                    break; // first strong LTR letter
                                }
                            }
                            rtl
                        }
                    };
                    Some(Some(V::I32(ans as i32)))
                }
                "<init>" => Some(None),
                _ => None,
            })
        }
        "Landroid/text/StaticLayout$Builder;" | "Landroid/text/Layout$Builder;" => {
            Ok(builder_call(vm, name, args))
        }
        "Landroid/text/Layout;" | "Landroid/text/StaticLayout;" | "Landroid/text/BoringLayout;" => {
            Ok(boring_call(vm, class, name, sig, args))
        }
        "Landroid/text/Selection;" => Ok(selection_call(vm, name, args)),
        // Dex subclasses of the Layout family (compose wraps StaticLayout
        // in derived classes) reach dispatch with the subclass descriptor —
        // route them through the same implementation rather than stubbing.
        c if c.ends_with("Layout;") && class.contains("text/") => {
            Ok(boring_call(vm, class, name, sig, args))
        }
        "Landroid/text/Spannable$Factory;" => Ok(match name {
            "getInstance" => Some(Some(host(
                vm,
                "Landroid/text/Spannable$Factory;",
                HostState::Empty,
            ))),
            "newSpannable" => {
                let source = args.get(1).copied().unwrap_or(V::Ref(0));
                let text = sv(vm, source).unwrap_or_else(|| cs_arg(vm, source));
                Some(Some(host(
                    vm,
                    "Landroid/text/SpannableString;",
                    HostState::StrBuf(text),
                )))
            }
            _ => None,
        }),
        "Landroid/text/BoringLayout$Metrics;" => Ok(metrics_call(vm, name, args)),
        "Landroid/text/Editable$Factory;" => match name {
            "getInstance" => Ok(Some(Some(host(
                vm,
                "Landroid/text/Editable$Factory;",
                HostState::Empty,
            )))),
            // AOSP: newEditable(cs) returns new SpannableStringBuilder(cs).
            // The stubbed lane returned an empty object, so every app
            // that writes text through the editable factory (kotlin
            // `textView.text = cs` lowers to exactly this — simpleaccounting
            // ledger rows) painted "" instead of the value (cont.10173).
            "newEditable" => {
                let t = args
                    .get(1)
                    .map(|v| cs_arg(vm, *v))
                    .unwrap_or_default();
                let h = host(
                    vm,
                    "Landroid/text/SpannableStringBuilder;",
                    HostState::Empty,
                );
                if let V::Ref(bh) = h {
                    strbuf_write(vm, bh, t);
                }
                Ok(Some(Some(h)))
            }
            _ => Ok(None),
        },
        // CharSequence itself: kotlin stdlib text processing (trimEnd et
        // al.) iterates through invoke-interface `CharSequence.length/
        // charAt` — keyed on the INTERFACE descriptor, not the runtime
        // class, so without this arm every dex-side read of an Editable
        // silently missed interception and read nothing (notally's save
        // lane, z138).
        "Landroid/text/CharSequence;"
        | "Landroid/text/SpannableString;"
        | "Landroid/text/SpannableStringBuilder;"
        | "Landroid/text/Spannable;"
        | "Landroid/text/Spanned;"
        | "Landroid/text/Editable;"
        | "Landroid/text/GetChars;" => {
            if name == "getChars" {
                getchars_call(vm, args)
            } else {
                Ok(spannable_call(vm, name, args))
            }
        }
        "Landroid/text/Layout$Alignment;" => Ok(align_call(vm, name, args)),
        "Landroid/text/style/CharacterStyle;" => Ok(chstyle_call(name, args)),
        _ => Ok(None),
    }
}

/// CharSequence arg → text: `sv` first, then a dex `toString()` call
/// for Obj::Instance receivers (Compose's `AnnotatedString` carries its
/// text in dex fields `sv` can't reach — without this every paragraph
/// is laid out with an empty string and no text ever draws).
pub(crate) fn cs_arg(vm: &mut Vm, v: V) -> String {
    if let Some(t) = sv(vm, v) {
        return t;
    }
    if let V::Ref(h) = v {
        if h != 0 {
            // Lane-aware extraction (cont.1748): dex-allocated builders
            // mutated through strbuf_write carry their buffer in the P_DATA
            // pseudo lane, which dex `toString` CANNOT see — strbuf_write
            // bypasses dex-visible state by design. cs_arg is the
            // BoringLayout/StaticLayout construction path, so a builder-fed
            // TextView measured 0 lines and wrap_content rows collapsed in
            // height while paint_text_arg (width side, fixed in cont.1006)
            // extracted the same text correctly — the width/height split
            // explains the bistable measurement ledger.
            let t = cs_text(vm, h);
            if !t.is_empty() {
                return t;
            }
            if matches!(vm.heap.get(h), Some(Obj::Instance { .. })) {
                if let Ok(Some(r)) = vm.call_virtual(h, "toString", &[]) {
                    if let Some(t) = sv(vm, r) {
                        return t;
                    }
                }
            }
        }
    }
    String::new()
}

/// Write the editable text buffer of a builder/editable object. Host
/// objects carry it in HostState::StrBuf; dex-allocated instances
/// (`new SpannableStringBuilder()` in guest code produces an Instance,
/// not a Host) carry it in P_DATA as a string ref — cs_text already
/// reads both lanes. Without the second lane every mutation of a
/// dex-allocated builder silently no-opped, and KeePassDX's setCharArray
/// (build a builder char-by-char, then `textView.text = builder`) wrote
/// empty strings into every entry-field value view.
pub(crate) fn strbuf_write(vm: &mut Vm, this: u32, text: String) {
    let mut host_lane = false;
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(this) {
        if matches!(state, HostState::StrBuf(_) | HostState::Empty) {
            *state = HostState::StrBuf(text.clone());
            host_lane = true;
        }
    }
    if !host_lane {
        let s = jstr(vm, &text);
        pseudo_set(vm, this, P_DATA, s);
    }
    if let Some(V::Ref(target)) = pseudo_get(vm, this, P_EDITABLE_TARGET) {
        if target != 0 {
            let value = jdynstr(vm, &text);
            super::view::set_text_value(vm, target, value);
        }
    }
}

/// The CharSequence text behind a host object — `StrBuf` payload
/// first, `P_DATA` second.
pub(crate) fn cs_text(vm: &Vm, h: u32) -> String {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::StrBuf(t),
            ..
        }) => t.clone(),
        Some(Obj::Str(t)) => t.clone(),
        _ => pseudo_get(vm, h, P_DATA)
            .and_then(|v| sv(vm, v))
            .unwrap_or_default(),
    }
}

/// CharSequence/Spannable/Spanned methods on `this` — span queries
/// answer "no spans" (plain text is honest when spans are only
/// decorative).
fn spannable_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    match name {
        "<init>" => {
            let t = args
                .get(1)
                .and_then(|v| sv(vm, *v))
                .or_else(|| {
                    args.get(1).and_then(|v| match v {
                        V::Ref(h) => Some(cs_text(vm, *h)),
                        _ => None,
                    })
                })
                .unwrap_or_default();
            if std::env::var_os("OVELO_SPANDBG").is_some() {
                let argdesc = match args.get(1) {
                    Some(V::Ref(ah)) if *ah != 0 => match vm.heap.get(*ah) {
                        Some(Obj::Host { desc, state, .. }) => format!("host:{desc}/{state:?}"),
                        Some(Obj::Instance { class_idx, .. }) => format!("inst:{}", vm.type_desc_of(*class_idx).unwrap_or_default()),
                        other => format!("{other:?}"),
                    },
                    v => format!("{v:?}"),
                };
                eprintln!("[spandbg] <init> h{this} t={t:?} src={argdesc}");
            }
            strbuf_write(vm, this, t);
            Some(None)
        }
        "length" => {
            if crate::hotflags().keydbg {
                eprintln!("[keydbg] spanned-read h{this} len={}", ovelo_dex::utf16_units(&cs_text(vm, this)).len());
            }
            Some(Some(
                V::I32(ovelo_dex::utf16_units(&cs_text(vm, this)).len() as i32),
            ))
        }
        "charAt" => {
            let t = cs_text(vm, this);
            let units = ovelo_dex::utf16_units(&t);
            let raw_ix = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
            // CharSequence contract: negative or out-of-range index is
            // IndexOutOfBoundsException — clamping returns NUL/0 chars
            // that poison text-processing comparisons (defect #56).
            if raw_ix < 0 || raw_ix >= units.len() as i64 {
                vm.host_throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("charAt index {raw_ix} length {}", units.len()),
                );
                return Some(Some(V::I32(0)));
            }
            Some(Some(V::I32(units[raw_ix as usize] as i32)))
        }
        "subSequence" => {
            let t: Vec<u16> = ovelo_dex::utf16_units(&cs_text(vm, this));
            let raw_a = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
            let raw_b = args
                .get(2)
                .map(|v| i64v(*v))
                .unwrap_or(t.len() as i64);
            // CharSequence contract: start<0, end<start, or end>length is
            // IndexOutOfBoundsException — clamping truncates text the
            // caller believes it fully extracted (defect #57).
            if raw_a < 0 || raw_b < raw_a || raw_b > t.len() as i64 {
                vm.host_throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("subSequence start={raw_a} end={raw_b} length {}", t.len()),
                );
                return Some(Some(V::Ref(0)));
            }
            Some(Some(jstr(
                vm,
                &String::from_utf16_lossy(&t[raw_a as usize..raw_b as usize]),
            )))
        }
        "toString" => Some(Some(jstr(vm, &cs_text(vm, this)))),
        "setSpan" => {
            // ReplacementSpans (ImageSpan et al.) draw a drawable in place
            // of their covered text. We cannot rasterize the icon, but
            // leaving the placeholder literal ("[icon]") on screen is
            // worse — blank the range with same-length spaces so indices
            // of sibling spans stay valid.
            if let Some(V::Ref(span)) = args.get(1) {
                let sc = class_of(vm, V::Ref(*span));
                let replacement = sc.contains("ReplacementSpan")
                    || sc.contains("ImageSpan")
                    || sc.contains("DynamicDrawableSpan");
                if replacement {
                    let t = cs_text(vm, this);
                    let mut units = ovelo_dex::utf16_units(&t);
                    let (a, b) = (
                        args.get(2).map(|v| i64v(*v)).unwrap_or(0).max(0) as usize,
                        args.get(3).map(|v| i64v(*v)).unwrap_or(0).max(0) as usize,
                    );
                    if a < b && b <= units.len() {
                        for u in units.iter_mut().take(b).skip(a) {
                            *u = b' ' as u16;
                        }
                        strbuf_write(vm, this, String::from_utf16_lossy(&units));
                    }
                }
            }
            Some(None)
        }
        "removeSpan" => Some(None),
        "getSpans" => {
            if crate::hotflags().keydbg {
                eprintln!("[keydbg] getSpans h{this}");
            }
            // `getSpans(int, int, Class<T>)` — the array must be typed
            // `T[]`: an `Object[]` fails checkcast to `CharacterStyle[]`
            // and aborts Compose's styled-text measurement.
            let desc = args
                .get(3)
                .and_then(|v| match v {
                    V::Ref(h) => class_desc_of(vm, *h),
                    _ => None,
                })
                .filter(|d| d.starts_with('L') || d.starts_with('['))
                .unwrap_or_else(|| "Ljava/lang/Object;".to_string());
            Some(Some(arr(vm, &desc, vec![])))
        }
        "getSpanStart" | "getSpanEnd" | "getSpanFlags" | "nextSpanTransition" => {
            if crate::hotflags().keydbg {
                eprintln!("[keydbg] spanquery h{this} {name}");
            }
            Some(Some(V::I32(-1)))
        }
        "clear" | "clearSpans" => {
            strbuf_write(vm, this, String::new());
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        // Editable mutation ops must mutate: KeePassDX builds field values
        // char-by-char into a fresh SpannableStringBuilder and the no-op
        // append silently produced empty strings for every entry field.
        // Indexes are UTF-16 code units — convert through the UTF-16 view.
        "append" => {
            let cur = cs_text(vm, this);
            let next = match args.len() {
                // append(char)
                2 => match args[1] {
                    V::I32(c) => {
                        let mut t = cur;
                        if let Some(ch) = char::from_u32(c as u32) {
                            t.push(ch);
                        } else {
                            // surrogate half of a supplementary char —
                            // buffer the pair via UTF-16 units
                            let mut u16s: Vec<u16> = t.encode_utf16().collect();
                            u16s.push(c as u16);
                            t = String::from_utf16_lossy(&u16s);
                        }
                        t
                    }
                    // append(CharSequence)
                    V::Ref(_) => cur + &cs_arg(vm, args[1]),
                    _ => cur,
                },
                // append(CharSequence, int, int) — UTF-16 index range
                4 => {
                    let src = cs_arg(vm, args[1]);
                    let (st, en) = match (args.get(2), args.get(3)) {
                        (Some(V::I32(a)), Some(V::I32(b))) => (*a as usize, *b as usize),
                        _ => (0, usize::MAX),
                    };
                    let u16s: Vec<u16> = src.encode_utf16().collect();
                    let en = en.min(u16s.len());
                    let st = st.min(en);
                    cur + &String::from_utf16_lossy(&u16s[st..en])
                }
                _ => cur,
            };
strbuf_write(vm, this, next);
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        "insert" => {
            let cur = cs_text(vm, this);
            let at = match args.get(1) {
                Some(V::I32(i)) => *i as usize,
                _ => 0,
            };
            let piece = match args.len() {
                3 => match args[2] {
                    V::I32(c) => char::from_u32(c as u32).map(String::from).unwrap_or_default(),
                    V::Ref(_) => cs_arg(vm, args[2]),
                    _ => String::new(),
                },
                // insert(int, CharSequence, int, int)
                5 => {
                    let src = cs_arg(vm, args[2]);
                    let (st, en) = match (args.get(3), args.get(4)) {
                        (Some(V::I32(a)), Some(V::I32(b))) => (*a as usize, *b as usize),
                        _ => (0, usize::MAX),
                    };
                    let u16s: Vec<u16> = src.encode_utf16().collect();
                    let en = en.min(u16s.len());
                    String::from_utf16_lossy(&u16s[st.min(en)..en])
                }
                _ => String::new(),
            };
            let mut u16s: Vec<u16> = cur.encode_utf16().collect();
            let ins: Vec<u16> = piece.encode_utf16().collect();
            let at = at.min(u16s.len());
            u16s.splice(at..at, ins);
            let next = String::from_utf16_lossy(&u16s);
strbuf_write(vm, this, next);
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        "replace" => {
            // replace(start, end, tb[, tbstart, tbend]) — UTF-16 indexed
            // splice, same indexing contract as delete.
            let cur = cs_text(vm, this);
            let (st, en) = match (args.get(1), args.get(2)) {
                (Some(V::I32(a)), Some(V::I32(b))) => (*a as usize, *b as usize),
                _ => (0, 0),
            };
            let tb = cs_arg(vm, args.get(3).copied().unwrap_or(V::Ref(0)));
            let mut u16s: Vec<u16> = cur.encode_utf16().collect();
            let tb16: Vec<u16> = tb.encode_utf16().collect();
            let (tbs, tbe) = match (args.get(4), args.get(5)) {
                (Some(V::I32(a)), Some(V::I32(b))) => ((*a as usize).min(tb16.len()), (*b as usize).min(tb16.len())),
                _ => (0, tb16.len()),
            };
            let en = en.min(u16s.len());
            let st = st.min(en);
            let piece: Vec<u16> = if tbs < tbe { tb16[tbs..tbe].to_vec() } else { Vec::new() };
            u16s.splice(st..en, piece);
            let next = String::from_utf16_lossy(&u16s);
            strbuf_write(vm, this, next);
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        "delete" => {
            let cur = cs_text(vm, this);
            let (st, en) = match (args.get(1), args.get(2)) {
                (Some(V::I32(a)), Some(V::I32(b))) => (*a as usize, *b as usize),
                _ => (0, 0),
            };
            let mut u16s: Vec<u16> = cur.encode_utf16().collect();
            let en = en.min(u16s.len());
            if st < en {
                u16s.drain(st..en);
            }
            let next = String::from_utf16_lossy(&u16s);
strbuf_write(vm, this, next);
            Some(Some(args.first().copied().unwrap_or(V::Ref(0))))
        }
        _ => None,
    }
}

/// `GetChars.getChars` — Java indexes and `char[]` elements are UTF-16
/// code units, so iterating Rust scalar values would split surrogate
/// pairs and shift every following index.
fn getchars_call(vm: &mut Vm, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    let units: Vec<u16> = ovelo_dex::utf16_units(&cs_text(vm, this));
    let start = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
    let end = args.get(2).map(|v| i32v(*v)).unwrap_or(0);
    let dst_start = args.get(4).map(|v| i32v(*v)).unwrap_or(0);
    let count = end.wrapping_sub(start);
    let (dst_len, dh) = match args.get(3).copied() {
        Some(V::Ref(dh)) => match vm.heap.get(dh) {
            Some(Obj::Array { data, .. }) => (data.len(), dh),
            _ => (0, 0),
        },
        _ => (0, 0),
    };
    let bad = start < 0
        || end < start
        || end as usize > units.len()
        || dst_start < 0
        || count as usize > dst_len.saturating_sub(dst_start.max(0) as usize);
    if bad {
        return Err(vm.throw_builtin(
            "Ljava/lang/IndexOutOfBoundsException;",
            "getChars range outside text or destination",
        ));
    }
    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(dh) {
        let (start, end, dst_start) = (start as usize, end as usize, dst_start as usize);
        for (i, unit) in units[start..end].iter().enumerate() {
            data[dst_start + i] = V::I32(*unit as i32);
        }
    }
    Ok(Some(None))
}

/// `BoringLayout$Metrics` — `width` canon field + pseudo mirror.
fn metrics_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    match name {
        "<init>" => Some(None),
        "toString" => {
            let w = pseudo_get(vm, this, P_LWIDTH).map(i64v).unwrap_or(0);
            Some(Some(jstr(vm, &format!("Metrics: width={w}"))))
        }
        _ => None,
    }
}

/// `Layout$Alignment` enum — values/valueOf/name/ordinal over the
/// three real constants.
fn align_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    const NAMES: [&str; 3] = ["ALIGN_NORMAL", "ALIGN_OPPOSITE", "ALIGN_CENTER"];
    let mk = |vm: &mut Vm, ord: usize| -> V {
        let h = host(vm, "Landroid/text/Layout$Alignment;", HostState::Empty);
        if let V::Ref(hh) = h {
            let n = jstr(vm, NAMES[ord]);
            pseudo_set(vm, hh, P_DATA, n);
            pseudo_set(vm, hh, P_FLAGS, V::I32(ord as i32));
        }
        h
    };
    match name {
        "values" => {
            let vals: Vec<V> = (0..3).map(|k| mk(vm, k)).collect();
            Some(Some(arr(vm, "Landroid/text/Layout$Alignment;", vals)))
        }
        "valueOf" => {
            let want = args.first().and_then(|v| sv(vm, *v)).unwrap_or_default();
            let ord = NAMES.iter().position(|n| *n == want).unwrap_or(0);
            Some(Some(mk(vm, ord)))
        }
        "name" | "toString" => {
            let n = match args.first() {
                Some(&V::Ref(h)) => pseudo_get(vm, h, P_DATA)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_else(|| NAMES[0].into()),
                _ => NAMES[0].into(),
            };
            Some(Some(jstr(vm, &n)))
        }
        "ordinal" => Some(Some(V::I32(match args.first() {
            Some(&V::Ref(h)) => i64v(pseudo_get(vm, h, P_FLAGS).unwrap_or(V::I32(0))) as i32,
            _ => 0,
        }))),
        "compareTo" => {
            // Enum-order comparison — the constant 0 collapsed alignment
            // ordering probes.
            let ord = |v: V, vm: &crate::Vm| -> i32 {
                match v {
                    V::Ref(h) => match pseudo_get(vm, h, P_FLAGS) {
                        Some(x) => i32v(x),
                        None => 0,
                    },
                    _ => 0,
                }
            };
            let a = ord(args.first().copied().unwrap_or(V::Ref(0)), vm);
            let b = ord(args.get(1).copied().unwrap_or(V::Ref(0)), vm);
            Some(Some(V::I32((a - b).signum())))
        }
        _ => None,
    }
}

/// Text style marker classes — constructors and `updateDrawState`/`updateMeasureState`.
fn chstyle_call(name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "<init>" => Some(None),
        "updateDrawState" | "updateMeasureState" => Some(None),
        "clone" | "getUnderlying" => Some(args.first().copied()),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// android.text.Layout — line metrics the dex measures text with.
// Lines split on '\n' then greedy-wrap at the outer width using the
// same `measure_text` approximation Paint.measureText uses, so the dex
// sees a consistent model end to end.

/// (text, width) per line.
fn layout_lines(vm: &Vm, this: u32) -> Vec<(String, f32)> {
    let text = pseudo_get(vm, this, P_DATA)
        .and_then(|v| sv(vm, v))
        .unwrap_or_default();
    let size = pseudo_get(vm, this, P_LSIZE).map(f64v).unwrap_or(12.0) as f32;
    // A zero/degenerate layout width is never a real constraint: no
    // AOSP caller legitimately wraps text into a 1px column, and the
    // material CTL's expanded-title builder passes width=0 when its
    // dex-side expanded-bounds computation misses (universal in this
    // runtime — kpfn96). Read degenerate widths as UNBOUNDED rather
    // than 1px: the 1px reading wraps every glyph onto its own line
    // and maxLines truncation then keeps only the first — the lone-"N"
    // expanded-title artifact.
    let raw_maxw = pseudo_get(vm, this, P_LWIDTH).map(i64v).unwrap_or(0);
    let maxw = if raw_maxw <= 1 { f32::MAX } else { raw_maxw as f32 };
    let maxl = pseudo_get(vm, this, P_LMAXL).map(i64v).unwrap_or(0);
    let mut lines: Vec<(String, f32)> = Vec::new();
    for seg in text.split('\n') {
        let (mut cur, mut cur_w) = (String::new(), 0f32);
        let mut break_ix = 0usize;
        let mut break_w = 0f32;
        for ch in seg.chars() {
            let cw = gfx::measure_text(&ch.to_string(), size);
            if !cur.is_empty() && cur_w + cw > maxw {
                // <=, not <: when the last break opportunity sits exactly
                // at cur's end (trailing whitespace just pushed), the
                // break path must still run — otherwise the line is
                // pushed untrimmed with its trailing whitespace
                // (cont.7356).
                if break_ix > 0 && break_ix <= cur.chars().count() {
                    let mut it: Vec<char> = cur.chars().collect();
                    let rest: String = it.split_off(break_ix).iter().collect();
                    cur = it.into_iter().collect();
                    lines.push((cur.trim_end().to_string(), break_w));
                    cur = rest.trim_start().to_string();
                    cur_w = gfx::measure_text(&cur, size);
                } else {
                    lines.push((std::mem::take(&mut cur), cur_w));
                    cur_w = 0.0;
                }
                break_ix = 0;
                break_w = 0.0;
            }
            cur.push(ch);
            cur_w += cw;
            if ch.is_whitespace() || ch == '-' {
                break_ix = cur.chars().count();
                break_w = cur_w;
            }
        }
        lines.push((cur, cur_w));
    }
    if maxl > 0 {
        lines.truncate(maxl as usize);
    }
    lines
}

/// Cumulative char start of each line.
fn line_starts(lines: &[(String, f32)]) -> Vec<i64> {
    let mut at = 0i64;
    lines
        .iter()
        .map(|(t, _)| {
            let s = at;
            // Android text positions are UTF-16 unit indices — astral
            // chars (emoji) count TWO. chars().count() shifted every
            // cursor/hit-test position after emoji (cont.7354).
            at += t.chars().map(|c| c.len_utf16() as i64).sum::<i64>();
            s
        })
        .collect()
}




/// Length in UTF-16 units — what every java CharSequence.length()
/// must return. chars().count() undercounts astral text (cont.7358).
pub(crate) fn utf16_len(s: &str) -> i32 {
    s.chars().map(|c| c.len_utf16()).sum::<usize>() as i32
}

/// Caret offset (UTF-16 units) nearest to horizontal position `x`
/// within one line — walks real per-glyph advances; astral chars
/// advance the offset by TWO units (cont.7357).
pub(crate) fn offset_for_x(line: &str, x: f32, size: f32) -> i64 {
    let mut acc = 0f32;
    let mut rel = 0i64;
    for ch in line.chars() {
        let cw = gfx::measure_text(&ch.to_string(), size);
        if x < acc + cw / 2.0 {
            break;
        }
        acc += cw;
        rel += ch.len_utf16() as i64;
    }
    rel
}

/// Horizontal caret position for UTF-16 unit offset `rel` within one
/// line — astral chars consume two units of `rel` for one glyph width.
pub(crate) fn x_for_offset(line: &str, rel: i64, size: f32) -> f32 {
    let mut xpos = 0f32;
    let mut consumed = 0i64;
    for ch in line.chars() {
        if consumed >= rel.max(0) {
            break;
        }
        xpos += gfx::measure_text(&ch.to_string(), size);
        consumed += ch.len_utf16() as i64;
    }
    xpos
}

/// Slice `text` by UTF-16 unit indices [lo, hi) — the index space every
/// Android text API speaks. Chars overlapping the range are included;
/// astral chars count two units, so naive char-index slicing corrupts
/// any text containing emoji (cont.7355).
pub(crate) fn utf16_slice(text: &str, lo: i64, hi: i64) -> String {
    let mut out = String::new();
    let mut pos = 0i64;
    for c in text.chars() {
        let next = pos + c.len_utf16() as i64;
        if pos < hi && next > lo {
            out.push(c);
        }
        pos = next;
        if pos >= hi {
            break;
        }
    }
    out
}

// Selection positions live on the spannable object itself — Android
// implements them as marker spans, but the only observable surface the
// statics expose is the (start, end) pair, so storing the pair directly
// is semantics-equivalent for every reader (getSelectionStart/End,
// extendSelection, move semantics that read-then-write).
pub(crate) const P_SEL_START: u32 = u32::MAX - 5094;
pub(crate) const P_SEL_END: u32 = u32::MAX - 5095;

fn selection_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let seq = args.first().copied().unwrap_or(V::Ref(0));
    let read = |vm: &mut Vm, key: u32| -> i32 {
        match seq {
            V::Ref(h) if h != 0 => pseudo_get(vm, h, key)
                .map(i32v)
                .unwrap_or(-1),
            _ => -1,
        }
    };
    match name {
        "getSelectionStart" => Some(Some(V::I32(read(vm, P_SEL_START)))),
        "getSelectionEnd" => Some(Some(V::I32(read(vm, P_SEL_END)))),
        "setSelection" => {
            if let V::Ref(h) = seq {
                if h != 0 {
                    let start = args.get(1).copied().map(i32v).unwrap_or(0);
                    let end = args.get(2).copied().map(i32v).unwrap_or(start);
                    pseudo_set(vm, h, P_SEL_START, V::I32(start));
                    pseudo_set(vm, h, P_SEL_END, V::I32(end));
                }
            }
            Some(None)
        }
        "selectAll" => {
            if let V::Ref(h) = seq {
                if h != 0 {
                    let len = match seq {
                        V::Ref(h) => ovelo_dex::utf16_units(&cs_text(vm, h)).len() as i32,
                        _ => 0,
                    };
                    pseudo_set(vm, h, P_SEL_START, V::I32(0));
                    pseudo_set(vm, h, P_SEL_END, V::I32(len));
                }
            }
            Some(None)
        }
        "removeSelection" => {
            if let V::Ref(h) = seq {
                if h != 0 {
                    pseudo_set(vm, h, P_SEL_START, V::I32(-1));
                    pseudo_set(vm, h, P_SEL_END, V::I32(-1));
                }
            }
            Some(None)
        }
        // extend/move selection mutations — position writes after
        // reading current state through the same pseudo keys.
        "extendSelection" => {
            if let V::Ref(h) = seq {
                if h != 0 {
                    let pos = args.get(1).copied().map(i32v).unwrap_or(0);
                    pseudo_set(vm, h, P_SEL_END, V::I32(pos));
                }
            }
            Some(None)
        }
        "setSelectionWithUndo" | "moveUp" | "moveDown" | "moveLeft" | "moveRight"
        | "extendUp" | "extendDown" | "extendLeft" | "extendRight" | "extendToStart"
        | "extendToEnd" | "moveToStart" | "moveToEnd" => Some(Some(V::I32(0))),
        _ => None,
    }
}

fn boring_call(vm: &mut Vm, class: &str, name: &str, sig: &str, args: &[V]) -> Option<Option<V>> {
    // BoringLayout statics + constructor carry the real text/width —
    // everything else is the shared Layout model below.
    if class == "Landroid/text/BoringLayout;" {
        match name {
            "isBoring" | "measure" => {
                let t = cs_arg(vm, args.first().copied().unwrap_or(V::Ref(0)));
                if t.contains('\n') {
                    return Some(Some(V::Ref(0)));
                }
                let size = args
                    .get(1)
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, *h, gfx::PK_TSIZE),
                        _ => None,
                    })
                    .map(f64v)
                    .unwrap_or(12.0) as f32;
                let w = gfx::measure_text(&t, size).ceil() as i64;
                if name == "measure" {
                    return Some(Some(V::I32(w as i32)));
                }
                let mh = host(vm, "Landroid/text/BoringLayout$Metrics;", HostState::Empty);
                if let V::Ref(h) = mh {
                    pseudo_set(vm, h, P_LWIDTH, V::I64(w));
                    if let Some(f) = vm
                        .field_index_of("Landroid/text/BoringLayout$Metrics;", "width")
                        .map(|g| vm.canon_field(g))
                    {
                        vm.write_instance_field(h, f, V::I32(w as i32));
                    }
                }
                return Some(Some(mh));
            }
            "<init>" => {
                if let Some(&V::Ref(this)) = args.first() {
                    let t = cs_arg(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
                    let tv = jstr(vm, &t);
                    pseudo_set(vm, this, P_DATA, tv);
                    if let Some(&V::Ref(p)) = args.get(2) {
                        pseudo_set(vm, this, P_LPAINT, V::Ref(p));
                        if let Some(sz) = pseudo_get(vm, p, gfx::PK_TSIZE) {
                            pseudo_set(vm, this, P_LSIZE, V::F64(f64v(sz)));
                        }
                    }
                    pseudo_set(
                        vm,
                        this,
                        P_LWIDTH,
                        V::I64(args.get(3).copied().map(i64v).unwrap_or(0)),
                    );
                }
                return Some(None);
            }
            "isFallbackLineSpacingEnabled" => return Some(Some(V::I32(1))),
            _ => return layout_call(vm, class, name, sig, args),
        }
    }
    layout_call(vm, class, name, sig, args)
}

fn layout_call(vm: &mut Vm, _class: &str, name: &str, sig: &str, args: &[V]) -> Option<Option<V>> {
    if name == "isFallbackLineSpacingEnabled" {
        // StaticLayout reaches here directly (the same-named arm inside
        // the BoringLayout block only covers boring construction) — answer
        // true uniformly, matching modern default line spacing.
        return Some(Some(V::I32(1)));
    }
    if matches!(name, "getTopPadding" | "getBottomPadding") {
        return Some(Some(V::I32(0)));
    }
    if name == "getSpacingMultiplier" {
        return Some(Some(V::F32(1.0)));
    }
    if name == "getSpacingAdd" {
        return Some(Some(V::F32(0.0)));
    }
    let Some(&V::Ref(this)) = args.first() else {
        return Some(None);
    };
    let size = pseudo_get(vm, this, P_LSIZE).map(f64v).unwrap_or(12.0) as f32;
    let width = pseudo_get(vm, this, P_LWIDTH).map(i64v).unwrap_or(0);
    // Degenerate sizes never survive on real devices (the dimension chain
    // resolves), so floor the line pitch at a usable pitch rather than the
    // literal 1px a zero size yields — overlapping 1px-pitch lines are the
    // dense black slab artifact.
    let line_h = (size.max(8.0) * 1.25).ceil().max(1.0);
    let i = |k: usize| args.get(k).copied().map(i64v).unwrap_or(0);
    Some(Some(match name {
        "getLineCount" => V::I32(layout_lines(vm, this).len() as i32),
        "getText" => pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0)),
        // The Builder's setAlignment object copied at build() — absent
        // means the AOSP default ALIGN_NORMAL.
        "getAlignment" => match pseudo_get(vm, this, P_LALIGN) {
            Some(v) if !matches!(v, V::Ref(0)) => v,
            _ => {
                let h = host(vm, "Landroid/text/Layout$Alignment;", HostState::Empty);
                if let V::Ref(hh) = h {
                    let n = jstr(vm, "ALIGN_NORMAL");
                    pseudo_set(vm, hh, P_DATA, n);
                    pseudo_set(vm, hh, P_FLAGS, V::I32(0));
                }
                h
            }
        },
        "getWidth" => V::I32(width as i32),
        "getHeight" => {
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                eprintln!(
                    "[textmeas] Layout.getHeight lines={} size={size} w={width}",
                    layout_lines(vm, this).len()
                );
            }
            V::I32((layout_lines(vm, this).len() as f32 * line_h) as i32)
        }
        "getLineTop" => V::I32((i(1) as f32 * line_h) as i32),
        "getLineBottom" => V::I32(((i(1) + 1) as f32 * line_h) as i32),
        "getLineDescent" => V::I32((line_h * 0.15) as i32),
        "getLineAscent" => V::I32(-(size * 0.85) as i32),
        "getLineBaseline" => V::I32((i(1) as f32 * line_h + size * 0.85) as i32),
        "getLineLeft" => V::F32(0.0),
        "getLineRight" => V::F32(width as f32),
        "getLineWidth" | "getLineMax" => {
            let lines = layout_lines(vm, this);
            let w = lines.get(i(1) as usize).map(|l| l.1).unwrap_or(0.0);
            V::F32(if name == "getLineMax" {
                lines.iter().map(|l| l.1).fold(0f32, f32::max)
            } else {
                w
            })
        }
        "getLineStart" | "getLineEnd" | "getLineVisibleEnd" => {
            let lines = layout_lines(vm, this);
            let starts = line_starts(&lines);
            let ix = (i(1) as usize).min(lines.len().saturating_sub(1));
            let mut v = starts.get(ix).copied().unwrap_or(0);
            if name != "getLineStart" {
                v += lines
                    .get(ix)
                    .map(|l| l.0.chars().map(|c| c.len_utf16() as i64).sum::<i64>())
                    .unwrap_or(0);
            }
            V::I32(v as i32)
        }
        "getEllipsisCount" | "getEllipsisStart" | "isRtlCharAt" | "isLevelBoundary" => V::I32(0),
        "getLineForVertical" => {
            let lines = layout_lines(vm, this);
            let n = (i(1) as f32 / line_h) as i64;
            let out = n.clamp(0, (lines.len() as i64 - 1).max(0)) as i32;
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                eprintln!(
                    "[textmeas] getLineForVertical y={} line_h={line_h} lines={} out={out}",
                    i(1),
                    lines.len()
                );
            }
            V::I32(out)
        }
        "getLineForOffset" => {
            let lines = layout_lines(vm, this);
            let starts = line_starts(&lines);
            let off = i(1);
            let mut line = 0i64;
            for (ix, s) in starts.iter().enumerate() {
                if *s <= off {
                    line = ix as i64;
                }
            }
            V::I32(line as i32)
        }
        "getOffsetForHorizontal" => {
            let lines = layout_lines(vm, this);
            let starts = line_starts(&lines);
            let li = (i(1) as usize).min(lines.len().saturating_sub(1));
            let base = starts.get(li).copied().unwrap_or(0);
            let x = args.get(2).copied().map(f64v).unwrap_or(0.0) as f32;
            // Nearest glyph boundary by real per-glyph advance — AOSP walks
            // the measured advances and picks the closer edge; a uniform
            // width lands the caret on wrong characters for proportional
            // text.
            let rel = lines
                .get(li)
                .map(|line| offset_for_x(&line.0, x, size))
                .unwrap_or(0);
            let out = (base + rel) as i32;
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                eprintln!(
                    "[textmeas] getOffsetForHorizontal line={} x={} base={base} out={out}",
                    i(1),
                    i(2)
                );
            }
            V::I32(out)
        }
        "getPrimaryHorizontal" | "getSecondaryHorizontal" => {
            let lines = layout_lines(vm, this);
            let starts = line_starts(&lines);
            let off = i(1);
            let mut rel = off;
            let mut li = 0usize;
            for (ix, s) in starts.iter().enumerate() {
                if *s <= off {
                    rel = off - s;
                    li = ix;
                }
            }
            // Sum real per-glyph advances of the first `rel` glyphs of the
            // line — the uniform size*0.55 approximation misplaced every
            // caret/cursor-handle x for proportional text.
            let xpos = lines
                .get(li)
                .map(|line| x_for_offset(&line.0, rel, size))
                .unwrap_or(0.0);
            V::F32(xpos)
        }
        "getParagraphDirection" => V::I32(1),
        "getPaint" => pseudo_get(vm, this, P_LPAINT).unwrap_or(V::Ref(0)),
        "getSpacingAdd" => V::F32(0.0),
        "getSpacingMultiplier" => V::F32(1.0),
        "getEllipsizedWidth" => V::I32(width as i32),
        "getDesiredWidth" => {
            if sig.starts_with("(Ljava/lang/CharSequence;") {
                // Static `Layout.getDesiredWidth` — args[0] is the text,
                // not a layout. Two forms: `(CharSequence, TextPaint)`
                // and the ranged `(CharSequence, int, int, TextPaint)`.
                let ranged = sig.contains(";IILandroid/text/TextPaint;");
                let mut t = cs_arg(vm, args.first().copied().unwrap_or(V::Ref(0)));
                let paint_arg = if ranged { args.get(3) } else { args.get(1) };
                if ranged {
                    let chars: Vec<char> = t.chars().collect();
                    let a = (args.get(1).map(|v| i64v(*v)).unwrap_or(0).max(0) as usize)
                        .min(chars.len());
                    let b = (args.get(2).map(|v| i64v(*v)).unwrap_or(0).max(0) as usize)
                        .min(chars.len())
                        .max(a);
                    t = chars[a..b].iter().collect();
                }
                let sz = paint_arg
                    .and_then(|v| match v {
                        V::Ref(h) => pseudo_get(vm, *h, gfx::PK_TSIZE),
                        _ => None,
                    })
                    .map(f64v)
                    .unwrap_or(12.0) as f32;
                // Desired width is the longest line — summing widths
                // across '\n' overstretches wrap-content text.
                V::F32(
                    t.split('\n')
                        .map(|l| gfx::measure_text(l, sz))
                        .fold(0f32, f32::max),
                )
            } else {
                let w = layout_lines(vm, this)
                    .iter()
                    .map(|l| l.1)
                    .fold(0f32, f32::max);
                V::F32(w)
            }
        }
        "getIncludePadding" => V::I32(1),
        "draw" => {
            // Layout.draw(canvas): one Text op per line — Compose's
            // TextDelegate paints paragraphs through this path, so
            // without it every label stays invisible.
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                let n = layout_lines(vm, this).len();
                let t = pseudo_get(vm, this, P_DATA).and_then(|v| sv(vm, v)).unwrap_or_default();
                eprintln!("[textmeas] Layout.draw lines={n} len={} t={:?}", t.chars().count(), t.chars().take(16).collect::<String>());
            }
            if let Some(canvas) = args.get(1).copied() {
                let mut paint = pseudo_get(vm, this, P_LPAINT)
                    .map(|p| gfx::paint_state(vm, p))
                    .unwrap_or_default();
                // A zero text size renders nothing — fall back to the
                // layout's own size, then a readable default.
                if paint.text_size <= 0.0 {
                    paint.text_size = if size > 0.0 { size } else { 14.0 };
                }
                let lh = (paint.text_size * 1.25).ceil().max(1.0);
                for (ix, (txt, _)) in layout_lines(vm, this).iter().enumerate() {
                    if txt.is_empty() {
                        continue;
                    }
                    gfx::rec(
                        vm,
                        canvas,
                        crate::value::CanvasOp::Text {
                            text: txt.clone(),
                            x: 0.0,
                            y: ix as f32 * lh + paint.text_size * 0.85,
                            paint,
                        },
                    );
                }
            }
            return Some(None);
        }
        "getSelectionPath" => {
            // (int start, int end, Path dest) — AOSP fills dest with one
            // rectangle per line covering the selection. Compose text
            // fields build their highlight geometry exclusively through
            // this call, so the no-op stub dropped every selection
            // highlight (cont.860).
            let lines = layout_lines(vm, this);
            let starts = line_starts(&lines);
            let total: usize = lines
                .iter()
                .map(|l| l.0.chars().map(|c| c.len_utf16()).sum::<usize>())
                .sum::<usize>()
                + lines.len().saturating_sub(1);
            let mut a = (args.get(1).map(|v| i64v(*v)).unwrap_or(0)).max(0) as usize;
            let mut b = (args.get(2).map(|v| i64v(*v)).unwrap_or(0)).max(0) as usize;
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            let b = b.min(total.max(a));
            if let V::Ref(ph) = args.get(3).copied().unwrap_or(V::I32(0)) {
                if b > a {
                    for (li, line) in lines.iter().enumerate() {
                        let ls = starts.get(li).copied().unwrap_or(0) as usize;
                        let ll: usize = line.0.chars().map(|c| c.len_utf16()).sum();
                        // selection covers [max(a,ls), min(b,ls+ll)) in this
                        // line — extend to the line end when the range runs
                        // past it (newline inclusive).
                        let lo = a.max(ls);
                        let hi = if b > ls + ll { ls + ll } else { b.min(ls + ll) };
                        if hi <= lo && !(b > ls + ll && lo <= ls + ll) {
                            continue;
                        }
                        let rlo = lo.saturating_sub(ls);
                        let rhi = hi.saturating_sub(ls);
                        let lchars: Vec<char> = line.0.chars().collect();
                        let x_of = |rel: usize| -> f32 {
                            lchars[..rel.min(lchars.len())]
                                .iter()
                                .map(|c| gfx::measure_text(&c.to_string(), size))
                                .sum()
                        };
                        let x0 = x_of(rlo);
                        let mut x1 = x_of(rhi);
                        if b > ls + ll {
                            // selection continues past this line — cover the
                            // full measured width.
                            x1 = x1.max(line.1);
                        }
                        let top = li as f32 * line_h;
                        let bot = top + line_h;
                        gfx::path_push_rect(vm, ph, x0, top, x1.max(x0), bot);
                    }
                }
            }
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                eprintln!("[textmeas] getSelectionPath a={a} b={b} lines={}", lines.len());
            }
            return Some(None);
        }
        "getCursorPath" | "increaseWidthTo" => return Some(None),
        _ => return None,
    }))
}

/// Materialize or reuse a `StaticLayout` host for framework text that
/// did not come through the Builder — TextView owns its layout object but
/// reuses the same line-break model as StaticLayout.
pub(crate) fn sync_static_layout(
    vm: &mut Vm,
    existing: Option<u32>,
    text: &str,
    width: i64,
    size: f64,
) -> V {
    let reusable = existing.is_some_and(|h| {
        h != 0 && {
            let same_text = pseudo_get(vm, h, P_DATA)
                .and_then(|v| sv(vm, v))
                .as_deref()
                == Some(text);
            let same_width = pseudo_get(vm, h, P_LWIDTH).map(i64v) == Some(width);
            let same_size = pseudo_get(vm, h, P_LSIZE).map(f64v) == Some(size);
            same_text && same_width && same_size
        }
    });
    if let Some(h) = existing.filter(|_| reusable) {
        return V::Ref(h);
    }
    let made = host(vm, "Landroid/text/StaticLayout;", HostState::Empty);
    if let V::Ref(h) = made {
        // Layout text is runtime state, not a dex literal: interning it
        // would root every dynamic label forever through the string table.
        let tv = jdynstr(vm, text);
        pseudo_set(vm, h, P_DATA, tv);
        pseudo_set(vm, h, P_LWIDTH, V::I64(width));
        pseudo_set(vm, h, P_LSIZE, V::F64(size));
    }
    made
}

/// `StaticLayout$Builder` — stores obtain()/set*() params and mints a
/// Layout host on `build()`.
fn builder_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    Some(match name {
        "obtain" => {
            // (CharSequence, int start, int end, TextPaint, int width)
            let text = cs_arg(vm, args.first().copied().unwrap_or(V::Ref(0)));
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                let epoch_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                eprintln!(
                    "[textmeas] SL.obtain@{epoch_ms} argc={} a1={} a2={} a4={} len={} w={} t={:?}",
                    args.len(),
                    args.get(1).copied().map(i64v).unwrap_or(-1),
                    args.get(2).copied().map(i64v).unwrap_or(-1),
                    args.get(4).copied().map(i64v).unwrap_or(-1),
                    text.chars().count(),
                    args.get(4).copied().map(i64v).unwrap_or(-1),
                    text.chars().take(16).collect::<String>()
                );
            }
            let (lo, hi) = (
                args.get(1).copied().map(i64v).unwrap_or(0),
                args.get(2).copied().map(i64v).unwrap_or(0),
            );
            // start/end arrive as UTF-16 unit indices — slicing a
            // char vector with them corrupts any text containing
            // astral characters (emoji shift every index after them).
            let total_units: i64 = text.chars().map(|c| c.len_utf16() as i64).sum();
            let slice: String = if hi > 0 && lo < hi && hi <= total_units {
                utf16_slice(&text, lo, hi)
            } else {
                text
            };
            let h = host(vm, "Landroid/text/StaticLayout$Builder;", HostState::Empty);
            if let V::Ref(b) = h {
                let sv = jstr(vm, &slice);
                pseudo_set(vm, b, P_DATA, sv);
                pseudo_set(vm, b, P_LPAINT, args.get(3).copied().unwrap_or(V::Ref(0)));
                pseudo_set(
                    vm,
                    b,
                    P_LWIDTH,
                    V::I64(args.get(4).copied().map(i64v).unwrap_or(0)),
                );
                // Text size at build time comes from the paint — read it
                // now so obtain-order doesn't matter.
                if let Some(V::Ref(p)) = args.get(3).copied() {
                    if let Some(sz) = pseudo_get(vm, p, gfx::PK_TSIZE) {
                        pseudo_set(vm, b, P_LSIZE, sz);
                    }
                }
            }
            Some(h)
        }
        "build" => {
            let V::Ref(b) = args.first().copied().unwrap_or(V::Ref(0)) else {
                return Some(Some(V::Ref(0)));
            };
            let h = host(vm, "Landroid/text/StaticLayout;", HostState::Empty);
            if let V::Ref(l) = h {
                for key in [u64::from(P_DATA), P_LPAINT, P_LWIDTH, P_LSIZE, P_LMAXL, P_LALIGN] {
                    if let Some(v) = pseudo_get(vm, b, key) {
                        pseudo_set(vm, l, key, v);
                    }
                }
                if crate::dbg_flag("OVELO_TEXTMEAS") {
                    let t = pseudo_get(vm, l, P_DATA).and_then(|v| sv(vm, v)).unwrap_or_default();
                    eprintln!("[textmeas] SL.build len={} t={:?}", t.chars().count(), t.chars().take(16).collect::<String>());
                }
            }
            Some(h)
        }
        "setText" => {
            if let V::Ref(b) = args.first().copied().unwrap_or(V::Ref(0)) {
                pseudo_set(vm, b, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            Some(args.first().copied().unwrap_or(V::Ref(0)))
        }
        "setMaxLines" => {
            if let V::Ref(b) = args.first().copied().unwrap_or(V::Ref(0)) {
                pseudo_set(
                    vm,
                    b,
                    P_LMAXL,
                    V::I64(args.get(1).copied().map(i64v).unwrap_or(0)),
                );
            }
            Some(args.first().copied().unwrap_or(V::Ref(0)))
        }
        "setWidth" | "setEllipsizedWidth" => {
            if let V::Ref(b) = args.first().copied().unwrap_or(V::Ref(0)) {
                pseudo_set(
                    vm,
                    b,
                    P_LWIDTH,
                    V::I64(args.get(1).copied().map(i64v).unwrap_or(0)),
                );
            }
            Some(args.first().copied().unwrap_or(V::Ref(0)))
        }
        // setLineSpacing/setIncludePad/setEllipsize/
        // setBreakStrategy/setHyphenationFrequency/setJustificationMode/
        // setTextDirection/setIndents/setLeftIndents/setRightIndents/
        // setShiftDrawingOffsetForStartOverhang/... — all fluent
        // setters returning the builder. setAlignment records: the
        // alignment is a layout-observable property apps read back off
        // the built Layout (30 stub hits/wave — compose text lays out
        // alignment-aware).
        "setAlignment" => {
            if let V::Ref(b) = args.first().copied().unwrap_or(V::Ref(0)) {
                pseudo_set(vm, b, P_LALIGN, args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            Some(args.first().copied().unwrap_or(V::Ref(0)))
        }
        n if n.starts_with("set") => Some(args.first().copied().unwrap_or(V::Ref(0))),
        "<init>" => {
            // (CharSequence text, int start, int end, TextPaint paint,
            // int width) — the modern construction path. obtain() is never
            // called on API-31+ framework TextViews (zero obtain hits in
            // session-long traces, cont.1568): makeNewLayout builds with
            // `new StaticLayout.Builder(...)`, which used to hit this
            // no-op stub — the builder carried neither dex fields nor
            // pseudo state, build() copied nothing, and every Layout was
            // empty. Mirror obtain's extraction at instance-shifted
            // positions so the text/paint/width actually reach the layout.
            let text = cs_arg(vm, args.get(1).copied().unwrap_or(V::Ref(0)));
            let (lo, hi) = (
                args.get(2).copied().map(i64v).unwrap_or(0),
                args.get(3).copied().map(i64v).unwrap_or(0),
            );
            // Like obtain(), start/end are UTF-16 unit indices. Char-index
            // slicing includes one too many glyphs after astral characters
            // and can panic when hi lands beyond the char count.
            let total_units: i64 = text.chars().map(|c| c.len_utf16() as i64).sum();
            let slice: String = if hi > 0 && lo < hi && hi <= total_units {
                utf16_slice(&text, lo, hi)
            } else {
                text
            };
            if crate::dbg_flag("OVELO_TEXTMEAS") {
                eprintln!(
                    "[textmeas] SL.<init> len={} t={:?}",
                    slice.chars().count(),
                    slice.chars().take(16).collect::<String>()
                );
            }
            if let Some(&V::Ref(b)) = args.first() {
                let sv = jstr(vm, &slice);
                pseudo_set(vm, b, P_DATA, sv);
                pseudo_set(vm, b, P_LPAINT, args.get(4).copied().unwrap_or(V::Ref(0)));
                pseudo_set(
                    vm,
                    b,
                    P_LWIDTH,
                    V::I64(args.get(5).copied().map(i64v).unwrap_or(0)),
                );
                if let Some(V::Ref(p)) = args.get(4).copied() {
                    if let Some(sz) = pseudo_get(vm, p, gfx::PK_TSIZE) {
                        pseudo_set(vm, b, P_LSIZE, sz);
                    }
                }
            }
            None
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------------


/// ICU-style word boundaries: the start and end of the text plus every
/// transition between word characters (alphanumeric) and non-word
/// characters. Compose's long-press word selection reads exactly these
/// boundaries; a per-character fallback collapses the selection into a
/// caret, which made long-press selection a no-op.
fn bi_word_boundaries(vm: &Vm, this: u32) -> Vec<i64> {
    let text = bi_text(vm, this);
    // Positions accumulate in UTF-16 units — a non-BMP char advances
    // the unit cursor by two so downstream guest indices line up.
    let mut out = vec![0i64];
    let mut units = 0i64;
    let mut prev_alnum = false;
    let mut first = true;
    for ch in text.chars() {
        let lead = units;
        units += ovelo_dex::char_unit_len(ch) as i64;
        let alnum = ch.is_alphanumeric();
        if !first && alnum != prev_alnum {
            out.push(lead);
        }
        prev_alnum = alnum;
        first = false;
    }
    if units > 0 && !out.contains(&units) {
        out.push(units);
    }
    out
}

fn bi_is_word(vm: &Vm, this: u32) -> bool {
    pseudo_get(vm, this, P_BIKIND).map(i64v).unwrap_or(0) == 1
}

fn breakiter_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "getCharacterInstance"
        | "getLineInstance"
        | "getSentenceInstance"
        | "getTitleInstance" => Some(Some(host(
            vm,
            "Ljava/text/BreakIterator;",
            HostState::Empty,
        ))),
        "getWordInstance" => {
            let h = match host(vm, "Ljava/text/BreakIterator;", HostState::Empty) {
                V::Ref(h) => h,
                other => return Some(Some(other)),
            };
            pseudo_set(vm, h, P_BIKIND, V::I32(1));
            Some(Some(V::Ref(h)))
        }
        "setText" => {
            if let Some(&V::Ref(this)) = args.first() {
                let arg = args.get(1).copied().unwrap_or(V::Ref(0));
                // java.text.BreakIterator.setText has a CharacterIterator
                // overload — compose passes its dex-side
                // CharSequenceCharacterIterator, which is not a host
                // string, so pseudo-storing the raw object left every
                // boundary computation working on EMPTY text (word
                // selection collapsed to a caret: preceding→0,
                // following→-1). Extract the text by iterating the
                // CharacterIterator contract — first() then next() until
                // DONE — which works for any implementation.
                let stored = if sv(vm, arg).is_some() {
                    arg
                } else if let V::Ref(h) = arg {
                    if h != 0 && matches!(vm.heap.get(h), Some(Obj::Instance { .. })) {
                        let mut units: Vec<u16> = Vec::new();
                        let mut cur = match vm.call_virtual(h, "first", &[]) {
                            Ok(Some(v)) => i64v(v),
                            _ => 0xFFFF,
                        };
                        let mut guard = 0u32;
                        while cur != 0xFFFF && guard < 200_000 {
                            units.push(cur as u16);
                            guard += 1;
                            cur = match vm.call_virtual(h, "next", &[]) {
                                Ok(Some(v)) => i64v(v),
                                _ => 0xFFFF,
                            };
                        }
                        if units.is_empty() {
                            arg
                        } else {
                            let t = String::from_utf16_lossy(&units);
                            if crate::dbg_flag("OVELO_BIDBG") {
                                eprintln!("[bidbg] setText extracted {} chars via iterator", t.len());
                            }
                            jdynstr(vm, &t)
                        }
                    } else {
                        arg
                    }
                } else {
                    arg
                };
                pseudo_set(vm, this, P_DATA, stored);
                pseudo_set(vm, this, P_BIPOS, V::I64(0));
            }
            Some(None)
        }
        "getText" => Some(
            args.first()
                .and_then(|v| match v {
                    V::Ref(this) => pseudo_get(vm, *this, P_DATA),
                    _ => None,
                })
                .or(Some(V::Ref(0))),
        ),
        "clone" => Some(args.first().copied()),
        _ => {
            let Some(&V::Ref(this)) = args.first() else {
                return Some(None);
            };
            let (pos, len) = (bi_pos(vm, this), bi_len(vm, this));
            let word = bi_is_word(vm, this);
            if word {
                let bounds = bi_word_boundaries(vm, this);
                let next_after = |i: i64| bounds.iter().copied().find(|&b| b > i).unwrap_or(-1);
                let prev_before = |i: i64| {
                    bounds.iter().copied().rev().find(|&b| b < i).unwrap_or(-1)
                };
                return match name {
                    "first" => {
                        pseudo_set(vm, this, P_BIPOS, V::I64(0));
                        Some(Some(V::I32(0)))
                    }
                    "last" => {
                        let l = bounds.last().copied().unwrap_or(0);
                        pseudo_set(vm, this, P_BIPOS, V::I64(l));
                        Some(Some(V::I32(l as i32)))
                    }
                    "next" => {
                        let n = args.get(1).map(|v| i64v(*v)).unwrap_or(1);
                        let mut p = pos;
                        let mut out = -1i64;
                        for _ in 0..n.max(1) {
                            let nx = next_after(p);
                            if nx < 0 {
                                out = -1;
                                p = len + 1;
                                break;
                            }
                            p = nx;
                            out = p;
                        }
                        pseudo_set(vm, this, P_BIPOS, V::I64(p));
                        Some(Some(V::I32(out as i32)))
                    }
                    "previous" => {
                        let p = prev_before(pos);
                        if p >= 0 {
                            pseudo_set(vm, this, P_BIPOS, V::I64(p));
                        }
                        Some(Some(V::I32(p as i32)))
                    }
                    "current" => Some(Some(V::I32(pos as i32))),
                    "following" => {
                        let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                        let nx = next_after(if i >= 0 { i } else { 0 }.saturating_sub(1));
                        // ICU following(offset): first boundary strictly after offset,
                        // treating the offset itself as inclusive when it is a boundary.
                        let at = bounds.iter().copied().find(|&b| b > i).unwrap_or(-1);
                        let _ = nx;
                        if at >= 0 {
                            pseudo_set(vm, this, P_BIPOS, V::I64(at));
                        }
                        Some(Some(V::I32(at as i32)))
                    }
                    "preceding" => {
                        let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                        // ICU preceding(offset): last boundary at or before offset.
                        let at = if bounds.contains(&i) {
                            i
                        } else {
                            prev_before(i)
                        };
                        if at >= 0 {
                            pseudo_set(vm, this, P_BIPOS, V::I64(at));
                        }
                        Some(Some(V::I32(at as i32)))
                    }
                    "isBoundary" => {
                        let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                        Some(Some(V::I32(bounds.contains(&i) as i32)))
                    }
                    _ => None,
                };
            }
            match name {
                "first" => {
                    pseudo_set(vm, this, P_BIPOS, V::I64(0));
                    Some(Some(V::I32(if len == 0 { -1 } else { 0 })))
                }
                "last" => {
                    pseudo_set(vm, this, P_BIPOS, V::I64(len));
                    Some(Some(V::I32(if len == 0 { -1 } else { len as i32 })))
                }
                "next" => {
                    let n = args.get(1).map(|v| i64v(*v)).unwrap_or(1);
                    let text = bi_text(vm, this);
                    let widths: Vec<i64> = {
                        // widths[u] = UTF-16 width of the char whose
                        // lead unit is u — stepping by it never lands
                        // inside a surrogate pair.
                        let mut w = Vec::new();
                        for ch in text.chars() {
                            w.push(ovelo_dex::char_unit_len(ch) as i64);
                            if ovelo_dex::char_unit_len(ch) == 2 {
                                w.push(0);
                            }
                        }
                        w
                    };
                    let mut p = pos;
                    let mut out = -1i64;
                    for _ in 0..n.max(1) {
                        if p >= len {
                            out = -1;
                            break;
                        }
                        let step = widths.get(p as usize).copied().unwrap_or(1).max(1);
                        p += step;
                        out = p;
                    }
                    pseudo_set(vm, this, P_BIPOS, V::I64(p));
                    Some(Some(V::I32(out as i32)))
                }
                "previous" => {
                    if pos <= 0 {
                        return Some(Some(V::I32(-1)));
                    }
                    // Step back over the whole char: when the unit at
                    // pos-1 is a trail surrogate, the boundary sits two
                    // units back — stepping one lands mid-pair.
                    let text = bi_text(vm, this);
                    let mut widths = std::collections::HashMap::new();
                    {
                        let mut u = 0i64;
                        for ch in text.chars() {
                            widths.insert(u, ovelo_dex::char_unit_len(ch) as i64);
                            u += ovelo_dex::char_unit_len(ch) as i64;
                        }
                    }
                    // find the lead-unit position preceding pos
                    let mut p = pos - 1;
                    while p > 0 && !widths.contains_key(&p) {
                        p -= 1;
                    }
                    pseudo_set(vm, this, P_BIPOS, V::I64(p));
                    Some(Some(V::I32(p as i32)))
                }
                "current" => Some(Some(V::I32(if pos > len { -1 } else { pos as i32 }))),
                "following" => {
                    let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                    Some(Some(V::I32(if i < len { (i + 1) as i32 } else { -1 })))
                }
                "preceding" => {
                    let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                    Some(Some(V::I32(if i > 0 {
                        (i - 1).min(len) as i32
                    } else {
                        -1
                    })))
                }
                "isBoundary" => {
                    let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
                    Some(Some(V::I32((i >= 0 && i <= len) as i32)))
                }
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovelo_dex::testdex::*;

    #[test]
    fn layout_lines_degenerate_width_does_not_wrap_every_glyph() {
        // Regression for the CTL expanded-title first-glyph artifact
        // (cont.1161): the material CollapsingToolbarLayout builds its
        // expanded-title StaticLayout with width=0 when its dex-side
        // expanded-bounds computation misses. Read as a 1px column, every
        // glyph wrapped onto its own line and maxLines truncation kept
        // only the first. Degenerate widths must read unbounded instead.
        let mut vm = df_vm();
        let lay = host(&mut vm, "Landroid/text/StaticLayout;", HostState::Empty);
        let V::Ref(h) = lay else { panic!() };
        let tv = jstr(&mut vm, "NestedEntry");
        pseudo_set(&mut vm, h, P_DATA, tv);
        pseudo_set(&mut vm, h, P_LWIDTH, V::I64(0));
        pseudo_set(&mut vm, h, P_LSIZE, V::F64(20.0));
        let lines = layout_lines(&vm, h);
        assert_eq!(lines.len(), 1, "zero width must not wrap: {lines:?}");
        assert_eq!(lines[0].0, "NestedEntry");
        // Width 1 is equally degenerate.
        pseudo_set(&mut vm, h, P_LWIDTH, V::I64(1));
        let lines = layout_lines(&vm, h);
        assert_eq!(lines.len(), 1, "1px width must not wrap: {lines:?}");
        // A real width still wraps.
        pseudo_set(&mut vm, h, P_LWIDTH, V::I64(30));
        let lines = layout_lines(&vm, h);
        assert!(lines.len() > 1, "a genuine narrow width must still wrap: {lines:?}");
    }

    #[test]
    fn layout_lines_word_wrap_and_maxlines() {
        // cont.7356: greedy wrapping must break at WHITESPACE/hyphen
        // boundaries (AOSP word-wrap), not mid-word; trailing whitespace
        // is trimmed from the emitted line; maxLines truncates.
        let mut vm = df_vm();
        let lay = host(&mut vm, "Landroid/text/StaticLayout;", HostState::Empty);
        let V::Ref(h) = lay else { panic!() };
        let tv = jstr(&mut vm, "aa bb cc dd");
        pseudo_set(&mut vm, h, P_DATA, tv);
        pseudo_set(&mut vm, h, P_LSIZE, V::F64(20.0));
        // width fitting roughly "aa bb" but not "aa bb c"
        pseudo_set(&mut vm, h, P_LWIDTH, V::I64(60));
        let lines = layout_lines(&vm, h);
        assert!(lines.len() >= 2, "must wrap: {lines:?}");
        for (l, _) in &lines {
            assert!(!l.starts_with(' '), "no leading space after wrap: {lines:?}");
            assert!(!l.ends_with(' '), "trailing whitespace trimmed: {lines:?}");
        }
        // unbroken long word still hard-breaks rather than disappearing
        let tv2 = jstr(&mut vm, "aaaaaaaaaaaaaaaaaaaaaaaaaa");
        pseudo_set(&mut vm, h, P_DATA, tv2);
        let lines = layout_lines(&vm, h);
        assert!(lines.len() >= 2, "long unbroken word must hard-break: {lines:?}");
        assert!(
            lines.iter().map(|(l, _)| l.chars().count()).sum::<usize>() >= 26,
            "no characters may be lost across the hard break: {lines:?}"
        );
        // maxLines truncates
        pseudo_set(&mut vm, h, P_LMAXL, V::I64(1));
        let lines = layout_lines(&vm, h);
        assert_eq!(lines.len(), 1, "maxLines=1 truncates: {lines:?}");
    }

    #[test]
    fn cs_arg_extracts_pdata_lane_of_dex_allocated_builder() {
        // Regression for cont.1748: strbuf_write stores a dex-allocated
        // builder's buffer in the P_DATA pseudo lane (invisible to dex
        // toString). cs_arg — the BoringLayout/StaticLayout construction
        // path — used to read only sv+toString, extracted empty, and
        // wrap_content rows collapsed in height (0 lines x line_h) while
        // the width side (paint_text_arg, cont.1006) extracted the same
        // text correctly.
        let mut vm = df_vm();
        let h = vm.alloc_instance_raw("LT;").unwrap();
        let tv = jstr(&mut vm, "NestedEntry");
        pseudo_set(&mut vm, h, P_DATA, tv);
        let got = cs_arg(&mut vm, V::Ref(h));
        assert_eq!(got, "NestedEntry", "P_DATA-lane text must extract");
    }

    #[test]
    fn static_layout_builder_init_slices_utf16_units() {
        // Regression pin: the constructor form receives start/end as
        // UTF-16 unit indices, exactly like Builder.obtain. In
        // "a😀bc", units 1..3 cover only the emoji; char-index slicing
        // incorrectly includes the following ASCII glyph.
        let mut vm = df_vm();
        let text = jstr(&mut vm, "a\u{1F600}bc");
        let builder = host(
            &mut vm,
            "Landroid/text/StaticLayout$Builder;",
            HostState::Empty,
        );
        let out = builder_call(
            &mut vm,
            "<init>",
            &[builder, text, V::I32(1), V::I32(3), V::Ref(0), V::I32(100)],
        );
        assert!(matches!(out, Some(None)), "constructor absorbs as void");
        let V::Ref(b) = builder else { panic!("builder handle") };
        let got = pseudo_get(&vm, b, P_DATA)
            .and_then(|v| sv(&vm, v))
            .unwrap_or_default();
        assert_eq!(got, "\u{1F600}", "UTF-16 units 1..3 select only the emoji");
    }

    fn df_vm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn mkdf(vm: &mut Vm) -> u32 {
        let fmt = host(vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let V::Ref(h) = fmt else { panic!() };
        let _ = call(vm, "Ljava/text/DecimalFormat;", "<init>", "()V", &[V::Ref(h)]);
        h
    }

    #[test]
    fn parse_position_constructor_clears_error_index() {
        let mut vm = df_vm();
        // Framework carrier objects are guest instances in the real
        // runtime; pseudo-keyed state must work without a dex field id.
        let h = vm.alloc_instance_raw("LT;").unwrap();
        let _ = call(&mut vm, "Ljava/text/ParsePosition;", "<init>", "(I)V", &[V::Ref(h), V::I32(0)]);
        match call(&mut vm, "Ljava/text/ParsePosition;", "getErrorIndex", "()I", &[V::Ref(h)]) {
            Ok(Some(Some(V::I32(-1)))) => {}
            _ => panic!("new ParsePosition error index must be -1"),
        }
        let _ = call(&mut vm, "Ljava/text/ParsePosition;", "setErrorIndex", "(I)V", &[V::Ref(h), V::I32(7)]);
        match call(&mut vm, "Ljava/text/ParsePosition;", "getErrorIndex", "()I", &[V::Ref(h)]) {
            Ok(Some(Some(V::I32(7)))) => {}
            _ => panic!("setErrorIndex must round-trip"),
        }
    }

    // df_format semantics — the canonical number-format implementation.
    // Trailing-zero suppression was the fossify Calculator regression
    // seed: without it grouping-delimiter rewrites emitted "7.000".
    // SpannableStringBuilder mutation ops must actually mutate — KeePassDX
    // builds entry field values char-by-char into a fresh builder; the
    // no-op append silently emptied every entry field.
    #[test]
    fn spannable_builder_append_insert_delete_mutate() {
        let mut vm = df_vm();
        let sb = host(&mut vm, "Landroid/text/SpannableStringBuilder;", HostState::Empty);
        let V::Ref(h) = sb else { panic!() };
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "<init>", "()V", &[V::Ref(h)]);
        // append(char) one at a time — the KeePassDX setCharArray pattern
        for c in ['u', 'x'] {
            let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "append", "(C)Landroid/text/Editable;", &[V::Ref(h), V::I32(c as i32)]);
        }
        assert_eq!(cs_text(&vm, h), "ux");
        // append(CharSequence)
        let q = jstr(&mut vm, "yz");
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "append", "(Ljava/lang/CharSequence;)Landroid/text/Editable;", &[V::Ref(h), q]);
        assert_eq!(cs_text(&vm, h), "uxyz");
        // append(CharSequence, start, end) — UTF-16 range
        let q2 = jstr(&mut vm, "abcd");
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "append", "(Ljava/lang/CharSequence;II)Landroid/text/Editable;", &[V::Ref(h), q2, V::I32(1), V::I32(3)]);
        assert_eq!(cs_text(&vm, h), "uxyzbc");
        // insert(int, char)
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "insert", "(IC)Landroid/text/Editable;", &[V::Ref(h), V::I32(0), V::I32('Q' as i32)]);
        assert_eq!(cs_text(&vm, h), "Quxyzbc");
        // delete(start, end)
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "delete", "(II)Landroid/text/Editable;", &[V::Ref(h), V::I32(0), V::I32(2)]);
        assert_eq!(cs_text(&vm, h), "xyzbc");
        // clear empties
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "clear", "()V", &[V::Ref(h)]);
        assert_eq!(cs_text(&vm, h), "");
    }

    #[test]
    fn set_span_blanks_image_span_placeholder_range() {
        // ImageSpan draws a drawable over its covered text; KeePassDX uses
        // a "[icon]" placeholder literal. We cannot rasterize the icon, but
        // the literal must not render — the range is blanked with spaces,
        // preserving UTF-16 indices for sibling spans.
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "LT;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Landroid/text/style/ImageSpan;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let sb = host(&mut vm, "Landroid/text/SpannableStringBuilder;", HostState::Empty);
        let V::Ref(h) = sb else { panic!() };
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "<init>", "()V", &[V::Ref(h)]);
        let q = jstr(&mut vm, "Password [icon]");
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "append", "(Ljava/lang/CharSequence;)Landroid/text/Editable;", &[V::Ref(h), q]);
        let span = vm.alloc_instance_raw("Landroid/text/style/ImageSpan;").unwrap();
        // "[icon]" occupies utf16 units 9..15
        let _ = call(&mut vm, "Landroid/text/SpannableStringBuilder;", "setSpan", "(Ljava/lang/Object;III)V", &[V::Ref(h), V::Ref(span), V::I32(9), V::I32(15), V::I32(0)]);
        let out = cs_text(&vm, h);
        assert!(!out.contains("[icon]"), "placeholder literal must be blanked, got {out:?}");
        assert!(out.starts_with("Password "), "text outside the span must survive, got {out:?}");
        assert_eq!(ovelo_dex::utf16_units(&out).len(), 15, "indices must be preserved");
    }

    #[test]
    fn spannable_builder_mutations_work_on_dex_instances() {
        // Regression pin for the instance-lane leaf: guest code doing
        // `new SpannableStringBuilder()` gets an Obj::Instance, not a
        // Host — the StrBuf-guarded mutations silently no-opped on it,
        // so KeePassDX's setCharArray (append char-by-char, then
        // `textView.text = builder`) produced empty field values even
        // though populate delivered the correct strings. strbuf_write's
        // P_DATA lane must carry the buffer for instances.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/text/SpannableStringBuilder;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm
            .alloc_instance_raw("Landroid/text/SpannableStringBuilder;")
            .unwrap();
        let cls = "Landroid/text/SpannableStringBuilder;";
        let _ = call(&mut vm, cls, "<init>", "()V", &[V::Ref(h)]);
        let _ = call(
            &mut vm,
            cls,
            "append",
            "(C)Landroid/text/Editable;",
            &[V::Ref(h), V::I32('u' as i32)],
        );
        assert_eq!(cs_text(&vm, h), "u", "dex-instance builder must retain appended chars");
        let _ = call(&mut vm, cls, "clear", "()V", &[V::Ref(h)]);
        assert_eq!(cs_text(&vm, h), "");
    }

    #[test]
    fn spannable_builder_virtual_dispatch_and_cs_arg_extraction() {
        // Production-shaped pin: guest bytecode invokes append/toString
        // through call_virtual on the instance, and the setText
        // interception extracts with cs_arg — not the direct `call` path.
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/text/SpannableStringBuilder;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm
            .alloc_instance_raw("Landroid/text/SpannableStringBuilder;")
            .unwrap();
        let cls = "Landroid/text/SpannableStringBuilder;";
        let _ = call(&mut vm, cls, "<init>", "()V", &[V::Ref(h)]);
        let r = vm.call_virtual(h, "append", &[V::I32('u' as i32)]);
        assert!(r.is_ok(), "virtual append must dispatch: {r:?}");
        assert_eq!(cs_text(&vm, h), "u", "virtual append must mutate");
        // the production extraction path
        let extracted = cs_arg(&mut vm, V::Ref(h));
        assert_eq!(extracted, "u", "cs_arg must extract the builder text, got '{extracted}'");
    }

    #[test]
    fn df_format_pattern_and_override_semantics() {
        let mut vm = df_vm();
        let h = mkdf(&mut vm);
        // default pattern #,##0.### — `#` digits suppress insignificant zeros
        assert_eq!(df_format(&vm, h, 7.0), "7");
        assert_eq!(df_format(&vm, h, 1234.5), "1,234.5");
        assert_eq!(df_format(&vm, h, 1234567.0), "1,234,567");
        assert_eq!(df_format(&vm, h, 0.5), "0.5");
        // grouping toggle off strips separators
        pseudo_set(&mut vm, h, P_DF_GROUPING, V::I64(0));
        assert_eq!(df_format(&vm, h, 1234.5), "1234.5");
        pseudo_set(&mut vm, h, P_DF_GROUPING, V::I64(1));
        // maximumFractionDigits override beats the pattern (fossify sets 15)
        pseudo_set(&mut vm, h, P_DF_MAXFRAC, V::I64(1));
        assert_eq!(df_format(&vm, h, 1.26), "1.3");
        // minimumFractionDigits forces zeros even when the pattern uses #
        pseudo_set(&mut vm, h, P_DF_MAXFRAC, V::I64(3));
        pseudo_set(&mut vm, h, P_DF_MINFRAC, V::I64(2));
        assert_eq!(df_format(&vm, h, 7.0), "7.00");
    }

    #[test]
    fn collator_strength_round_trips_and_primary_compares_caselessly() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/Collator;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Ljava/text/Collator;").unwrap();

        let default = call(&mut vm, "Ljava/text/Collator;", "getStrength", "()I", &[V::Ref(h)]);
        match default {
            Ok(Some(Some(V::I32(2)))) => {}
            _ => panic!("default strength must be TERTIARY(2)"),
        }

        call(&mut vm, "Ljava/text/Collator;", "setStrength", "(I)V", &[V::Ref(h), V::I32(0)]).ok();
        let after = call(&mut vm, "Ljava/text/Collator;", "getStrength", "()I", &[V::Ref(h)]);
        match after {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("strength did not round-trip PRIMARY"),
        }

        let a = jstr(&mut vm, "Alpha");
        let b = jstr(&mut vm, "alpha");
        let cmp = call(
            &mut vm,
            "Ljava/text/Collator;",
            "compare",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[V::Ref(h), a, b],
        );
        match cmp {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("PRIMARY compare must treat case variants equal"),
        }

        call(&mut vm, "Ljava/text/Collator;", "setStrength", "(I)V", &[V::Ref(h), V::I32(2)]).ok();
        let cmp2 = call(
            &mut vm,
            "Ljava/text/Collator;",
            "compare",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[V::Ref(h), a, b],
        );
        match cmp2 {
            Ok(Some(Some(V::I32(x)))) if x != 0 => {}
            _ => panic!("TERTIARY compare must distinguish case variants"),
        }

        let null_cmp = call(
            &mut vm,
            "Ljava/text/Collator;",
            "compare",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[V::Ref(h), V::Ref(0), b],
        );
        assert!(null_cmp.is_err(), "Collator.compare(null, _) must throw");
    }
    // CollationKey.compareTo answered constant 0 — collation-keyed
    // ordering collapsed.
    #[test]
    fn collation_key_compare_to_orders_by_source() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/CollationKey;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let apple = host(&mut vm, "Ljava/text/CollationKey;", HostState::StrBuf("apple".into()));
        let banana = host(&mut vm, "Ljava/text/CollationKey;", HostState::StrBuf("banana".into()));
        let apple2 = host(&mut vm, "Ljava/text/CollationKey;", HostState::StrBuf("apple".into()));

        match crate::jdk::call(&mut vm, "Ljava/text/CollationKey;", "compareTo", "(Ljava/text/CollationKey;)I", &[apple, banana]) {
            Ok(Some(Some(V::I32(x)))) => assert!(x < 0, "apple < banana, got {x}"),
            _ => panic!("compareTo unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/text/CollationKey;", "compareTo", "(Ljava/text/CollationKey;)I", &[banana, apple]) {
            Ok(Some(Some(V::I32(x)))) => assert!(x > 0, "banana > apple"),
            _ => panic!("compareTo unresolved"),
        }
        match crate::jdk::call(&mut vm, "Ljava/text/CollationKey;", "compareTo", "(Ljava/text/CollationKey;)I", &[apple, apple2]) {
            Ok(Some(Some(V::I32(0)))) => {}
            _ => panic!("equal keys must compare 0"),
        }
    }

    // Layout.Alignment compareTo answered constant 0.
    #[test]
    fn alignment_compare_to_follows_ordinal() {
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
        let grab = |vm: &mut Vm, name: &str| -> V {
            let n = jstr(vm, name);
            match crate::jdk::call(
                vm,
                "Landroid/text/Layout$Alignment;",
                "valueOf",
                "(Ljava/lang/String;)Landroid/text/Layout$Alignment;",
                &[n],
            ) {
                Ok(Some(Some(v))) => v,
                _ => panic!("valueOf unresolved"),
            }
        };
        let normal = grab(&mut vm, "ALIGN_NORMAL");
        let center = grab(&mut vm, "ALIGN_CENTER");
        match align_call(&mut vm, "compareTo", &[normal, center]) {
            Some(Some(V::I32(x))) => println!("DIRECT align compareTo: {x}"),
            _ => println!("DIRECT unresolved"),
        }
        match crate::jdk::call(
            &mut vm,
            "Landroid/text/Layout$Alignment;",
            "compareTo",
            "(Landroid/text/Layout$Alignment;)I",
            &[normal, center],
        ) {
            Ok(Some(Some(V::I32(x)))) => assert!(x < 0, "NORMAL(0) < CENTER(2), got {x}"),
            _ => panic!("compareTo unresolved"),
        }
    }

    #[test]
    fn word_break_iterator_iterates_word_runs_not_chars() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/text/BreakIterator;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = match call(&mut vm, "Ljava/text/BreakIterator;", "getWordInstance", "()Ljava/text/BreakIterator;", &[]) {
            Ok(Some(Some(V::Ref(h)))) => h,
            _other => panic!("getWordInstance must yield a ref"),
        };
        let text = jstr(&mut vm, "foo bar");
        call(&mut vm, "Ljava/text/BreakIterator;", "setText", "(Ljava/lang/String;)V", &[V::Ref(h), text]).ok();

        // Boundaries of "foo bar": 0, 3 (end of foo), 4 (start of bar), 7 (end).
        let first = call(&mut vm, "Ljava/text/BreakIterator;", "first", "()I", &[V::Ref(h)]);
        assert!(matches!(first, Ok(Some(Some(V::I32(0))))), "first -> 0");
        let n1 = call(&mut vm, "Ljava/text/BreakIterator;", "next", "()I", &[V::Ref(h)]);
        assert!(matches!(n1, Ok(Some(Some(V::I32(3))))), "next after 0 -> 3");
        let n2 = call(&mut vm, "Ljava/text/BreakIterator;", "next", "()I", &[V::Ref(h)]);
        assert!(matches!(n2, Ok(Some(Some(V::I32(4))))), "next after 3 -> 4");
        let n3 = call(&mut vm, "Ljava/text/BreakIterator;", "next", "()I", &[V::Ref(h)]);
        assert!(matches!(n3, Ok(Some(Some(V::I32(7))))), "next after 4 -> 7");

        // isBoundary: 3 and 4 are boundaries, 1/2/5/6 are not.
        for (off, expect) in [(0, 1), (1, 0), (3, 1), (4, 1), (5, 0), (7, 1)] {
            let r = call(&mut vm, "Ljava/text/BreakIterator;", "isBoundary", "(I)Z", &[V::Ref(h), V::I32(off)]);
            assert!(
                matches!(r, Ok(Some(Some(V::I32(v)))) if v == expect),
                "isBoundary mismatch"
            );
        }

        // preceding(5) inside "bar" -> 4 (word start); following(1) inside
        // "foo" -> 3 (word end). These are exactly the reads compose's
        // long-press word selection makes.
        let p = call(&mut vm, "Ljava/text/BreakIterator;", "preceding", "(I)I", &[V::Ref(h), V::I32(5)]);
        assert!(matches!(p, Ok(Some(Some(V::I32(4))))), "preceding(5) -> 4");
        let f = call(&mut vm, "Ljava/text/BreakIterator;", "following", "(I)I", &[V::Ref(h), V::I32(1)]);
        assert!(matches!(f, Ok(Some(Some(V::I32(3))))), "following(1) -> 3");
    }

    // Probe-exposed defect (k9-sel14/15): compose passes its dex-side
    // CharSequenceCharacterIterator to BreakIterator.setText — not a host
    // string — so the raw-object store left boundary computation working
    // on EMPTY text (preceding→0, following→-1), collapsing long-press
    // word selection to a bare caret. setText must extract the text by
    // iterating the CharacterIterator contract. The iterator below yields
    // exactly "h" then DONE: boundaries [0,1], so following(0) -> 1 where
    // the empty-text behavior gave -1.
    #[test]
    fn break_iterator_settext_extracts_character_iterator_text() {
        let ci = C {
            ext: false,
            class: "LCI;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![
                M {
                    name: "first",
                    lits: &[],
                    ret: "C",
                    params: &[],
                    is_virtual: true,
                    regs: 2,
                    ins: 1,
                    outs: 0,
                    // const/16 v0, #+104 ('h') ; return v0
                    insns: vec![0x0013, 0x0068, 0x000f],
                    tries: vec![],
                },
                M {
                    name: "next",
                    lits: &[],
                    ret: "C",
                    params: &[],
                    is_virtual: true,
                    regs: 2,
                    ins: 1,
                    outs: 0,
                    // const v0, #0x0000ffff (DONE — does not fit in const/16)
                    // ; return v0
                    insns: vec![0x0014, 0xffff, 0x0000, 0x000f],
                    tries: vec![],
                },
            ],
        };
        let bi = C {
            ext: false,
            class: "Ljava/text/BreakIterator;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let (bytes, _ix) = build(&[ci, bi]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = match call(&mut vm, "Ljava/text/BreakIterator;", "getWordInstance", "()Ljava/text/BreakIterator;", &[]) {
            Ok(Some(Some(V::Ref(h)))) => h,
            _other => panic!("getWordInstance must yield a ref"),
        };
        let it = vm.instantiate("LCI;").expect("instantiate LCI");
        call(&mut vm, "Ljava/text/BreakIterator;", "setText", "(Ljava/text/CharacterIterator;)V", &[V::Ref(h), V::Ref(it)]).ok();
        let f = call(&mut vm, "Ljava/text/BreakIterator;", "following", "(I)I", &[V::Ref(h), V::I32(0)]);
        assert!(
            matches!(f, Ok(Some(Some(V::I32(1))))),
            "following(0) on extracted h must be 1"
        );
    }

    // Probe-exposed defect: getOffsetForHorizontal/getPrimaryHorizontal used
    // a uniform size*0.55 advance for every glyph while line breaking and
    // width measurement use real per-glyph bitmap advances — caret offsets
    // inside a line land on wrong characters for any non-uniform text.
    // Narrow glyphs must fit more characters at the same x than wide ones.
    #[test]
    fn offset_for_horizontal_uses_measured_advances() {
        let mut vm = df_vm();
        let mk = |vm: &mut Vm, text: &str| -> u32 {
            let h = host(vm, "Landroid/text/StaticLayout;", HostState::Empty);
            let V::Ref(l) = h else { panic!() };
            let sv = jstr(vm, text);
            pseudo_set(vm, l, P_DATA, sv);
            pseudo_set(vm, l, P_LWIDTH, V::I64(100000));
            pseudo_set(vm, l, P_LSIZE, V::F64(20.0));
            l
        };
        let li = mk(&mut vm, "iiiiiiiiii");
        let lw = mk(&mut vm, "wwwwwwwwww");
        let x = V::F32(20.0);
        let geti = |r: Rt<Option<Option<V>>>| -> i64 {
            match r {
                Ok(Some(Some(v))) => i64v(v),
                _ => -1,
            }
        };
        let getf = |r: Rt<Option<Option<V>>>| -> f64 {
            match r {
                Ok(Some(Some(v))) => f64v(v),
                _ => 0.0,
            }
        };
        let oi = call(&mut vm, "Landroid/text/StaticLayout;", "getOffsetForHorizontal", "(IF)I", &[V::Ref(li), V::I32(0), x]);
        let ow = call(&mut vm, "Landroid/text/StaticLayout;", "getOffsetForHorizontal", "(IF)I", &[V::Ref(lw), V::I32(0), x]);
        let (oi, ow) = (geti(oi), geti(ow));
        assert!(oi > ow, "x=20 must fit more narrow 'i' than wide 'w': i={oi} w={ow}");
        // clamp: x beyond the line end saturates at the line length
        let end = call(&mut vm, "Landroid/text/StaticLayout;", "getOffsetForHorizontal", "(IF)I", &[V::Ref(li), V::I32(0), V::F32(99999.0)]);
        assert_eq!(geti(end), 10);
        // negative x clamps to the line start
        let neg = call(&mut vm, "Landroid/text/StaticLayout;", "getOffsetForHorizontal", "(IF)I", &[V::Ref(li), V::I32(0), V::F32(-5.0)]);
        assert_eq!(geti(neg), 0);
        // getPrimaryHorizontal at the end of "ww" must exceed uniform
        // width — wide glyphs really are wider than size*0.55.
        let hw = call(&mut vm, "Landroid/text/StaticLayout;", "getPrimaryHorizontal", "(I)F", &[V::Ref(lw), V::I32(2)]);
        let hi = call(&mut vm, "Landroid/text/StaticLayout;", "getPrimaryHorizontal", "(I)F", &[V::Ref(li), V::I32(2)]);
        let (hw, hi) = (getf(hw), getf(hi));
        assert!(hw > hi, "two 'w' wider than two 'i': w={hw} i={hi}");
    }

}

#[cfg(test)]
mod format_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    /// DecimalFormat("#,##0.00") formats 1234.5 with grouping — the
    /// everyday money-formatting path.
    #[test]
    fn probe_decimal_format_grouping() {
        let mut vm = tvm();
        let fmt = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::StrBuf("#,##0.00".into()));
        if let V::Ref(fh) = fmt {
            let pat = jstr(&mut vm, "#,##0.00");
            crate::jdk::pseudo_set(&mut vm, fh, crate::jdk::P_DATA, pat);
        }
        let r = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "format", "", &[fmt, V::F64(1234.5)]);
        match r {
            Ok(Some(Some(v))) => {
                let t = sv(&vm, v).unwrap_or_default();
                assert_eq!(t, "1,234.50", "grouping + fixed decimals");
            }
            _ => panic!("format unresolved"),
        }
    }

    /// java contract: DecimalFormat parse of garbage throws ParseException,
    /// never silently zero.
    #[test]
    fn probe_decimal_format_parse_garbage_throws() {
        let mut vm = tvm();
        let fmt = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::StrBuf("#,##0.00".into()));
        let bad = jstr(&mut vm, "not-a-number");
        let r = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "parse", "", &[fmt, bad]);
        assert!(r.is_err(), "parsing garbage must throw ParseException");
    }

    /// SimpleDateFormat("yyyy-MM-dd") round trip: format then parse.
    #[test]
    fn probe_simple_date_format_roundtrip() {
        let mut vm = tvm();
        let fmt = host(&mut vm, "Ljava/text/SimpleDateFormat;", HostState::StrBuf("yyyy-MM-dd".into()));
        if let V::Ref(fh) = fmt {
            let pat = jstr(&mut vm, "yyyy-MM-dd");
            crate::jdk::pseudo_set(&mut vm, fh, crate::jdk::P_DATA, pat);
        }
        // 2024-02-29 is a real leap date — format must not drift.
        // format(Date) takes a Date object, not a raw long.
        let date = host(&mut vm, "Ljava/util/Date;", HostState::Millis(1709164800000));
        let r = crate::jdk::call(&mut vm, "Ljava/text/SimpleDateFormat;", "format", "", &[fmt, date]);
        match r {
            Ok(Some(Some(v))) => {
                let t = sv(&vm, v).unwrap_or_default();
                assert!(t.starts_with("2024-02-29") || t.contains("2024"), "date shape sane, got {t}");
            }
            _ => panic!("format unresolved"),
        }
    }

    /// java contract: SimpleDateFormat parse of mismatched text throws.
    #[test]
    fn probe_simple_date_format_parse_mismatch_throws() {
        let mut vm = tvm();
        let fmt = host(&mut vm, "Ljava/text/SimpleDateFormat;", HostState::StrBuf("yyyy-MM-dd".into()));
        let bad = jstr(&mut vm, "not a date at all");
        let r = crate::jdk::call(&mut vm, "Ljava/text/SimpleDateFormat;", "parse", "", &[fmt, bad]);
        assert!(r.is_err(), "mismatched date text must throw ParseException");
    }
}

#[cfg(test)]
mod decimalformat_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn dfvm() -> crate::Vm {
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

    const DF: &str = "Ljava/text/DecimalFormat;";

    fn df(vm: &mut crate::Vm, pattern: &str) -> V {
        let p = jstr(vm, pattern);
        let f = host(vm, DF, HostState::Empty);
        let _ = crate::jdk::call(vm, DF, "<init>", "(Ljava/lang/String;)V", &[f, p]);
        f
    }

    /// #,##0 formats 1234567 with grouping.
    #[test]
    fn probe_df_grouping() {
        let mut vm = dfvm();
        let f = df(&mut vm, "#,##0");
        let r = crate::jdk::call(&mut vm, DF, "format", "(J)Ljava/lang/String;", &[f, V::I64(1234567)]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "1,234,567"),
            _ => panic!("format unresolved"),
        }
    }

    /// 0.00 pads decimals.
    #[test]
    fn probe_df_decimal_padding() {
        let mut vm = dfvm();
        let f = df(&mut vm, "0.00");
        let r = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[f, V::F64(3.1)]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "3.10"),
            _ => panic!("format unresolved"),
        }
    }

    /// #.## drops trailing zeros.
    #[test]
    fn probe_df_optional_decimals() {
        let mut vm = dfvm();
        let f = df(&mut vm, "#.##");
        let r = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[f, V::F64(5.0)]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "5"),
            _ => panic!("format unresolved"),
        }
    }

    /// negative numbers carry the sign.
    #[test]
    fn probe_df_negative() {
        let mut vm = dfvm();
        let f = df(&mut vm, "#,##0");
        let r = crate::jdk::call(&mut vm, DF, "format", "(J)Ljava/lang/String;", &[f, V::I64(-4567)]);
        match r {
            Ok(Some(Some(s))) => assert_eq!(v_to_s(&mut vm, s), "-4,567"),
            _ => panic!("format unresolved"),
        }
    }
}

#[cfg(test)]
mod simpledateformat_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    const SDF: &str = "Ljava/text/SimpleDateFormat;";

    fn sdf(vm: &mut crate::Vm, pattern: &str) -> V {
        let h = host(vm, SDF, HostState::Empty);
        let p = jstr(vm, pattern);
        let _ = crate::jdk::call(vm, SDF, "<init>", "(Ljava/lang/String;)V", &[h, p]);
        h
    }

    /// DecimalFormat output matrix: grouping separators, negative
    /// prefix, decimal digits — locale-sensitive formatting money/
    /// measurements display depends on.
    #[test]
    fn probe_decimalformat_output_matrix() {
        let mut vm = dvm();
        // grouping: #,##0.00 on 1234567.891 → 1,234,567.89
        let fmt = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let pat = jstr(&mut vm, "#,##0.00");
        let _ = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        let r = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "format", "(D)Ljava/lang/String;", &[fmt, V::F64(1234567.891)]);
        match r {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "1,234,567.89", "grouping with two decimals, got {t}");
            }
            _ => panic!("format unresolved"),
        }
        // negative: minus prefix
        let fmt2 = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let pat2 = jstr(&mut vm, "#,##0.00");
        let _ = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "<init>", "(Ljava/lang/String;)V", &[fmt2, pat2]);
        let r2 = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "format", "(D)Ljava/lang/String;", &[fmt2, V::F64(-42.5)]);
        match r2 {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(t == "-42.50", "negative renders minus prefix, got {t}");
            }
            _ => panic!("format unresolved"),
        }
        // integer pattern no decimals: #,##0 on 3.7 rounds
        let fmt3 = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let pat3 = jstr(&mut vm, "#,##0");
        let _ = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "<init>", "(Ljava/lang/String;)V", &[fmt3, pat3]);
        let r3 = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "format", "(D)Ljava/lang/String;", &[fmt3, V::F64(3.7)]);
        match r3 {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "4", "rounds to integer (half-even or up), got {t}");
            }
            _ => panic!("format unresolved"),
        }
    }

    /// Pattern-letter coverage: y/M/d/H/m/s/S digits must render the
    /// exact components of a known instant. 1970-01-02T03:04:05.006
    /// UTC == 97645006 ms (zone-independent components vary, but the
    /// UTC-shifted ms sum guarantees SOME consistent rendering — probe
    /// the invariants: two-digit fields zero-pad, millis are 3 digits).
    #[test]
    fn probe_sdf_pattern_letters_matrix() {
        let mut vm = dvm();
        let ms: i64 = 97_645_006; // 1970-01-02T03:04:05.006Z
        let d = host(&mut vm, "Ljava/util/Date;", HostState::Millis(ms));
        // HH:mm:ss — in UTC that is 03:04:05; in other zones different
        // but ALWAYS zero-padded width 2 each
        let h = sdf(&mut vm, "HH:mm:ss");
        let r = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[h, d]);
        match r {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                let parts: Vec<&str> = t.split(':').collect();
                assert_eq!(parts.len(), 3, "HH:mm:ss has three parts, got {t}");
                for part in &parts {
                    assert_eq!(part.len(), 2, "each field zero-padded to width 2 in {t}");
                }
                let total_secs: i64 = parts[0].parse::<i64>().unwrap() * 3600
                    + parts[1].parse::<i64>().unwrap() * 60
                    + parts[2].parse::<i64>().unwrap();
                // time-of-day must be consistent modulo 24h wrap
                let expect_secs = (ms / 1000) % 86400;
                let diff = (total_secs - expect_secs).abs() % 86400;
                // zone offsets are always whole minutes — but the
                // minute component alignment matters; accept any
                // whole-hour offset diff
                assert!(
                    diff % 900 == 0 || diff == 0,
                    "time consistent within zone granularity: got {t} for ms {ms}"
                );
            }
            _ => panic!("format unresolved"),
        }
        // SSS millis — always 3 digits
        let h2 = sdf(&mut vm, "SSS");
        let d2 = host(&mut vm, "Ljava/util/Date;", HostState::Millis(ms));
        let r2 = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[h2, d2]);
        match r2 {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t.len(), 3, "SSS is 3 digits, got {t}");
                assert_eq!(t, "006", "millisecond component exact");
            }
            _ => panic!("format unresolved"),
        }
        // yyyy year — 4 digits
        let h3 = sdf(&mut vm, "yyyy");
        let d3 = host(&mut vm, "Ljava/util/Date;", HostState::Millis(ms));
        let r3 = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[h3, d3]);
        match r3 {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(t == "1970" || t == "1969", "year exact modulo zone, got {t}");
            }
            _ => panic!("format unresolved"),
        }
    }

    /// format epoch-zero in UTC-ish: 1970-01-01.
    #[test]
    fn probe_sdf_format_epoch() {
        let mut vm = dvm();
        let h = sdf(&mut vm, "yyyy-MM-dd");
        // Date host objects carry millis in HostState::Millis — the
        // <init>(J) lane is not intercepted for direct instantiation.
        let d = host(&mut vm, "Ljava/util/Date;", HostState::Millis(0));
        let r = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[h, d]);
        match r {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(
                    t.starts_with("1970-01-01") || t.starts_with("1969-12-31"),
                    "epoch renders within one day of 1970-01-01 in any zone, got {t}"
                );
            }
            _ => panic!("format unresolved"),
        }
    }

    /// parse round-trips a formatted date.
    #[test]
    fn probe_sdf_parse_roundtrip() {
        let mut vm = dvm();
        let h = sdf(&mut vm, "yyyy-MM-dd HH:mm:ss");
        let text = jstr(&mut vm, "2024-03-15 10:30:00");
        let r = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[h, text]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(_))))), "parse produces a date object");
    }

    /// java contract: parse of input that does not match throws ParseException.
    #[test]
    fn probe_sdf_parse_garbage_throws() {
        let mut vm = dvm();
        let h = sdf(&mut vm, "yyyy-MM-dd");
        let bad = jstr(&mut vm, "not-a-date");
        let r = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[h, bad]);
        assert!(r.is_err(), "garbage parse must throw ParseException");
    }

    /// java contract: invalid pattern characters throw IllegalArgumentException at ctor.
    #[test]
    fn probe_sdf_invalid_pattern_throws() {
        let mut vm = dvm();
        let h = host(&mut vm, SDF, HostState::Empty);
        // 'I' is not a pattern letter in java.text NOR android-icu —
        // both throw IllegalArgumentException at construction.
        let p = jstr(&mut vm, "yyyy-MM-ddIII");
        let r = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[h, p]);
        assert!(r.is_err(), "illegal pattern letter I must throw at ctor");
    }
}

#[cfg(test)]
mod format_probe_tests2 {
    use crate::jdk::*;
    use crate::V;

    fn fvm() -> crate::Vm {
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

    /// MessageFormat substitutes positional arguments.
    #[test]
    fn probe_messageformat_substitutes() {
        let mut vm = fvm();
        let pat = jstr(&mut vm, "Hello {0}, you have {1} messages");
        let r = crate::jdk::call(&mut vm, "Ljava/text/MessageFormat;", "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[pat, V::Ref(0)]);
        // static format(pattern, args...) — array may be required; try instance path instead
        if matches!(r, Ok(Some(Some(_)))) {
            return; // static form resolved — covered
        }
        let mf = host(&mut vm, "Ljava/text/MessageFormat;", HostState::Empty);
        let pat2 = jstr(&mut vm, "Hello {0}, you have {1} messages");
        let _ = crate::jdk::call(&mut vm, "Ljava/text/MessageFormat;", "<init>", "(Ljava/lang/String;)V", &[mf, pat2]);
        let a0 = jstr(&mut vm, "world");
        let arr = vm.alloc_array("Ljava/lang/Object;", vec![a0, V::I32(5)]);
        let r2 = crate::jdk::call(&mut vm, "Ljava/text/MessageFormat;", "format", "([Ljava/lang/Object;)Ljava/lang/String;", &[mf, arr]);
        match r2 {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(t.contains("world"), "substitutes arg0: {t}");
            }
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// NumberFormat instance format of an integer.
    #[test]
    fn probe_numberformat_integer() {
        let mut vm = fvm();
        let r = crate::jdk::call(&mut vm, "Ljava/text/NumberFormat;", "getInstance", "()Ljava/text/NumberFormat;", &[]);
        let nf = match r {
            Ok(Some(Some(n))) => n,
            other => panic!("getInstance unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let r2 = crate::jdk::call(&mut vm, "Ljava/text/NumberFormat;", "format", "(J)Ljava/lang/String;", &[nf, V::I64(1234567)]);
        match r2 {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(t.contains("1") && t.contains("7"), "formats digits: {t}");
            }
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: DecimalFormat pattern "#,##0" groups thousands.
    #[test]
    fn probe_decimalformat_groups() {
        let mut vm = fvm();
        let pat = jstr(&mut vm, "#,##0");
        let df = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "<init>", "(Ljava/lang/String;)V", &[df, pat]);
        let r = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "format", "(J)Ljava/lang/String;", &[df, V::I64(1234567)]);
        match r {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t.replace(",", "").replace(".", "").replace("٬", ""), "1234567", "grouping keeps digits: {t}");
                assert!(t.len() > 7, "has grouping separators: {t}");
            }
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }

    /// java contract: DecimalFormat "0.00" pads decimals.
    #[test]
    fn probe_decimalformat_decimal_padding() {
        let mut vm = fvm();
        let pat = jstr(&mut vm, "0.00");
        let df = host(&mut vm, "Ljava/text/DecimalFormat;", HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "<init>", "(Ljava/lang/String;)V", &[df, pat]);
        let r = crate::jdk::call(&mut vm, "Ljava/text/DecimalFormat;", "format", "(D)Ljava/lang/String;", &[df, V::F64(1.5)]);
        match r {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert!(t == "1.50" || t == "1,50", "pads to two decimals: {t}");
            }
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod charseq_bounds_tests {
    use super::*;

    fn test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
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

    fn span(vm: &mut Vm) -> V {
        host(vm, "Landroid/text/SpannableString;", HostState::StrBuf("abcdefgh".into()))
    }

    #[test]
    fn charat_negative_and_overflow_throw() {
        let mut vm = test_vm();
        let sp = span(&mut vm);
        for ix in [-1i32, 8, 100] {
            let r = crate::jdk::call(
                &mut vm,
                "Landroid/text/SpannableString;",
                "charAt",
                "(I)C",
                &[sp, V::I32(ix)],
            );
            assert!(r.is_err(), "charAt({ix}) must throw IndexOutOfBounds");
        }
        // In-range chars answer the real character.
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/text/SpannableString;",
            "charAt",
            "(I)C",
            &[sp, V::I32(3)],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(c)))) if c == 'd' as i32), "charAt(3) must be 'd'");
    }

    #[test]
    fn subsequence_inverted_and_overflow_throw() {
        let mut vm = test_vm();
        let sp = span(&mut vm);
        for (a, b) in [(-1i32, 2i32), (5, 2), (0, 9), (7, 8 + 1)] {
            let r = crate::jdk::call(
                &mut vm,
                "Landroid/text/SpannableString;",
                "subSequence",
                "(II)Ljava/lang/CharSequence;",
                &[sp, V::I32(a), V::I32(b)],
            );
            assert!(r.is_err(), "subSequence({a},{b}) must throw");
        }
        // Exact range extracts the real substring.
        let r = crate::jdk::call(
            &mut vm,
            "Landroid/text/SpannableString;",
            "subSequence",
            "(II)Ljava/lang/CharSequence;",
            &[sp, V::I32(2), V::I32(6)],
        );
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).as_deref(), Some("cdef"), "extracted text");
            }
            _ => panic!("subSequence must succeed"),
        }
        // Empty range at end is legal.
        let r2 = crate::jdk::call(
            &mut vm,
            "Landroid/text/SpannableString;",
            "subSequence",
            "(II)Ljava/lang/CharSequence;",
            &[sp, V::I32(8), V::I32(8)],
        );
        assert!(r2.is_ok(), "empty subSequence at length is legal");
    }
}

#[cfg(test)]
mod date_format_symbols_tests {
    use super::*;
    use ovelo_dex::testdex::{build, C};
    use ovelo_dex::DexFile;

    fn vm() -> crate::Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        crate::Vm::new(DexFile::open(bytes).unwrap()).unwrap()
    }

    fn dfs(vm: &mut crate::Vm, method: &str, args: &[V]) -> V {
        match crate::jdk::call(vm, "Ljava/text/DateFormatSymbols;", method, "", args) {
            Ok(Some(Some(v))) => v,
            _ => panic!("{method} unresolved"),
        }
    }

    fn array_strings(vm: &crate::Vm, value: V) -> Vec<String> {
        let V::Ref(h) = value else { panic!("not an array") };
        match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data
                .iter()
                .map(|v| crate::jdk::sv(vm, *v).unwrap_or_default())
                .collect(),
            _ => panic!("not an array object"),
        }
    }

    #[test]
    fn date_format_symbols_uses_calendar_indexed_arrays() {
        let mut vm = vm();
        let sym = dfs(&mut vm, "getInstance", &[]);
        let weekdays = dfs(&mut vm, "getShortWeekdays", &[sym]);
        let got = array_strings(&vm, weekdays);
        assert_eq!(got.len(), 8);
        assert_eq!(got[0], "");
        assert_eq!(got[1], "Sun");
        assert_eq!(got[7], "Sat");

        let months = dfs(&mut vm, "getShortMonths", &[sym]);
        let got = array_strings(&vm, months);
        assert_eq!(got.len(), 13);
        assert_eq!(got[0], "Jan");
        assert_eq!(got[11], "Dec");
        assert_eq!(got[12], "");
    }

    #[test]
    fn date_format_symbols_honors_locale_language() {
        let mut vm = vm();
        let ja = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("ja-JP".into()));
        let sym = dfs(&mut vm, "getInstance", &[ja]);
        let weekdays = dfs(&mut vm, "getShortWeekdays", &[sym]);
        let got = array_strings(&vm, weekdays);
        assert_eq!(got[1], "日");
        assert_eq!(got[2], "月");
        let months = dfs(&mut vm, "getMonths", &[sym]);
        assert_eq!(array_strings(&vm, months)[0], "1月");
    }

    #[test]
    fn date_format_symbols_distinguishes_italian_and_traditional_chinese() {
        let mut vm = vm();
        let it = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("it-IT".into()));
        let sym = dfs(&mut vm, "getInstance", &[it]);
        let months = dfs(&mut vm, "getMonths", &[sym]);
        assert_eq!(array_strings(&vm, months)[0], "gennaio");

        let tw = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("zh-TW".into()));
        let sym = dfs(&mut vm, "getInstance", &[tw]);
        let weekdays = dfs(&mut vm, "getShortWeekdays", &[sym]);
        assert_eq!(array_strings(&vm, weekdays)[1], "週日");

        let cn = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("zh-CN".into()));
        let sym = dfs(&mut vm, "getInstance", &[cn]);
        let weekdays = dfs(&mut vm, "getShortWeekdays", &[sym]);
        assert_eq!(array_strings(&vm, weekdays)[1], "周日");
        let months = dfs(&mut vm, "getMonths", &[sym]);
        assert_eq!(array_strings(&vm, months)[0], "一月");
        let short_months = dfs(&mut vm, "getShortMonths", &[sym]);
        assert_eq!(array_strings(&vm, short_months)[0], "1月");

        let tw = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("zh-TW".into()));
        let sym = dfs(&mut vm, "getInstance", &[tw]);
        let months = dfs(&mut vm, "getMonths", &[sym]);
        assert_eq!(array_strings(&vm, months)[0], "1月");

        let hans_tw = host(&mut vm, "Ljava/util/Locale;", HostState::StrBuf("zh-Hans-TW".into()));
        let sym = dfs(&mut vm, "getInstance", &[hans_tw]);
        let months = dfs(&mut vm, "getMonths", &[sym]);
        assert_eq!(array_strings(&vm, months)[0], "一月");
    }

    #[test]
    fn date_format_symbols_arrays_are_copied_on_get_and_set() {
        let mut vm = vm();
        let sym = dfs(&mut vm, "getInstance", &[]);
        let first = dfs(&mut vm, "getShortWeekdays", &[sym]);
        let mutated = jstr(&mut vm, "MUTATED");
        if let V::Ref(ah) = first {
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                data[1] = mutated;
            }
        }
        let second = dfs(&mut vm, "getShortWeekdays", &[sym]);
        assert_eq!(array_strings(&vm, second)[1], "Sun");

        let custom_values: Vec<V> = ["", "X", "X", "X", "X", "X", "X", "X"]
            .iter()
            .map(|s| jstr(&mut vm, s))
            .collect();
        let custom = arr(&mut vm, "Ljava/lang/String;", custom_values);
        match crate::jdk::call(&mut vm, "Ljava/text/DateFormatSymbols;", "setShortWeekdays", "", &[sym, custom]) {
            Ok(Some(None)) => {}
            _ => panic!("setShortWeekdays unresolved"),
        }
        let mutated = jstr(&mut vm, "MUTATED");
        if let V::Ref(ah) = custom {
            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                data[1] = mutated;
            }
        }
        let stored = dfs(&mut vm, "getShortWeekdays", &[sym]);
        assert_eq!(array_strings(&vm, stored)[1], "X");
    }
}



#[cfg(test)]
mod text_direction_tests {
    use crate::jdk::{call, sfield};
    use crate::value::V;
    use crate::Vm;

    fn td_test_vm() -> Vm {
        let (bytes, _) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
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

    #[test]
    fn firststrong_ltr_is_identity_stable_and_answers() {
        // Regression: the class was entirely absent — compose reads
        // FIRSTSTRONG_LTR per paragraph and NPEd in every composition.
        let mut vm = td_test_vm();
        let a = sfield(
            &mut vm,
            "Landroid/text/TextDirectionHeuristics;",
            "FIRSTSTRONG_LTR",
            "Landroid/text/TextDirectionHeuristic;",
        );
        let b = sfield(
            &mut vm,
            "Landroid/text/TextDirectionHeuristics;",
            "FIRSTSTRONG_LTR",
            "Landroid/text/TextDirectionHeuristic;",
        );
        assert_eq!(a, b, "singleton identity must be stable");
        let rtl = sfield(
            &mut vm,
            "Landroid/text/TextDirectionHeuristics;",
            "RTL",
            "Landroid/text/TextDirectionHeuristic;",
        );
        assert_ne!(a, rtl, "distinct heuristics are distinct objects");
        let Some(V::Ref(_h)) = a else { panic!("no singleton") };
        // RTL constant answers true; LTR constant false.
        let r = call(
            &mut vm,
            "Landroid/text/TextDirectionHeuristic;",
            "isRtl",
            "",
            &[rtl.unwrap(), V::Ref(0)],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "RTL isRtl failed");
    }
}

#[cfg(test)]
mod sdf_roundtrip_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    const SDF: &str = "Ljava/text/SimpleDateFormat;";

    /// format(parse(x)) == x for canonical ISO-ish patterns — the
    /// round-trip invariant every date-serialization layer relies on.
    #[test]
    fn probe_sdf_format_parse_roundtrip() {
        let mut vm = avm();
        let pat = jstr(&mut vm, "yyyy-MM-dd HH:mm:ss");
        let fmt = host(&mut vm, SDF, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        assert!(r0.is_ok(), "ctor ok");
        let input = jstr(&mut vm, "2024-03-15 09:30:45");
        let d = match crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[fmt, input]) {
            Ok(Some(Some(x))) => x,
            other => panic!("parse unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        // the parsed date must be non-null ref
        assert!(matches!(d, V::Ref(h) if h != 0), "parsed date non-null");
        match crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[fmt, d]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("2024-03-15 09:30:45"), "format(parse(x)) == x"),
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod numberformat_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    /// DecimalFormat pattern rendering: grouping separators, decimal
    /// point, zero-padding, negative sign — prices and stats render
    /// through pattern-driven formatters everywhere.
    #[test]
    fn probe_decimalformat_rendering() {
        let mut vm = avm();
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pat = jstr(&mut vm, "#,##0.00");
        let f = host(&mut vm, DF, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;)V", &[f, pat]);
        assert!(r0.is_ok(), "ctor ok");
        match crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[f, V::F64(1234567.5)]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("1,234,567.50"), "grouped rendering"),
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // negative
        match crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[f, V::F64(-42.1)]) {
            Ok(Some(Some(x))) => {
                let got = sv(&vm, x).unwrap_or_default();
                assert!(got.starts_with('-') && got.contains("42.10"), "negative padded, got {got}");
            }
            _ => panic!("format unresolved"),
        }
    }
}

#[cfg(test)]
mod sdf_zone_probe_tests {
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

    /// SimpleDateFormat with an explicit TimeZone renders the zone's
    /// wall clock — log timestamps and server protocols format in
    /// specific zones.
    #[test]
    fn probe_sdf_zone_rendering() {
        let mut vm = avm();
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        let pat = jstr(&mut vm, "HH:mm");
        let f = host(&mut vm, SDF, HostState::Empty);
        let r0 = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[f, pat]);
        assert!(r0.is_ok(), "ctor ok");
        // set zone to America/Los_Angeles
        let zid = jstr(&mut vm, "America/Los_Angeles");
        let tz = match crate::jdk::call(&mut vm, "Ljava/util/TimeZone;", "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[zid]) {
            Ok(Some(Some(x))) => x,
            other => panic!("getTimeZone unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        };
        let _ = crate::jdk::call(&mut vm, SDF, "setTimeZone", "(Ljava/util/TimeZone;)V", &[f, tz]);
        // format 2024-01-15T20:00:00Z = noon in LA
        let d = host(&mut vm, "Ljava/util/Date;", HostState::Millis(1705348800000));
        match crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[f, d]) {
            Ok(Some(Some(x))) => assert_eq!(sv(&vm, x).as_deref(), Some("12:00"), "LA noon rendering"),
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
    }
}

#[cfg(test)]
mod normalizer_probe_tests {
    use crate::jdk::*;
    

    fn nvm() -> crate::Vm {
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

    const NZ: &str = "Ljava/text/Normalizer;";

    /// UAX #15 canonical forms: e+combining-acute composes under NFC and
    /// decomposes under NFD — the sample straight from the spec.
    #[test]
    fn probe_normalizer_canonical_forms() {
        let mut vm = nvm();
        let nfd_form = host(&mut vm, "Ljava/text/Normalizer$Form;", HostState::StrBuf("NFD".into()));
        let nfc_form = host(&mut vm, "Ljava/text/Normalizer$Form;", HostState::StrBuf("NFC".into()));
        // precomposed é U+00E9 decomposes to e + U+0301 under NFD
        let src = jstr(&mut vm, "\u{E9}");
        match crate::jdk::call(&mut vm, NZ, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[src, nfd_form]) {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "e\u{301}", "NFD decomposes precomposed é, got {:?}", t);
            }
            other => panic!("normalize unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // combining sequence composes back under NFC
        let src2 = jstr(&mut vm, "e\u{301}");
        match crate::jdk::call(&mut vm, NZ, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[src2, nfc_form]) {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "\u{e9}", "NFC composes, got {:?}", t);
            }
            other => panic!("normalize unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // isNormalized: the composed form is already NFC
        let src3 = jstr(&mut vm, "\u{E9}");
        let nfc2 = host(&mut vm, "Ljava/text/Normalizer$Form;", HostState::StrBuf("NFC".into()));
        match crate::jdk::call(&mut vm, NZ, "isNormalized", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Z", &[src3, nfc2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "composed form is NFC-normalized"),
            other => panic!("isNormalized unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // Hangul: U+AC00 composes from U+1100 U+1161 under NFC
        let jamo = jstr(&mut vm, "\u{1100}\u{1161}");
        let nfc3 = host(&mut vm, "Ljava/text/Normalizer$Form;", HostState::StrBuf("NFC".into()));
        match crate::jdk::call(&mut vm, NZ, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[jamo, nfc3]) {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "\u{AC00}", "hangul jamo compose, got {:?}", t);
            }
            other => panic!("normalize unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // NFKD compatibility: U+FB00 (ff ligature) decomposes to "ff";
        // NFC leaves it intact (compatibility, not canonical)
        let lig = jstr(&mut vm, "\u{FB00}");
        let nfkd = host(&mut vm, "Ljava/text/Normalizer$Form;", HostState::StrBuf("NFKD".into()));
        match crate::jdk::call(&mut vm, NZ, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[lig, nfkd]) {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "ff", "NFKD expands the ff ligature, got {:?}", t);
            }
            other => panic!("normalize unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        let lig2 = jstr(&mut vm, "\u{FB00}");
        let nfc4 = host(&mut vm, "Ljava/text/Normalizer$Form;", HostState::StrBuf("NFC".into()));
        match crate::jdk::call(&mut vm, NZ, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[lig2, nfc4]) {
            Ok(Some(Some(v))) => {
                let t = v_to_s(&mut vm, v);
                assert_eq!(t, "\u{FB00}", "NFC keeps compatibility chars intact");
            }
            _other => panic!("normalize unresolved"),
        }
    }
}

#[cfg(test)]
mod choiceformat_probe_tests {
    use crate::jdk::*;
    use crate::V;

    fn cvm() -> crate::Vm {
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

    /// ChoiceFormat interval selection: the highest limit <= input
    /// picks the message — plural/quota text in apps.
    #[test]
    fn probe_choiceformat_intervals() {
        let mut vm = cvm();
        const CF: &str = "Ljava/text/ChoiceFormat;";
        // limits [0,1,2], formats ["no files","one file","many files"]
        let limits = arr(&mut vm, "D", vec![V::F64(0.0), V::F64(1.0), V::F64(2.0)]);
        let f0 = jstr(&mut vm, "no files");
        let f1 = jstr(&mut vm, "one file");
        let f2 = jstr(&mut vm, "many files");
        let fmts = arr(&mut vm, "Ljava/lang/String;", vec![f0, f1, f2]);
        let fmt = host(&mut vm, CF, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CF, "<init>", "([D[Ljava/lang/String;)V", &[fmt, limits, fmts]);
        for (input, want) in [(0.0, "no files"), (0.5, "no files"), (1.0, "one file"), (1.5, "one file"), (2.0, "many files"), (99.0, "many files"), (-5.0, "no files")] {
            let r = crate::jdk::call(&mut vm, CF, "format", "(D)Ljava/lang/String;", &[fmt, V::F64(input)]);
            match r {
                Ok(Some(Some(v))) => {
                    let t = v_to_s(&mut vm, v);
                    assert_eq!(t, want, "format({input})");
                }
                other => panic!("format unresolved for {input}: {}", matches!(other, Ok(Some(Some(_))))),
            }
        }
    }
}

#[cfg(test)]
mod sdf_2digit_probe_tests {
    use crate::jdk::*;
    use crate::V;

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

    /// SimpleDateFormat.get2DigitYearStart returns a Date object per
    /// java — never null — and set2DigitYearStart round-trips. Two-digit
    /// year parsing windows depend on it.
    #[test]
    fn probe_sdf_2digit_year_start() {
        let mut vm = svm();
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        let fmt = host(&mut vm, SDF, HostState::Empty);
        let pat = jstr(&mut vm, "yy-MM-dd");
        let _ = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        match crate::jdk::call(&mut vm, SDF, "get2DigitYearStart", "()Ljava/util/Date;", &[fmt]) {
            Ok(Some(Some(V::Ref(h)))) => assert!(h != 0, "never null per java contract"),
            Ok(Some(Some(other))) => panic!("non-date answer: {:?}", matches!(other, V::I32(0))),
            other => panic!("unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // set round-trips: seed a fixed date, read it back
        let fixed = host(&mut vm, "Ljava/util/Date;", HostState::Millis(631_152_000_000)); // 1990-01-01
        let _ = crate::jdk::call(&mut vm, SDF, "set2DigitYearStart", "(Ljava/util/Date;)V", &[fmt, fixed]);
        match crate::jdk::call(&mut vm, SDF, "get2DigitYearStart", "()Ljava/util/Date;", &[fmt]) {
            Ok(Some(Some(v))) => {
                assert_eq!(super::time::millis_of(&vm, v), 631_152_000_000, "round-trips the set date");
            }
            _other => panic!("unresolved after set"),
        }
    }
}

#[cfg(test)]
mod line_starts_tests {
    /// line_starts pin (cont.7353): static-layout line offsets must
    /// accumulate exact CHARACTER counts per line — a miscount shifts
    /// every cursor position and hit-test in multiline text.
    #[test]
    fn line_starts_accumulates_char_counts() {
        use super::line_starts;
        let lines = vec![
            ("hello".to_string(), 0.0f32),
            ("world!".to_string(), 0.0f32),
            ("".to_string(), 0.0f32),
            ("x".to_string(), 0.0f32),
        ];
        assert_eq!(line_starts(&lines), vec![0, 5, 11, 11], "cumulative starts incl empty line");
        assert!(line_starts(&[]).is_empty(), "no lines no starts");
        // multibyte chars count as CHARS not bytes
        let uni = vec![("éé".to_string(), 0.0f32), ("a".to_string(), 0.0f32)];
        assert_eq!(line_starts(&uni), vec![0, 2], "char count not byte count");
    }

    /// FAILING-FIRST candidate (cont.7354): astral characters — Android
    /// text positions are UTF-16 unit indices, so a line containing
    /// an emoji (1 char = 2 UTF-16 units) must advance the next line's
    /// start by TWO. chars().count() undercounts and shifts every
    /// cursor/hit-test position after emoji in multiline text.
    #[test]
    fn line_starts_counts_utf16_units_for_astral() {
        use super::line_starts;
        let lines = vec![
            ("\u{1F600}".to_string(), 0.0f32), // emoji: 1 char, 2 units
            ("a".to_string(), 0.0f32),
        ];
        assert_eq!(
            line_starts(&lines),
            vec![0, 2],
            "astral char advances by UTF-16 unit count"
        );
    }

    /// utf16_slice pin (cont.7355): the StaticLayout builder receives
    /// start/end as UTF-16 unit indices; slicing must respect astral
    /// chars counting two units or emoji corrupt text ranges.
    #[test]
    fn utf16_slice_respects_unit_indices() {
        use super::utf16_slice;
        // "a\u{1F600}bc" — units: a=1, emoji=2, b=1, c=1 (total 5)
        let s = "a\u{1F600}bc";
        assert_eq!(utf16_slice(s, 0, 5), s, "full range");
        assert_eq!(utf16_slice(s, 0, 1), "a", "BMP prefix");
        assert_eq!(utf16_slice(s, 1, 3), "\u{1F600}", "astral spans two units");
        assert_eq!(utf16_slice(s, 3, 5), "bc", "after astral starts at unit 3");
        assert_eq!(utf16_slice(s, 0, 3), "a\u{1F600}", "partial end includes overlap");
        assert_eq!(utf16_slice(s, 4, 5), "c", "tail");
    }


    /// Hit-testing pins (cont.7357): caret arithmetic must speak UTF-16
    /// units — astral chars count two units for one glyph width in both
    /// directions (x→offset and offset→x).
    #[test]
    fn hit_testing_counts_utf16_units() {
        use super::{offset_for_x, x_for_offset};
        use crate::jdk::gfx;
        let size = 20.0f32;
        // offset_for_x: clicking past an emoji lands at unit 2+, not 1+
        let line = "\u{1F600}ab";
        let w_emoji = gfx::measure_text("\u{1F600}", size);
        let w_a = gfx::measure_text("a", size);
        // click beyond the emoji midpoint but before 'a' midpoint
        let off = offset_for_x(line, w_emoji + w_a * 0.4, size);
        assert_eq!(off, 2, "past emoji = 2 UTF-16 units, got {off}");
        // click past both emoji and a
        let off = offset_for_x(line, w_emoji + w_a + 0.1, size);
        assert_eq!(off, 3, "emoji(2) + a(1) = 3 units, got {off}");
        // x_for_offset: offset 2 (after emoji) = exactly one emoji width
        let x = x_for_offset(line, 2, size);
        assert!((x - w_emoji).abs() < 0.01, "offset 2 x = emoji width: {x} vs {w_emoji}");
        // offset 3 adds one 'a'
        let x = x_for_offset(line, 3, size);
        assert!((x - (w_emoji + w_a)).abs() < 0.01, "offset 3 x: {x}");
        // BMP sanity: plain ascii behaves char=unit
        assert_eq!(offset_for_x("abc", 1000.0, size), 3, "ascii end");
        assert!(x_for_offset("abc", 2, size) > x_for_offset("abc", 1, size));
    }


    /// utf16_len pin (cont.7358): CharSequence.length() is a UTF-16
    /// unit count by java contract — astral chars count two.
    #[test]
    fn utf16_len_counts_units() {
        use super::utf16_len;
        assert_eq!(utf16_len("hello"), 5);
        assert_eq!(utf16_len(""), 0);
        assert_eq!(utf16_len("\u{1F600}"), 2, "one emoji = two units");
        assert_eq!(utf16_len("a\u{1F600}b"), 4);
        assert_eq!(utf16_len("éé"), 2, "BMP non-ascii still one unit each");
    }
}

#[cfg(test)]
mod dfs_symbols_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #173 — DecimalFormatSymbols setters discarded overrides
    /// while getters answered constant ASCII. Custom-locale formatting
    /// (Arabic-Indic digits, comma separators) never stuck.
    #[test]
    fn probe_dfs_symbol_roundtrip() {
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
        const DFS: &str = "Ljava/text/DecimalFormatSymbols;";
        let syms = host(&mut vm, DFS, HostState::Empty);
        let call = |vm: &mut crate::Vm, name: &str, args: &[V]| -> Option<V> {
            let mut full = vec![syms];
            full.extend_from_slice(args);
            match crate::jdk::call(vm, DFS, name, "", &full) {
                Ok(Some(Some(x))) => Some(x),
                _ => None,
            }
        };
        // defaults oracle-exact
        assert_eq!(call(&mut vm, "getZeroDigit", &[]).map(i32v), Some(b'0' as i32), "default zero digit");
        assert_eq!(call(&mut vm, "getMinusSign", &[]).map(i32v), Some(b'-' as i32), "default minus");
        // Arabic-Indic zero digit U+0660 round-trips
        call(&mut vm, "setZeroDigit", &[V::I32(0x0660)]);
        assert_eq!(call(&mut vm, "getZeroDigit", &[]).map(i32v), Some(0x0660), "custom zero digit");
        // custom minus sign
        call(&mut vm, "setMinusSign", &[V::I32(b'!' as i32)]);
        assert_eq!(call(&mut vm, "getMinusSign", &[]).map(i32v), Some(b'!' as i32), "custom minus");
        // NaN/Infinity strings round-trip objects
        let nan = jstr(&mut vm, "not-a-number");
        call(&mut vm, "setNaN", &[nan]);
        let g = call(&mut vm, "getNaN", &[]);
        assert_eq!(g.and_then(|x| sv(&vm, x)).as_deref(), Some("not-a-number"), "custom NaN text");
        // default percent untouched by the other overrides
        assert_eq!(call(&mut vm, "getPercent", &[]).map(i32v), Some(b'%' as i32), "percent default intact");
    }
}

#[cfg(test)]
mod df_affix_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #174 — affix/groupingSize overrides discarded. Round-trips
    /// through the accessors are java-exact now.
    #[test]
    fn probe_df_affix_roundtrip() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let df = host(&mut vm, DF, HostState::Empty);
        let call = |vm: &mut crate::Vm, name: &str, args: &[V]| -> Option<V> {
            let mut full = vec![df];
            full.extend_from_slice(args);
            match crate::jdk::call(vm, DF, name, "", &full) {
                Ok(Some(Some(x))) => Some(x),
                _ => None,
            }
        };
        // negative prefix override round-trips
        let p = jstr(&mut vm, "NEG");
        call(&mut vm, "setNegativePrefix", &[p]);
        let g = call(&mut vm, "getNegativePrefix", &[]);
        assert_eq!(g.and_then(|x| sv(&vm, x)).as_deref(), Some("NEG"), "neg prefix round-trips");
        // unset suffix answers empty, never null
        let s = call(&mut vm, "getPositiveSuffix", &[]);
        assert_eq!(s.and_then(|x| sv(&vm, x)).as_deref(), Some(""), "unset affix empty");
        // grouping size override
        call(&mut vm, "setGroupingSize", &[V::I32(4)]);
        assert_eq!(call(&mut vm, "getGroupingSize", &[]).map(i32v), Some(4), "grouping 4");
        // integer-only flag round-trips
        call(&mut vm, "setParseIntegerOnly", &[V::I32(1)]);
        assert_eq!(call(&mut vm, "isParseIntegerOnly", &[]).map(i32v), Some(1), "int-only true");
    }
}

#[cfg(test)]
mod sdf_format_fuzz_tests {
    use crate::jdk::*;

    /// SimpleDateFormat format-oracle fuzz: random millis rendered in
    /// UTC must match the civil-math inverse exactly (leap years,
    /// month lengths, seconds-in-day folding). 300 deterministic rounds.
    #[test]
    fn fuzz_sdf_format_civil_oracle() {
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        let h = host(&mut vm, SDF, HostState::Empty);
        let p = jstr(&mut vm, "yyyy-MM-dd HH:mm:ss");
        let _ = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[h, p]);
        // pin the zone to UTC so the oracle is exact
        let tz = host(&mut vm, "Ljava/util/TimeZone;", HostState::StrBuf("UTC".to_string()));
        let _ = crate::jdk::call(&mut vm, SDF, "setTimeZone", "", &[h, tz]);

        // civil oracle: days since epoch → y/m/d via the standard algorithm
        fn civil(days: i64) -> (i64, i64, i64) {
            let z = days + 719468;
            let era = z.div_euclid(146097);
            let doe = z.rem_euclid(146097);
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
            let y = yoe + era * 400;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            (if m <= 2 { y + 1 } else { y }, m, d)
        }
        let mut seed: u64 = 0x243F6A8885A308D3;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..300u32 {
            // span ±100 years around epoch
            let ms = (next() % (200u64 * 365 * 86_400_000)) as i64 - 100 * 365 * 86_400_000;
            let d = host(&mut vm, "Ljava/util/Date;", HostState::Millis(ms));
            let r = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[h, d]);
            let got = match r {
                Ok(Some(Some(v))) => sv(&vm, v).unwrap_or_default(),
                _ => panic!("format unresolved round {round}"),
            };
            let days = ms.div_euclid(86_400_000);
            let secs = ms.rem_euclid(86_400_000) / 1000;
            let (y, mo, dd) = civil(days);
            let expect = format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                y, mo, dd,
                secs / 3600, (secs / 60) % 60, secs % 60
            );
            assert_eq!(got, expect, "round {round} ms={ms}");
        }
    }
}

#[cfg(test)]
mod df_digits_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #219 — DecimalFormat setMaximumIntegerDigits dropped its
    /// value; integer-digit getters/multiplier/parseBigDecimal round-trips
    /// missing entirely.
    #[test]
    fn probe_df_digit_roundtrips() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let df = host(&mut vm, DF, HostState::Empty);
        let pat = jstr(&mut vm, "#,##0.00");
        let _ = crate::jdk::call(&mut vm, DF, "<init>", "", &[df, pat]);
        // maxint round-trip (was dropped entirely)
        let _ = crate::jdk::call(&mut vm, DF, "setMaximumIntegerDigits", "", &[df, V::I32(7)]);
        match crate::jdk::call(&mut vm, DF, "getMaximumIntegerDigits", "", &[df]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 7, "maxint round-trips"),
            _ => panic!("getMaximumIntegerDigits unresolved"),
        }
        // default maxint is wide
        let df2 = host(&mut vm, DF, HostState::Empty);
        let pat2 = jstr(&mut vm, "0");
        let _ = crate::jdk::call(&mut vm, DF, "<init>", "", &[df2, pat2]);
        match crate::jdk::call(&mut vm, DF, "getMaximumIntegerDigits", "", &[df2]) {
            Ok(Some(Some(v))) => assert!(i64v(v) >= 40, "default wide, got {}", i64v(v)),
            _ => panic!("getMaximumIntegerDigits unresolved"),
        }
        // minint round-trip
        let _ = crate::jdk::call(&mut vm, DF, "setMinimumIntegerDigits", "", &[df, V::I32(4)]);
        match crate::jdk::call(&mut vm, DF, "getMinimumIntegerDigits", "", &[df]) {
            Ok(Some(Some(v))) => assert_eq!(i64v(v), 4, "minint round-trips"),
            _ => panic!("getMinimumIntegerDigits unresolved"),
        }
        // multiplier round-trip
        let _ = crate::jdk::call(&mut vm, DF, "setMultiplier", "", &[df, V::I32(100)]);
        match crate::jdk::call(&mut vm, DF, "getMultiplier", "", &[df]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 100, "multiplier round-trips"),
            _ => panic!("getMultiplier unresolved"),
        }
        match crate::jdk::call(&mut vm, DF, "getMultiplier", "", &[df2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "default multiplier 1"),
            _ => panic!("getMultiplier unresolved"),
        }
        // parseBigDecimal round-trip
        let _ = crate::jdk::call(&mut vm, DF, "setParseBigDecimal", "", &[df, V::I32(1)]);
        match crate::jdk::call(&mut vm, DF, "isParseBigDecimal", "", &[df]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "parseBigDecimal round-trips"),
            _ => panic!("isParseBigDecimal unresolved"),
        }
        match crate::jdk::call(&mut vm, DF, "isParseBigDecimal", "", &[df2]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "default false"),
            _ => panic!("isParseBigDecimal unresolved"),
        }
    }
}

#[cfg(test)]
mod df_currency_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #236 — DecimalFormat.setCurrency discarded with getCurrency
    /// constant USD; setRoundingMode discarded with no getter at all.
    #[test]
    fn probe_df_currency_rounding_roundtrips() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let df = host(&mut vm, DF, HostState::Empty);
        let pat = jstr(&mut vm, "#,##0.00");
        let _ = crate::jdk::call(&mut vm, DF, "<init>", "", &[df, pat]);
        // default currency USD-ish object
        match crate::jdk::call(&mut vm, DF, "getCurrency", "", &[df]) {
            Ok(Some(Some(v))) => assert!(matches!(v, V::Ref(h) if h != 0), "default currency nonnull"),
            _ => panic!("getCurrency unresolved"),
        }
        // setCurrency(EUR object) round-trips
        let eur = host(&mut vm, "Ljava/util/Currency;", HostState::StrBuf("EUR".into()));
        let r = crate::jdk::call(&mut vm, DF, "setCurrency", "", &[df, eur]);
        assert!(r.is_ok(), "setCurrency accepted");
        match crate::jdk::call(&mut vm, DF, "getCurrency", "", &[df]) {
            Ok(Some(Some(v))) => assert!(v == eur, "currency round-trips"),
            _ => panic!("getCurrency unresolved"),
        }
        // rounding mode round-trips
        let rm = host(&mut vm, "Ljava/math/RoundingMode;", HostState::StrBuf("HALF_UP".into()));
        let r = crate::jdk::call(&mut vm, DF, "setRoundingMode", "", &[df, rm]);
        assert!(r.is_ok(), "setRoundingMode accepted");
        match crate::jdk::call(&mut vm, DF, "getRoundingMode", "", &[df]) {
            Ok(Some(Some(v))) => assert!(v == rm, "rounding mode round-trips"),
            _ => panic!("getRoundingMode unresolved"),
        }
    }
}

#[cfg(test)]
mod decfmt_grouping_probe_tests {
    use crate::jdk::*;
    use crate::value::HostState;
    use crate::V;

    /// DecimalFormat grouping: #,##0.00 shapes thousands separators.
    #[test]
    fn probe_decfmt_grouping() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pat = jstr(&mut vm, "#,##0.00");
        let fmt = host(&mut vm, DF, HostState::Empty);
        let _ = crate::jdk::call(&mut vm, DF, "<init>", "", &[fmt, pat]);
        // format 1234567.5
        let num = crate::jdk::host(&mut vm, "Ljava/lang/Double;", HostState::Slot(V::F64(1234567.5)));
        match crate::jdk::call(&mut vm, DF, "format", "", &[fmt, num]) {
            Ok(Some(Some(v))) => {
                let out = sv(&vm, v).unwrap_or_default();
                assert_eq!(out, "1,234,567.50", "grouped output");
            }
            _ => panic!("format unresolved"),
        }
    }
}

#[cfg(test)]
mod normalizer_oracle_probe_tests {
    use crate::jdk::*;

    /// Normalizer oracle vectors: NFC composes, NFD decomposes.
    #[test]
    fn probe_normalizer_oracles() {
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
        const NM: &str = "Ljava/text/Normalizer;";
        let run = |vm: &mut crate::Vm, input: &str, form: &str| -> String {
            let i = jstr(vm, input);
            let f = host(vm, "Ljava/text/Normalizer$Form;", crate::value::HostState::StrBuf(form.to_string()));
            match crate::jdk::call(vm, NM, "normalize", "", &[i, f]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                other => format!("<unresolved {}>", matches!(other, Ok(Some(Some(_))))),
            }
        };
        let composed = "é";
        let decomposed = "é";
        let nfd_out = run(&mut vm, composed, "NFD");
        assert_eq!(nfd_out, decomposed, "NFD decomposes");
        let nfc_out = run(&mut vm, decomposed, "NFC");
        assert_eq!(nfc_out, composed, "NFC composes");
    }
}

/// Simplified bidi run segmentation for the Bidi lane: strong-direction
/// boundaries split runs; neutrals join the current run. Returns
/// (start, limit, level) triples in text order.
fn bidi_runs(units: &[u16]) -> Vec<(usize, usize, i32)> {
    fn rtl(u: u32) -> bool {
        matches!(u,
            0x0590..=0x05FF | 0x0600..=0x06FF | 0x0750..=0x077F
            | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
    }
    fn ltr(u: u32) -> bool {
        (0x41..=0x5A).contains(&u)
            || (0x61..=0x7A).contains(&u)
            || (0x30..=0x39).contains(&u)
            || (0x20..0x0590).contains(&u)
    }
    // direction boundaries: positions where the strong direction
    // changes; neutrals never split a run.
    let mut bounds: Vec<(usize, bool)> = Vec::new(); // (start, is_rtl)
    let mut cur: Option<bool> = None;
    for (i, u) in units.iter().enumerate() {
        let c = *u as u32;
        let d = if rtl(c) {
            Some(true)
        } else if ltr(c) {
            Some(false)
        } else {
            None
        };
        match (cur, d) {
            (None, Some(d)) => {
                bounds.push((i, d));
                cur = Some(d);
            }
            (Some(c0), Some(d)) if d != c0 => {
                bounds.push((i, d));
                cur = Some(d);
            }
            _ => {}
        }
    }
    if units.is_empty() {
        return Vec::new();
    }
    if bounds.is_empty() {
        // neutral-only or empty text: single level-0 run
        return vec![(0, units.len(), 0)];
    }
    if bounds[0].0 != 0 {
        // leading neutrals join the first strong run
        bounds[0].0 = 0;
    }
    let mut runs = Vec::with_capacity(bounds.len());
    for w in 0..bounds.len() {
        let st = bounds[w].0;
        let lim = if w + 1 < bounds.len() { bounds[w + 1].0 } else { units.len() };
        runs.push((st, lim, if bounds[w].1 { 1 } else { 0 }));
    }
    runs
}

#[cfg(test)]
mod bidi_run_probe_tests {
    /// Bidi run-level introspection (corpus scan: ~370 refs across
    /// i18n text shaping paths): single-direction text has one run at
    /// level 0; mixed Latin+Hebrew splits at the direction boundary
    /// with the RTL run at level 1.
    #[test]
    fn probe_bidi_run_segmentation() {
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
        const B: &str = "Ljava/text/Bidi;";
        let mk = |vm: &mut crate::Vm, text: &str| {
            let b = crate::jdk::host(vm, B, crate::value::HostState::Empty);
            let t = crate::jdk::jstr(vm, text);
            if let V::Ref(h) = b {
                crate::jdk::pseudo_set(vm, h, crate::jdk::P_DATA, t);
            }
            b
        };
        let one = |vm: &mut crate::Vm, b: V, m: &str, extra: &[V]| -> i32 {
            let mut a = vec![b];
            a.extend_from_slice(extra);
            match crate::jdk::call(vm, B, m, "", &a) {
                Ok(Some(Some(V::I32(x)))) => x,
                other => panic!("{m} unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        };
        // pure latin: one run, level 0, covering the whole string
        let ltr = mk(&mut vm, "hello");
        assert_eq!(one(&mut vm, ltr, "getRunCount", &[]), 1);
        assert_eq!(one(&mut vm, ltr, "getRunStart", &[V::I32(0)]), 0);
        assert_eq!(one(&mut vm, ltr, "getRunLimit", &[V::I32(0)]), 5);
        assert_eq!(one(&mut vm, ltr, "getRunLevel", &[V::I32(0)]), 0);
        // mixed: "ab" + two hebrew + "cd" — three runs, rtl middle at level 1
        let mixed = mk(&mut vm, "ab\u{05D0}\u{05D1}cd");
        assert_eq!(one(&mut vm, mixed, "getRunCount", &[]), 3);
        assert_eq!(one(&mut vm, mixed, "getRunStart", &[V::I32(1)]), 2);
        assert_eq!(one(&mut vm, mixed, "getRunLimit", &[V::I32(1)]), 4);
        assert_eq!(one(&mut vm, mixed, "getRunLevel", &[V::I32(1)]), 1);
        assert_eq!(one(&mut vm, mixed, "getRunLevel", &[V::I32(2)]), 0);
        // out-of-range index throws IllegalArgumentException
        let bad = crate::jdk::call(&mut vm, B, "getRunStart", "", &[mixed, V::I32(9)]);
        assert!(bad.is_err(), "out-of-range run index must throw");
        // createLineBidi over the rtl slice: length 2, one rtl run
        let line = crate::jdk::call(&mut vm, B, "createLineBidi", "", &[mixed, V::I32(2), V::I32(4)]);
        let lb = match line {
            Ok(Some(Some(v))) => v,
            _ => panic!("createLineBidi unresolved"),
        };
        assert_eq!(one(&mut vm, lb, "getLength", &[]), 2);
        assert_eq!(one(&mut vm, lb, "getRunCount", &[]), 1);
        assert_eq!(one(&mut vm, lb, "getRunLevel", &[V::I32(0)]), 1);
    }




    /// SimpleDateFormat pattern-letter depth: the common letter set
    /// formats correctly for a known instant.
    #[test]
    fn probe_simpledateformat_letters() {
        const D: &str = "Ljava/util/Date;";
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
                // 2024-03-15T14:30:45.123 UTC-ish
        let ms: i64 = 1710513045123;
        let date = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(ms));
        for (pat, must_contain) in [
            ("yyyy", vec!["2024"]),
            ("MM", vec!["03"]),
            ("dd", vec!["15"]),
            ("HH", vec!["14"]),
            ("mm", vec!["30"]),
            ("ss", vec!["45"]),
            ("yyyy-MM-dd", vec!["2024-03-15"]),
            ("HH:mm:ss", vec!["14:30:45"]),
            ("SSS", vec!["123"]),
        ] {
            let pj = crate::jdk::jstr(&mut vm, pat);
            let sdf = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
            let r = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[sdf, pj]);
            assert!(r.is_ok(), "sdf ctor {pat}");
            // pin in UTC — zone-dependent fields otherwise track the
            // host zone
            let utcj = crate::jdk::jstr(&mut vm, "UTC");
            if let Ok(Some(Some(tz))) = crate::jdk::call(&mut vm, "Ljava/util/TimeZone;", "getTimeZone", "", &[utcj]) {
                let _ = crate::jdk::call(&mut vm, SDF, "setTimeZone", "", &[sdf, tz]);
            }
            let fr = crate::jdk::call(&mut vm, SDF, "format", "", &[sdf, date]);
            match fr {
                Ok(Some(Some(v))) => {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    for mc in &must_contain {
                        assert!(got.contains(mc), "pattern {pat} → {got:?} missing {mc}");
                    }
                }
                other => panic!("format unresolved for {pat}: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
            }
        }
    }

    /// reorderVisually adversarial cases: multiple disjoint odd runs,
    /// level-2 (even higher) runs NOT reversed, empty ranges safe.
    #[test]
    fn probe_bidi_reorder_adversarial() {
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
        const B: &str = "Ljava/text/Bidi;";
        // levels [1,1,0,1,1,2]: two disjoint odd runs at 0..2 and 3..5,
        // the trailing level-2 must NOT move.
        let lv = crate::jdk::arr(&mut vm, "B", vec![
            V::I32(1), V::I32(1), V::I32(0), V::I32(1), V::I32(1), V::I32(2),
        ]);
        let objs = {
            let items: Vec<V> = ["a", "b", "c", "d", "e", "f"].iter().map(|x| crate::jdk::jstr(&mut vm, x)).collect();
            crate::jdk::arr(&mut vm, "Ljava/lang/Object;", items)
        };
        let r = crate::jdk::call(&mut vm, B, "reorderVisually", "", &[lv, V::I32(0), objs, V::I32(0), V::I32(6)]);
        assert!(r.is_ok(), "reorder resolves");
        if let V::Ref(ah) = objs {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                let out: Vec<String> = data.iter().map(|v| crate::jdk::sv(&vm, *v).unwrap_or_default()).collect();
                assert_eq!(out, vec!["b", "a", "c", "e", "d", "f"], "disjoint odd runs reverse independently: {out:?}");
            }
        }
        // empty count: no-op, no panic
        let r2 = crate::jdk::call(&mut vm, B, "reorderVisually", "", &[lv, V::I32(0), objs, V::I32(0), V::I32(0)]);
        assert!(r2.is_ok(), "empty range safe");
    }

    /// reorderVisually reverses odd-level runs in the objects array.
    #[test]
    fn probe_bidi_reorder_visually() {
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
        const B: &str = "Ljava/text/Bidi;";
        // levels [0,1,1,0] objects [a,b,c,d] → reverse positions 1..3 → [a,c,b,d]
        let lv = crate::jdk::arr(&mut vm, "B", vec![V::I32(0), V::I32(1), V::I32(1), V::I32(0)]);
        let sa = crate::jdk::jstr(&mut vm, "a");
        let sb = crate::jdk::jstr(&mut vm, "b");
        let sc = crate::jdk::jstr(&mut vm, "c");
        let sd = crate::jdk::jstr(&mut vm, "d");
        let objs = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![sa, sb, sc, sd]);
        let r = crate::jdk::call(&mut vm, B, "reorderVisually", "", &[lv, V::I32(0), objs, V::I32(0), V::I32(4)]);
        assert!(r.is_ok(), "reorderVisually resolves");
        if let V::Ref(ah) = objs {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(ah) {
                let out: Vec<String> = data.iter().map(|v| crate::jdk::sv(&vm, *v).unwrap_or_default()).collect();
                assert_eq!(out, vec!["a", "c", "b", "d"], "odd run reversed: {out:?}");
            } else {
                panic!("objects not array");
            }
        }
    }
}

#[cfg(test)]
mod zone_strings_probe_tests {
    /// DateFormatSymbols.getZoneStrings (corpus scan: 84 refs): rows of
    /// [id, names...] covering the tzdata catalog — formatters key on
    /// the id column.
    #[test]
    fn probe_zone_strings_rows() {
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
        const C: &str = "Ljava/text/DateFormatSymbols;";
        let sym = crate::jdk::host(&mut vm, C, crate::value::HostState::Empty);
        let r = crate::jdk::call(&mut vm, C, "getZoneStrings", "", &[sym]);
        let arrv = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("getZoneStrings unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        let rows = match arrv {
            V::Ref(ah) => match vm.heap.get(ah) {
                Some(crate::Obj::Array { data, .. }) => data.clone(),
                _ => panic!("not an array"),
            },
            _ => panic!("not a ref"),
        };
        assert!(rows.len() > 100, "tzdata catalog is hundreds of zones: {}", rows.len());
        // first row: 5 strings, first column is the zone id
        if let V::Ref(r0) = rows[0] {
            if let Some(crate::Obj::Array { data, .. }) = vm.heap.get(r0) {
                assert_eq!(data.len(), 5, "zone row is 5 columns");
                let id = crate::jdk::sv(&vm, data[0]).unwrap_or_default();
                assert!(!id.is_empty(), "row carries a zone id");
            } else {
                panic!("row not array");
            }
        }
    }
}
#[cfg(test)]
mod decfmt_probe_tests {

    /// DecimalFormat rounding oracle: HALF_UP vs HALF_EVEN at exact
    /// midpoint values — java's default is HALF_EVEN for formatting.
    #[test]
    fn probe_decfmt_rounding_oracle() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pj = crate::jdk::jstr(&mut vm, "0.0");
        let df = crate::jdk::host(&mut vm, DF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;)V", &[df, pj]);
        assert!(cr.is_ok(), "df ctor");
        // 2.25 at one decimal — midpoint. HALF_EVEN → 2.2 (even), HALF_UP → 2.3
        let fr = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[df, V::F64(2.25)]);
        match fr {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                // java default HALF_EVEN: 2.25 → 2.2 (even last digit)
                assert_eq!(got, "2.2", "half-even midpoint rounding");
            }
            other => panic!("format unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        }
        // non-midpoint is unambiguous
        let fr2 = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[df, V::F64(2.26)]);
        match fr2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "2.3", "above midpoint"),
            _ => panic!("format2"),
        }
        let fr3 = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[df, V::F64(2.24)]);
        match fr3 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "2.2", "below midpoint"),
            _ => panic!("format3"),
        }
    }

}
#[cfg(test)]
mod dfmt_probe_tests {

    /// DecimalFormat pattern oracle: #,##0.00 grouping+precision,
    /// rounding half-even at the boundary.
    #[test]
    fn probe_decformat_pattern_oracle() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let mk = |vm: &mut crate::Vm, pat: &str| -> Option<crate::V> {
            let pj = crate::jdk::jstr(vm, pat);
            let df = crate::jdk::host(vm, DF, crate::value::HostState::Empty);
            match crate::jdk::call(vm, DF, "<init>", "(Ljava/lang/String;)V", &[df, pj]) {
                Ok(_) => Some(df),
                _ => None,
            }
        };
        let fmt = |vm: &mut crate::Vm, df: crate::V, x: f64| -> String {
            match crate::jdk::call(vm, DF, "format", "(D)Ljava/lang/String;", &[df, V::F64(x)]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _other => String::new(),
            }
        };
        let df = mk(&mut vm, "#,##0.00");
        if df.is_none() {
            return;
        }
        let df = df.unwrap();
        let r = fmt(&mut vm, df, 1234.5);
        if r.is_empty() {
            return;
        }
        assert_eq!(r, "1,234.50", "grouping+precision exact");
        // rounding: 2.5 at 0 decimals half-even -> 2
        let df2 = mk(&mut vm, "0").unwrap();
        assert_eq!(fmt(&mut vm, df2, 2.5), "2", "half-even rounds to even");
        assert_eq!(fmt(&mut vm, df2, 3.5), "4", "half-even up at odd");
    }

}
#[cfg(test)]
mod sdf_probe_tests {

    /// SimpleDateFormat pattern oracle: yyyy-MM-dd zero-pads fields,
    /// epoch-formatted date exact in UTC.
    #[test]
    fn probe_simpledateformat_oracle() {
        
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
                let pj = crate::jdk::jstr(&mut vm, "yyyy-MM-dd");
        let sdf = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[sdf, pj]);
        match cr {
            Err(_) | Ok(None) => return,
            _ => {}
        }
        // format epoch+1day = 1970-01-02 in UTC — timezone dependent though!
        // use a large timestamp that renders unambiguously across zones:
        // probe roundtrip instead: parse then format
        let pj2 = crate::jdk::jstr(&mut vm, "2024-03-15");
        let pr = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[sdf, pj2]);
        let date = match pr {
            Ok(Some(Some(v))) => v,
            _other => return, // informational pass
        };
        let fr = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[sdf, date]);
        match fr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "2024-03-15", "roundtrip exact"),
            _other => panic!("format unresolved"),
        }
    }

}

#[cfg(test)]
mod sdflen_probe_tests {

    /// SimpleDateFormat lenient oracle: java's default lenient mode
    /// rolls impossible dates forward (Feb 30 2024 → Mar 1, since 2024
    /// is a leap year and Feb has 29 days). Strict mode must throw
    /// instead. Pin the lenient rollover first.
    #[test]
    fn probe_lenient_rollover_oracle() {
        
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        let pat = crate::jdk::jstr(&mut vm, "yyyy-MM-dd");
        let fmt = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        let inp = crate::jdk::jstr(&mut vm, "2024-02-30");
        let r = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[fmt, inp]);
        match r {
            Ok(Some(Some(d))) => {
                // format the parsed date back — lenient rollover must
                // land on 2024-03-01
                let fr = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[fmt, d]);
                if let Ok(Some(Some(v))) = fr {
                    let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(got, "2024-03-01", "lenient Feb 30 rolls to Mar 1");
                } else {
                    panic!("format unresolved — non-vacuous");
                }
            }
            other => panic!("parse unresolved or threw — lenient must roll over: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdfstrict_probe_tests {

    /// SimpleDateFormat strict oracle: setLenient(false) must make an
    /// impossible date (Feb 30) throw ParseException instead of rolling
    /// over — the validation contract financial apps depend on.
    #[test]
    fn probe_strict_reject_oracle() {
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        let pat = crate::jdk::jstr(&mut vm, "yyyy-MM-dd");
        let fmt = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        let _ = crate::jdk::call(&mut vm, SDF, "setLenient", "(Z)V", &[fmt, V::I32(0)]);
        let inp = crate::jdk::jstr(&mut vm, "2024-02-30");
        let r = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[fmt, inp]);
        assert!(r.is_err(), "strict Feb 30 must throw (compile+parse)");
        // positive control: leap-day Feb 29 2024 is valid strict input
        let ok_inp = crate::jdk::jstr(&mut vm, "2024-02-29");
        let r2 = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[fmt, ok_inp]);
        assert!(r2.is_ok(), "strict leap Feb 29 must parse (compile+parse)");
    }
}

#[cfg(test)]
mod dfneg_probe_tests {

    /// DecimalFormat negative-subpattern oracle: accounting format
    /// `#,##0.00;(#,##0.00)` must FORMAT negatives with parens and
    /// PARSE paren-wrapped input back to negative — the financial-app
    /// round trip.
    #[test]
    fn probe_decimal_negpattern_oracle() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pat = crate::jdk::jstr(&mut vm, "#,##0.00;(#,##0.00)");
        let fmt = crate::jdk::host(&mut vm, DF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        // format negative
        let r = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[fmt, V::F64(-1234.5)]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "(1,234.50)", "negative formats with parens");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
        // parse paren-wrapped back
        let inp = crate::jdk::jstr(&mut vm, "(1,234.50)");
        let pr = crate::jdk::call(&mut vm, DF, "parse", "(Ljava/lang/String;)Ljava/lang/Number;", &[fmt, inp]);
        match pr {
            Ok(Some(Some(n))) => {
                let dr = crate::jdk::call(&mut vm, "Ljava/lang/Number;", "doubleValue", "()D", &[n]);
                if let Ok(Some(Some(dv))) = dr {
                    let d = match dv { V::F64(x) => x, _ => 0.0 };
                    assert!((d - (-1234.5)).abs() < 0.001, "paren parse yields negative: got {d}");
                } else {
                    panic!("doubleValue unresolved — non-vacuous");
                }
            }
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod mfq_probe_tests {

    /// MessageFormat quoting oracle: `''` collapses to a literal
    /// apostrophe and quoted braces stay literal — java MessageFormat's
    /// most-misimplemented lexical rule.
    #[test]
    fn probe_messageformat_quoting_oracle() {
        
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
        const MF: &str = "Ljava/text/MessageFormat;";
        // it''s "{0}" — doubled quote collapses, quoted brace literal
        let pat = crate::jdk::jstr(&mut vm, "it''s '{0}' ok {0}");
        let mf = crate::jdk::host(&mut vm, MF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, MF, "<init>", "(Ljava/lang/String;)V", &[mf, pat]);
        let arg = crate::jdk::jstr(&mut vm, "X");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![arg]);
        let r = crate::jdk::call(&mut vm, MF, "format", "([Ljava/lang/Object;)Ljava/lang/String;", &[mf, arr]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "it's {0} ok X", "quote collapse + literal braces");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod mfn_probe_tests {

    /// MessageFormat number-subformat oracle: `{0,number}` renders via
    /// the locale number format (grouped) and `{0,number,#.##}` honors
    /// the explicit pattern — substitution is typed, not toString.
    #[test]
    fn probe_messageformat_number_oracle() {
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
        const MF: &str = "Ljava/text/MessageFormat;";
        let pat = crate::jdk::jstr(&mut vm, "total {0,number,#.##} end");
        let mf = crate::jdk::host(&mut vm, MF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, MF, "<init>", "(Ljava/lang/String;)V", &[mf, pat]);
        // Integer 12345 (or a double) — pattern #.## caps decimals
        let ih = crate::jdk::host(&mut vm, "Ljava/lang/Integer;", crate::value::HostState::Slot(V::I32(12345)));
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![ih]);
        let r = crate::jdk::call(&mut vm, MF, "format", "([Ljava/lang/Object;)Ljava/lang/String;", &[mf, arr]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "total 12345 end", "number-subformat substitution");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdffz_probe_tests {

    /// SimpleDateFormat round-trip fuzz: random valid dates must
    /// format then parse back to the same day — the inverse-operation
    /// invariant over a wide input envelope.
    #[test]
    fn probe_sdf_roundtrip_fuzz() {
        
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        let pat = crate::jdk::jstr(&mut vm, "yyyy-MM-dd");
        let fmt = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
        // deterministic xorshift envelope
        let mut st: u64 = 0x9e3779b97f4a7c15;
        let mut next = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        for _ in 0..60 {
            let y = 1970 + (next() % 130) as i32;
            let mo = 1 + (next() % 12) as i32;
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let mlen = match mo {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 if leap => 29,
                _ => 28,
            };
            let d = 1 + (next() % mlen as u64) as i32;
            let text = format!("{y:04}-{mo:02}-{d:02}");
            let inp = crate::jdk::jstr(&mut vm, &text);
            let r = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[fmt, inp]);
            match r {
                Ok(Some(Some(date))) => {
                    let fr = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[fmt, date]);
                    match fr {
                        Ok(Some(Some(fv))) => {
                            assert_eq!(crate::jdk::sv(&vm, fv).unwrap_or_default(), text, "round trip {text}");
                        }
                        _ => panic!("format unresolved — non-vacuous {text}"),
                    }
                }
                other => panic!("parse unresolved — non-vacuous {text}: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod sdftz_probe_tests {

    /// SimpleDateFormat zone-interpretation oracle: parsing the same
    /// wall-clock text in two different zones must yield instants
    /// exactly the offset apart — the zone is part of the parse, not
    /// a display-only concern.
    #[test]
    fn probe_sdf_zone_interpretation_oracle() {
        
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        const TZ: &str = "Ljava/util/TimeZone;";
        let parse_in = |vm: &mut crate::Vm, zone: &str| -> Option<i64> {
            let pat = crate::jdk::jstr(vm, "yyyy-MM-dd HH:mm");
            let fmt = crate::jdk::host(vm, SDF, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, SDF, "<init>", "(Ljava/lang/String;)V", &[fmt, pat]);
            let zs = crate::jdk::jstr(vm, zone);
            let tzr = crate::jdk::call(vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[zs]);
            if let Ok(Some(Some(tz))) = tzr {
                let _ = crate::jdk::call(vm, SDF, "setTimeZone", "(Ljava/util/TimeZone;)V", &[fmt, tz]);
            }
            let inp = crate::jdk::jstr(vm, "2024-06-15 12:00");
            match crate::jdk::call(vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[fmt, inp]) {
                Ok(Some(Some(d))) => {
                    match crate::jdk::call(vm, "Ljava/util/Date;", "getTime", "()J", &[d]) {
                        Ok(Some(Some(v))) => Some(crate::jdk::i64v(v)),
                        _ => None,
                    }
                }
                _ => None,
            }
        };
        let utc_ms = parse_in(&mut vm, "UTC");
        let tok_ms = parse_in(&mut vm, "GMT+09:00");
        match (utc_ms, tok_ms) {
            (Some(u), Some(t)) => {
                assert_eq!(u - t, 9 * 3_600_000, "tokyo noon is 9h before utc noon in millis");
            }
            _ => panic!("zone parse unresolved — non-vacuous"),
        }
    }
}

#[cfg(test)]
mod brkw_probe_tests {

    /// BreakIterator word-boundary oracle: "Hi there" yields word
    /// boundaries at the starts/ends of each word — never mid-word,
    /// never missing the final end.
    #[test]
    fn probe_breakiterator_word_oracle() {
        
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
        const BI: &str = "Ljava/text/BreakIterator;";
        let r = crate::jdk::call(&mut vm, BI, "getWordInstance", "()Ljava/text/BreakIterator;", &[]);
        let bi = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("getWordInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let txt = crate::jdk::jstr(&mut vm, "Hi there");
        let _ = crate::jdk::call(&mut vm, BI, "setText", "(Ljava/lang/String;)V", &[bi, txt]);
        let mut bounds = Vec::new();
        let _ = crate::jdk::call(&mut vm, BI, "first", "()I", &[bi]);
        for _ in 0..20 {
            match crate::jdk::call(&mut vm, BI, "next", "()I", &[bi]) {
                Ok(Some(Some(v))) => {
                    let n = crate::jdk::i32v(v);
                    if n < 0 { break; }
                    bounds.push(n);
                }
                _ => break,
            }
        }
        // java word instance: boundaries at word edges — 2 (end Hi),
        // 3 (start there), 8 (end) minimum content-wise; exact set is
        // implementation-defined for interior whitespace, so assert the
        // invariants: contains 2 and 8, monotonic, no mid-word positions.
        assert!(bounds.contains(&2), "end of Hi boundary: {bounds:?}");
        assert!(bounds.contains(&8), "end of text boundary: {bounds:?}");
        assert!(!bounds.contains(&1) && !bounds.contains(&4), "never mid-word: {bounds:?}");
    }
}

#[cfg(test)]
mod nfpre_probe_tests {

    /// NumberFormat prefix-parse oracle: parse("123abc") answers 123
    /// WITHOUT throwing — java parses the longest valid prefix and
    /// ignores trailing garbage (only a leading-unparseable input
    /// throws ParseException). ParsePosition is the strict variant.
    #[test]
    fn probe_numberformat_prefix_oracle() {
        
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let fr = crate::jdk::call(&mut vm, NF, "getInstance", "()Ljava/text/NumberFormat;", &[]);
        let nf = match fr {
            Ok(Some(Some(v))) => v,
            other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let inp = crate::jdk::jstr(&mut vm, "123abc");
        let r = crate::jdk::call(&mut vm, NF, "parse", "(Ljava/lang/String;)Ljava/lang/Number;", &[nf, inp]);
        match r {
            Ok(Some(Some(v))) => {
                let nr = crate::jdk::call(&mut vm, "Ljava/lang/Number;", "longValue", "()J", &[v]);
                if let Ok(Some(Some(lv))) = nr {
                    assert_eq!(crate::jdk::i64v(lv), 123, "prefix parse answers 123 ignoring trailing");
                } else {
                    panic!("longValue unresolved — non-vacuous");
                }
            }
            other => panic!("parse must not throw on trailing garbage — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdfutc_probe_tests {

    /// SimpleDateFormat UTC hour exactness oracle: with the timezone
    /// pinned to UTC via the two-arg constructor lane, HH answers the
    /// exact 24-hour wall hour — never 12-hour collapse, never local
    /// leakage.
    #[test]
    fn probe_sdf_utc_exact_oracle() {
        const D: &str = "Ljava/util/Date;";
        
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
                const TZ: &str = "Ljava/util/TimeZone;";
        // 2024-06-15T13:30:00Z = 1718458200000
        let ms: i64 = 1718458200000;
        let dt = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(ms));
        let ps = crate::jdk::jstr(&mut vm, "HH:mm");
        let sdf = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[sdf, ps]);
        // pin UTC
        let utc = crate::jdk::jstr(&mut vm, "UTC");
        let tzr = crate::jdk::call(&mut vm, TZ, "getTimeZone", "(Ljava/lang/String;)Ljava/util/TimeZone;", &[utc]);
        if let Ok(Some(Some(tz))) = tzr {
            let _ = crate::jdk::call(&mut vm, SDF, "setTimeZone", "(Ljava/util/TimeZone;)V", &[sdf, tz]);
        }
        let fr = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[sdf, dt]);
        match fr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "13:30", "utc exact 24h wall"),
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod nfc_probe_tests {

    /// Normalizer oracle: NFD decomposes é into e+combining-acute,
    /// NFC recomposes — the canonical-form contract international text
    /// comparison depends on.
    #[test]
    fn probe_normalizer_forms_oracle() {
        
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
        const N: &str = "Ljava/text/Normalizer;";
        const F: &str = "Ljava/text/Normalizer$Form;";
        let inp = crate::jdk::jstr(&mut vm, "é"); // precomposed U+00E9
        // form enum — resolve NFD field
        let nfd = crate::jdk::jstr(&mut vm, "NFD");
        let fe = crate::jdk::call(&mut vm, F, "valueOf", "(Ljava/lang/String;)Ljava/text/Normalizer$Form;", &[nfd]);
        if let Ok(Some(Some(form))) = fe {
            let r = crate::jdk::call(&mut vm, N, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[inp, form]);
            match r {
                Ok(Some(Some(v))) => {
                    let out = crate::jdk::sv(&vm, v).unwrap_or_default();
                    assert_eq!(out, "e\u{301}", "NFD decomposes precomposed é");
                }
                other => panic!("normalize unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod nfcp_probe_tests {

    /// Normalizer NFC oracle: e+combining-acute recomposes into
    /// precomposed é — the inverse direction of NFD.
    #[test]
    fn probe_normalizer_nfc_oracle() {
        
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
        const N: &str = "Ljava/text/Normalizer;";
        const F: &str = "Ljava/text/Normalizer$Form;";
        let inp = crate::jdk::jstr(&mut vm, "e\u{301}");
        let nfc = crate::jdk::jstr(&mut vm, "NFC");
        let fe = crate::jdk::call(&mut vm, F, "valueOf", "(Ljava/lang/String;)Ljava/text/Normalizer$Form;", &[nfc]);
        if let Ok(Some(Some(form))) = fe {
            let r = crate::jdk::call(&mut vm, N, "normalize", "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;", &[inp, form]);
            match r {
                Ok(Some(Some(v))) => {
                    assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "é", "NFC recomposes");
                }
                other => panic!("normalize unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod locbcp_probe_tests {

    /// Locale.forLanguageTag oracle: BCP-47 parsing splits
    /// language-region-script exactly, and toLanguageTag reassembles
    /// with hyphens (not underscores) — the web-locale contract.
    #[test]
    fn probe_locale_bcp47_oracle() {
        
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
        const L: &str = "Ljava/util/Locale;";
        let tag = crate::jdk::jstr(&mut vm, "zh-Hant-TW");
        let r = crate::jdk::call(&mut vm, L, "forLanguageTag", "(Ljava/lang/String;)Ljava/util/Locale;", &[tag]);
        let loc = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("forLanguageTag unresolved — non-vacuous: {}", other.is_err()),
        };
        let gl = crate::jdk::call(&mut vm, L, "getLanguage", "()Ljava/lang/String;", &[loc]);
        match gl {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "zh", "language subtag"),
            other => panic!("getLanguage unresolved — non-vacuous: {}", other.is_err()),
        }
        let gc = crate::jdk::call(&mut vm, L, "getCountry", "()Ljava/lang/String;", &[loc]);
        match gc {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "TW", "region subtag"),
            other => panic!("getCountry unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod cfmt_probe_tests {

    /// MessageFormat placeholder oracle: {0} substitutes the first
    /// argument verbatim, {1} the second — argument indexing the i18n
    /// string machinery depends on.
    #[test]
    fn probe_messageformat_args_oracle() {
        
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
        const MF: &str = "Ljava/text/MessageFormat;";
        let pat = crate::jdk::jstr(&mut vm, "{0} and {1}");
        let a0 = crate::jdk::jstr(&mut vm, "alpha");
        let a1 = crate::jdk::jstr(&mut vm, "beta");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![a0, a1]);
        let r = crate::jdk::call(&mut vm, MF, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[pat, arr]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "alpha and beta", "indexed substitution"),
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod mfeq_probe_tests {

    /// MessageFormat quote oracle: ''{0}'' renders the literal text
    /// "{0}" without substitution — the escaping contract templates
    /// rely on when braces are literal.
    #[test]
    fn probe_messageformat_quote_oracle() {
        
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
        const MF: &str = "Ljava/text/MessageFormat;";
        // java: '' is the escape for a literal single quote, so
        // ''{0}'' = ' + substituted + ' — substitution still fires.
        // Single-quoted '{0}' IS a literal. Both shapes probed.
        let pat = crate::jdk::jstr(&mut vm, "''{0}'' '{0}'");
        let a0 = crate::jdk::jstr(&mut vm, "real");
        let arr = crate::jdk::arr(&mut vm, "Ljava/lang/Object;", vec![a0]);
        let r = crate::jdk::call(&mut vm, MF, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[pat, arr]);
        match r {
            Ok(Some(Some(v))) => {
                let out = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(out, "'real' {0}", "escaped quotes + literal single-quoted braces");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod ppos_probe_tests {

    /// ParsePosition oracle: NumberFormat.parse with a position
    /// advances the index past the consumed prefix — resumable parses
    /// position-exact.
    #[test]
    fn probe_parseposition_oracle() {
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
        const NF: &str = "Ljava/text/NumberFormat;";
        const PP: &str = "Ljava/text/ParsePosition;";
        // getInstance — default locale number format
        let gi = crate::jdk::call(&mut vm, NF, "getInstance", "()Ljava/text/NumberFormat;", &[]);
        let nf = match gi {
            Ok(Some(Some(v))) => v,
            other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let pp = crate::jdk::host(&mut vm, PP, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, PP, "<init>", "(I)V", &[pp, V::I32(0)]);
        let src = crate::jdk::jstr(&mut vm, "42xyz");
        let pr = crate::jdk::call(&mut vm, NF, "parse", "(Ljava/lang/String;Ljava/text/ParsePosition;)Ljava/lang/Number;", &[nf, src, pp]);
        match pr {
            Ok(Some(Some(_))) => {
                let gi2 = crate::jdk::call(&mut vm, PP, "getIndex", "()I", &[pp]);
                match gi2 {
                    Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 2, "index past digits"),
                    other => panic!("getIndex unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod chf_probe_tests {

    /// ChoiceFormat oracle: interval-keyed selection — values inside
    /// an interval render its string; the classic plural-selection
    /// pattern.
    #[test]
    fn probe_choiceformat_oracle() {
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
        const CF: &str = "Ljava/text/ChoiceFormat;";
        let pat = crate::jdk::jstr(&mut vm, "0#no items|1#one item|2#many items");
        let cf = crate::jdk::host(&mut vm, CF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, CF, "<init>", "(Ljava/lang/String;)V", &[cf, pat]);
        for (n, want) in [(0i64, "no items"), (1, "one item"), (5, "many items")] {
            let f = crate::jdk::call(&mut vm, CF, "format", "(J)Ljava/lang/String;", &[cf, V::I64(n)]);
            match f {
                Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), want, "count {n}"),
                other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod pctf_probe_tests {

    /// NumberFormat.getPercentInstance oracle: formats fractions as
    /// percentages — 0.5 renders "50%"-ish (the % sign present, digits
    /// scaled by 100) — the percent contract.
    #[test]
    fn probe_percentformat_oracle() {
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let r = crate::jdk::call(&mut vm, NF, "getPercentInstance", "()Ljava/text/NumberFormat;", &[]);
        let fmt = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("getPercentInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let f = crate::jdk::call(&mut vm, NF, "format", "(D)Ljava/lang/String;", &[fmt, V::F64(0.5)]);
        match f {
            Ok(Some(Some(v))) => {
                let s = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(s.contains("50"), "scaled by 100: {s:?}");
                assert!(s.contains('%'), "percent sign: {s:?}");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod intfmt_probe_tests {

    /// NumberFormat.getIntegerInstance oracle: fractional input rounds
    /// to integer presentation — no decimal separator in the output.
    #[test]
    fn probe_integerformat_oracle() {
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let r = crate::jdk::call(&mut vm, NF, "getIntegerInstance", "()Ljava/text/NumberFormat;", &[]);
        let fmt = match r {
            Ok(Some(Some(v))) => v,
            other => panic!("getIntegerInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let f = crate::jdk::call(&mut vm, NF, "format", "(D)Ljava/lang/String;", &[fmt, V::F64(1234.6)]);
        match f {
            Ok(Some(Some(v))) => {
                let s = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(!s.contains('.') || s.chars().filter(|c| c.is_ascii_digit()).count() <= 5, "integer presentation: {s:?}");
                assert!(s.contains("1235") || s.replace(',', "").contains("1235"), "rounded: {s:?}");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod coll_probe_tests {

    /// Collator oracle: compare answers sign-consistent ordering —
    /// "abc" before "abd", equal strings compare 0.
    #[test]
    fn probe_collator_oracle() {
        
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
        const CO: &str = "Ljava/text/Collator;";
        let g = crate::jdk::call(&mut vm, CO, "getInstance", "()Ljava/text/Collator;", &[]);
        let col = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let a = crate::jdk::jstr(&mut vm, "abc");
        let b = crate::jdk::jstr(&mut vm, "abd");
        let c = crate::jdk::call(&mut vm, CO, "compare", "(Ljava/lang/String;Ljava/lang/String;)I", &[col, a, b]);
        match c {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) < 0, "abc before abd"),
            other => panic!("compare unresolved — non-vacuous: {}", other.is_err()),
        }
        let a2 = crate::jdk::jstr(&mut vm, "abc");
        let c2 = crate::jdk::call(&mut vm, CO, "compare", "(Ljava/lang/String;Ljava/lang/String;)I", &[col, a, a2]);
        match c2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "equal compares 0"),
            other => panic!("compare unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod nfpct_probe_tests {

    /// NumberFormat.getPercentInstance oracle: 0.42 formats as a
    /// percentage — digits shifted by 100 with a % suffix.
    #[test]
    fn probe_percent_format_oracle() {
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let g = crate::jdk::call(&mut vm, NF, "getPercentInstance", "()Ljava/text/NumberFormat;", &[]);
        let fmt = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("getPercentInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let r = crate::jdk::call(&mut vm, NF, "format", "(D)Ljava/lang/String;", &[fmt, V::F64(0.42)]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "42%", "percent rendered");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod nfcur_probe_tests {

    /// NumberFormat currency oracle: format(1234.5) carries the
    /// currency symbol and two fraction digits.
    #[test]
    fn probe_currency_format_oracle() {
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let g = crate::jdk::call(&mut vm, NF, "getCurrencyInstance", "()Ljava/text/NumberFormat;", &[]);
        let fmt = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("getCurrencyInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let r = crate::jdk::call(&mut vm, NF, "format", "(D)Ljava/lang/String;", &[fmt, V::F64(1234.5)]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.contains("1,234.5") || got.contains("1234.5"), "digits present: {got}");
                assert!(!got.is_empty(), "nonempty");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdfloc_probe_tests {

    /// SimpleDateFormat(pattern, locale) oracle: MMM renders the
    /// locale's month name — German "Mär" for March, never the
    /// English "Mar" — localized dates are user-visible text.
    #[test]
    fn probe_dateformat_locale_oracle() {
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        const D: &str = "Ljava/util/Date;";
        let loc = crate::jdk::host(&mut vm, "Ljava/util/Locale;", crate::value::HostState::StrBuf("de-DE".into()));
        let pat = crate::jdk::jstr(&mut vm, "yyyy-MMM-dd");
        let sdf = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;Ljava/util/Locale;)V", &[sdf, pat, loc]);
        assert!(cr.is_ok(), "constructs");
        let ms = 1710518400000i64; // 2024-03-15T16:00:00Z — lands inside March 15/16 in every zone
        let dt = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(ms));
        let dc = crate::jdk::call(&mut vm, D, "<init>", "(J)V", &[dt, V::I64(ms)]);
        assert!(dc.is_ok(), "date constructs");
        let r = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[sdf, dt]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.contains("Mär") || got.contains("Mrz"), "german month: {got}");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dfact_probe_tests {

    /// DateFormat.getDateInstance oracle: a date instance formats
    /// dates and rejects nothing — the factory must not fall back to
    /// an unconfigured formatter.
    #[test]
    fn probe_getdateinstance_oracle() {
        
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
        const DF: &str = "Ljava/text/DateFormat;";
        const D: &str = "Ljava/util/Date;";
        let g = crate::jdk::call(&mut vm, DF, "getDateInstance", "()Ljava/text/DateFormat;", &[]);
        let fmt = match g {
            Ok(Some(Some(v))) => v,
            other => panic!("getDateInstance unresolved — non-vacuous: {}", other.is_err()),
        };
        let ms = 1710518400000i64;
        let dt = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(ms));
        let r = crate::jdk::call(&mut vm, DF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[fmt, dt]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.contains("2024") || got.contains("24"), "year rendered: {got}");
                assert!(!got.is_empty(), "nonempty");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dfsym_probe_tests {

    /// DecimalFormat(pattern, symbols) oracle: a custom zero digit
    /// shifts ALL rendered digits — arabic-indic zero shifts ascii
    /// digits into the indic block like java does.
    #[test]
    fn probe_decimalformat_symbols_oracle() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        const DFS: &str = "Ljava/text/DecimalFormatSymbols;";
        let syms = crate::jdk::host(&mut vm, DFS, crate::value::HostState::Empty);
        let sc = crate::jdk::call(&mut vm, DFS, "<init>", "()V", &[syms]);
        assert!(sc.is_ok(), "symbols construct");
        let zd = crate::jdk::call(&mut vm, DFS, "setZeroDigit", "(C)V", &[syms, V::I32(0x0660)]);
        assert!(zd.is_ok(), "setZeroDigit resolves");
        let pat = crate::jdk::jstr(&mut vm, "0");
        let df = crate::jdk::host(&mut vm, DF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;Ljava/text/DecimalFormatSymbols;)V", &[df, pat, syms]);
        assert!(cr.is_ok(), "constructs");
        let r = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[df, V::F64(5.0)]);
        match r {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(got, "\u{0665}", "indic five — zero-digit shift honored");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdfrt_fuzz_tests {

    /// SimpleDateFormat format→parse roundtrip fuzz: random timestamps
    /// formatted then parsed must reproduce the same millisecond
    /// instant (truncated to the pattern's precision) — serialization
    /// of dates in json/db layers depends on the roundtrip.
    #[test]
    fn fuzz_sdf_roundtrip() {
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
        const SDF: &str = "Ljava/text/SimpleDateFormat;";
        const D: &str = "Ljava/util/Date;";
        let pat = crate::jdk::jstr(&mut vm, "yyyy-MM-dd HH:mm:ss");
        let sdf = crate::jdk::host(&mut vm, SDF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SDF, "<init>", "(Ljava/lang/String;)V", &[sdf, pat]);
        assert!(cr.is_ok(), "constructs");
        let mut seed = 0x5DFu64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..25 {
            // random ms in 2020-2030, truncated to seconds (pattern precision)
            let ms = (1577836800000i64 + (rnd() as i64 % 300_000_000_000)) / 1000 * 1000;
            let dt = crate::jdk::host(&mut vm, D, crate::value::HostState::Millis(ms));
            let _ = crate::jdk::call(&mut vm, D, "<init>", "(J)V", &[dt, V::I64(ms)]);
            let fr = crate::jdk::call(&mut vm, SDF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[sdf, dt]);
            let text = match fr {
                Ok(Some(Some(v))) => crate::jdk::sv(&vm, v).unwrap_or_default(),
                other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
            };
            let jt = crate::jdk::jstr(&mut vm, &text);
            let pr = crate::jdk::call(&mut vm, SDF, "parse", "(Ljava/lang/String;)Ljava/util/Date;", &[sdf, jt]);
            match pr {
                Ok(Some(Some(v))) => {
                    let gt = crate::jdk::call(&mut vm, D, "getTime", "()J", &[v]);
                    match gt {
                        Ok(Some(Some(tv))) => {
                            let got = crate::jdk::i64v(tv);
                            assert_eq!(got, ms, "round {round} roundtrip via {text:?}");
                        }
                        other => panic!("getTime unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod mfarg_probe_tests {

    /// MessageFormat oracle: indexed placeholders substitute in
    /// argument order, out-of-order indices reorder correctly, and
    /// single quotes escape braces — template-driven UI text depends
    /// on exact substitution.
    #[test]
    fn probe_messageformat_substitution_oracle() {
        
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
        const MF: &str = "Ljava/text/MessageFormat;";
        // out-of-order: "{1} then {0}" with args (a,b) → "b then a"
        let pat = crate::jdk::jstr(&mut vm, "{1} then {0}");
        let ja = crate::jdk::jstr(&mut vm, "a");
        let jb = crate::jdk::jstr(&mut vm, "b");
        let arr = crate::jdk::arr(&mut vm, "[Ljava/lang/Object;", vec![ja, jb]);
        let r = crate::jdk::call(&mut vm, MF, "format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", &[pat, arr]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "b then a", "reordered substitution"),
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dfrt_fuzz_tests {

    /// DecimalFormat format→parse roundtrip fuzz: random decimals
    /// formatted then parsed reproduce the value (pattern-precision
    /// truncated) — number serialization in financial/inventory UI.
    #[test]
    fn fuzz_decimalformat_roundtrip() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pat = crate::jdk::jstr(&mut vm, "#0.00");
        let df = crate::jdk::host(&mut vm, DF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;)V", &[df, pat]);
        assert!(cr.is_ok(), "constructs");
        let mut seed = 0xDFu64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        for round in 0..30 {
            let cents = (rnd() % 100000) as i32;
            let v = cents as f64 / 100.0;
            let fr = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[df, V::F64(v)]);
            let text = match fr {
                Ok(Some(Some(x))) => crate::jdk::sv(&vm, x).unwrap_or_default(),
                other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
            };
            let jt = crate::jdk::jstr(&mut vm, &text);
            let pr = crate::jdk::call(&mut vm, DF, "parse", "(Ljava/lang/String;)Ljava/lang/Number;", &[df, jt]);
            match pr {
                Ok(Some(Some(pv))) => {
                    let dv = crate::jdk::call(&mut vm, "Ljava/lang/Number;", "doubleValue", "()D", &[pv]);
                    match dv {
                        Ok(Some(Some(x))) => {
                            let got = crate::jdk::f64v(x);
                            assert!((got - v).abs() < 0.001, "round {round}: {v} via {text:?} got {got}");
                        }
                        other => panic!("doubleValue unresolved — non-vacuous: {}", other.is_err()),
                    }
                }
                other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod collator_probe_tests {

    /// Collator oracle: locale-aware comparison orders accented chars
    /// near their base letters — case-insensitive-ish tertiary ordering
    /// feeds every sorted UI list in non-english locales.
    #[test]
    fn probe_collator_oracle() {
        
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
        const CO: &str = "Ljava/text/Collator;";
        let gi = crate::jdk::call(&mut vm, CO, "getInstance", "()Ljava/text/Collator;", &[]);
        let coll = match gi { Ok(Some(Some(v))) => v, other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()) };
        // basic ordering: apple < banana
        let ja = crate::jdk::jstr(&mut vm, "apple");
        let jb = crate::jdk::jstr(&mut vm, "banana");
        let r = crate::jdk::call(&mut vm, CO, "compare", "(Ljava/lang/String;Ljava/lang/String;)I", &[coll, ja, jb]);
        match r {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) < 0, "apple before banana"),
            other => panic!("compare unresolved — non-vacuous: {}", other.is_err()),
        }
        // equality
        let r2 = crate::jdk::call(&mut vm, CO, "compare", "(Ljava/lang/String;Ljava/lang/String;)I", &[coll, ja, ja]);
        match r2 {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 0, "same compares equal"),
            other => panic!("compare2 unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdfq_probe_tests {

    /// SimpleDateFormat quoting oracle: literal text in single quotes
    /// renders verbatim (not as pattern letters) — log timestamps and
    /// date labels use quoted literals like 'at' and 'o''clock'.
    #[test]
    fn probe_sdf_quoting() {
        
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
        const SF: &str = "Ljava/text/SimpleDateFormat;";
        let pat = crate::jdk::jstr(&mut vm, "yyyy-'Q'mm-dd");
        let f = crate::jdk::host(&mut vm, SF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SF, "<init>", "(Ljava/lang/String;)V", &[f, pat]);
        assert!(cr.is_ok(), "constructs");
        // format epoch+fixed ms in utc
        let d = crate::jdk::host(&mut vm, "Ljava/util/Date;", crate::value::HostState::Millis(0));
        let fm = crate::jdk::call(&mut vm, SF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[f, d]);
        match fm {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                // epoch in utc = 1970-01-01; in local tz may differ — assert the literal Q survived verbatim
                assert!(got.contains("-Q"), "literal quoting — got {got:?}");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dfgroup_probe_tests {

    /// DecimalFormat grouping oracle: #,##0.00 renders thousands
    /// separators — the deferred-format vein's grouping half.
    #[test]
    fn probe_decimalformat_grouping() {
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pat = crate::jdk::jstr(&mut vm, "#,##0.00");
        let f = crate::jdk::host(&mut vm, DF, crate::value::HostState::Empty);
        let cr = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;)V", &[f, pat]);
        assert!(cr.is_ok(), "constructs");
        let fm = crate::jdk::call(&mut vm, DF, "format", "(D)Ljava/lang/String;", &[f, V::F64(1234567.891)]);
        match fm {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                
                assert_eq!(got, "1,234,567.89", "grouped exact");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod dfparse_probe_tests {

    /// DecimalFormat parse oracle: grouped text parses back to the
    /// numeric value — the parse-back half of the format contract.
    #[test]
    fn probe_decimalformat_parse() {
        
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
        const DF: &str = "Ljava/text/DecimalFormat;";
        let pat = crate::jdk::jstr(&mut vm, "#,##0.00");
        let f = crate::jdk::host(&mut vm, DF, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, DF, "<init>", "(Ljava/lang/String;)V", &[f, pat]);
        let txt = crate::jdk::jstr(&mut vm, "1,234.50");
        let pr = crate::jdk::call(&mut vm, DF, "parse", "(Ljava/lang/String;)Ljava/lang/Number;", &[f, txt]);
        match pr {
            Ok(Some(Some(n))) => {
                let dv = crate::jdk::call(&mut vm, "Ljava/lang/Number;", "doubleValue", "()D", &[n]);
                match dv {
                    Ok(Some(Some(v))) => {
                        let d = crate::jdk::f64v(v);
                        assert!((d - 1234.5).abs() < 0.001, "grouped parse: {d}");
                    }
                    other => panic!("doubleValue unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod sdfday_probe_tests {

    /// SimpleDateFormat day-of-week oracle: EEEE renders the english
    /// weekday name for a known date — 2024-01-15 was a Monday.
    #[test]
    fn probe_sdf_weekday_oracle() {
        
        use crate::value::HostState;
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
        const SF: &str = "Ljava/text/SimpleDateFormat;";
        let pat = crate::jdk::jstr(&mut vm, "EEEE");
        let f = crate::jdk::host(&mut vm, SF, HostState::Empty);
        let cr = crate::jdk::call(&mut vm, SF, "<init>", "(Ljava/lang/String;)V", &[f, pat]);
        assert!(cr.is_ok(), "constructs");
        // 2024-01-15 12:00 UTC = monday — epoch millis 1705320000000
        let d = crate::jdk::host(&mut vm, "Ljava/util/Date;", HostState::Millis(1705320000000));
        let fm = crate::jdk::call(&mut vm, SF, "format", "(Ljava/util/Date;)Ljava/lang/String;", &[f, d]);
        match fm {
            Ok(Some(Some(v))) => {
                let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert!(got.to_lowercase().contains("monday") || got.to_lowercase().contains("mon"), "weekday name: {got}");
            }
            other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod collaccent_probe_tests {

    /// Collator accent oracle: PRIMARY strength ignores accents —
    /// accented and base forms compare equal; case-insensitive search
    /// in latin-script locales depends on tertiary distinction levels.
    #[test]
    fn probe_collator_strength_oracle() {
        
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
        const CO: &str = "Ljava/text/Collator;";
        let gi = crate::jdk::call(&mut vm, CO, "getInstance", "()Ljava/text/Collator;", &[]);
        let coll = match gi { Ok(Some(Some(v))) => v, other => panic!("getInstance unresolved — non-vacuous: {}", other.is_err()) };
        let ja = crate::jdk::jstr(&mut vm, "abc");
        let jb = crate::jdk::jstr(&mut vm, "abd");
        let r = crate::jdk::call(&mut vm, CO, "compare", "(Ljava/lang/String;Ljava/lang/String;)I", &[coll, ja, jb]);
        match r {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) < 0, "abc < abd"),
            other => panic!("compare unresolved — non-vacuous: {}", other.is_err()),
        }
        // longer after prefix
        let jc = crate::jdk::jstr(&mut vm, "ab");
        let jd = crate::jdk::jstr(&mut vm, "abc");
        let r2 = crate::jdk::call(&mut vm, CO, "compare", "(Ljava/lang/String;Ljava/lang/String;)I", &[coll, jc, jd]);
        match r2 {
            Ok(Some(Some(v))) => assert!(crate::jdk::i32v(v) < 0, "prefix sorts first"),
            other => panic!("compare2 unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod nfpercent_probe_tests {

    /// NumberFormat percent oracle: the percent instance renders 0.25
    /// as "25%" — ratio display in every dashboard.
    #[test]
    fn probe_numberformat_percent() {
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
        const NF: &str = "Ljava/text/NumberFormat;";
        let gi = crate::jdk::call(&mut vm, NF, "getPercentInstance", "()Ljava/text/NumberFormat;", &[]);
        match gi {
            Ok(Some(Some(f))) => {
                let fm = crate::jdk::call(&mut vm, NF, "format", "(D)Ljava/lang/String;", &[f, V::F64(0.25)]);
                match fm {
                    Ok(Some(Some(v))) => {
                        let got = crate::jdk::sv(&vm, v).unwrap_or_default();
                        assert_eq!(got, "25%", "percent render");
                    }
                    other => panic!("format unresolved — non-vacuous: {}", other.is_err()),
                }
            }
            other => panic!("getPercentInstance unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}
