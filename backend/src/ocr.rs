//! 冰箱標籤的文字辨識與到期日判讀。
//!
//! 辨識交給本機的 Tesseract（沒有安裝就關閉，改為手動輸入）；`suggest` 是純函式，
//! 從辨識出的文字挑出「有效日期」。原則是**寧可不猜也不要猜錯**：只有標示明確、
//! 唯一的有效日期才會預填，其餘只提供候選，由人確認。

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{Days, NaiveDate};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

const OCR_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub enum Ocr {
    Off,
    Tesseract { path: PathBuf, lang: String },
    /// 只供測試：固定回傳這段文字
    Fixed(String),
}

impl Ocr {
    /// 依序找：環境變數 TESSERACT_PATH、PATH、Windows 預設安裝位置。
    pub fn detect() -> Self {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("TESSERACT_PATH").filter(|p| !p.is_empty()) {
            candidates.push(p.into());
        }
        candidates.push("tesseract".into());
        candidates.push(r"C:\Program Files\Tesseract-OCR\tesseract.exe".into());
        candidates.push(r"C:\Program Files (x86)\Tesseract-OCR\tesseract.exe".into());
        for path in candidates {
            let Ok(out) = std::process::Command::new(&path).arg("--list-langs").output() else { continue };
            if !out.status.success() {
                continue;
            }
            let langs = String::from_utf8_lossy(&out.stdout);
            let has = |l: &str| langs.lines().any(|x| x.trim() == l);
            if !has("eng") {
                continue;
            }
            let lang = if has("chi_tra") { "chi_tra+eng" } else { "eng" };
            tracing::info!("OCR: {} ({lang})", path.display());
            return Ocr::Tesseract { path, lang: lang.into() };
        }
        tracing::warn!("找不到 Tesseract：冰箱登記改為手動輸入到期日（安裝 Tesseract 並設定 TESSERACT_PATH 即可啟用辨識）");
        Ocr::Off
    }

    pub fn available(&self) -> bool {
        !matches!(self, Ocr::Off)
    }

    /// 辨識圖片文字。失敗或逾時回傳 None（呼叫端改為手動輸入）。
    pub async fn read(&self, image: &Path) -> Option<String> {
        match self {
            Ocr::Off => None,
            Ocr::Fixed(text) => Some(text.clone()),
            Ocr::Tesseract { path, lang } => {
                let mut cmd = tokio::process::Command::new(path);
                cmd.arg(image).arg("stdout").args(["-l", lang, "--psm", "11"]).kill_on_drop(true);
                #[cfg(windows)]
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                match tokio::time::timeout(OCR_TIMEOUT, cmd.output()).await {
                    Ok(Ok(out)) if out.status.success() => Some(String::from_utf8_lossy(&out.stdout).into_owned()),
                    Ok(Ok(out)) => {
                        tracing::warn!("tesseract failed: {}", String::from_utf8_lossy(&out.stderr));
                        None
                    }
                    Ok(Err(e)) => {
                        tracing::warn!("tesseract cannot start: {e}");
                        None
                    }
                    Err(_) => {
                        tracing::warn!("tesseract timed out");
                        None
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Suggestion {
    /// 建議的到期日
    pub date: Option<NaiveDate>,
    /// 標示明確、唯一時為 true，App 才會預填並允許直接儲存
    pub confident: bool,
    /// 文字中找到的其他可能日期（不含明確標示為製造日期者）
    pub candidates: Vec<NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Expiry,
    Made,
}

struct Found {
    date: NaiveDate,
    start: usize,
    end: usize,
    /// 兩位數年份、只有年月等不確定的格式
    shaky: bool,
}

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
const EXPIRY_CJK: [&str; 6] = ["有效", "到期", "賞味", "期限", "保存期", "有效期"];
const EXPIRY_ASCII: [&str; 7] = ["EXP", "BB", "BBE", "BEST BEFORE", "USE BY", "EXPIRY", "EXPIRE"];
const MADE_CJK: [&str; 4] = ["製造", "生產", "製造日", "出廠"];
const MADE_ASCII: [&str; 5] = ["MFG", "MFD", "PROD", "PD", "DOM"];

static RE_YMD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{4})\s*[./\-年]\s*(\d{1,2})\s*[./\-月]\s*(\d{1,2})").unwrap());
static RE_DMY_EN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,2})\s*(JAN|FEB|MAR|APR|MAY|JUN|JUL|AUG|SEP|OCT|NOV|DEC)[A-Z]*\.?,?\s*(\d{4})").unwrap());
static RE_MDY_EN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(JAN|FEB|MAR|APR|MAY|JUN|JUL|AUG|SEP|OCT|NOV|DEC)[A-Z]*\.?\s*(\d{1,2}),?\s*(\d{4})").unwrap());
static RE_COMPACT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{4})(\d{2})(\d{2})\b").unwrap());
static RE_DMY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})[./\-](\d{1,2})[./\-](\d{4})\b").unwrap());
static RE_YYMD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{2})[./\-](\d{1,2})[./\-](\d{1,2})\b").unwrap());
static RE_YM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(20\d{2})\s*[./\-年]\s*(\d{1,2})\b").unwrap());

/// 全形轉半角；數字旁被誤認的 O、I、l、| 還原成 0、1；英文轉大寫
fn normalize(text: &str) -> String {
    let widened: Vec<char> = text
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '。' => '.',
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect();
    let digit = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_digit());
    let letter = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphabetic());
    let mut out = String::with_capacity(text.len());
    for (i, &c) in widened.iter().enumerate() {
        let (l, r) = (i.checked_sub(1).and_then(|j| widened.get(j)), widened.get(i + 1));
        let fixed = match c {
            'O' | 'o' | 'I' | 'l' | '|' if (digit(l) || digit(r)) && !letter(l) && !letter(r) => {
                if matches!(c, 'O' | 'o') { '0' } else { '1' }
            }
            _ => c.to_ascii_uppercase(),
        };
        out.push(fixed);
    }
    out
}

fn month_from(name: &str) -> Option<u32> {
    MONTHS.iter().position(|m| *m == name).map(|i| i as u32 + 1)
}

fn last_day(year: i32, month: u32) -> Option<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    first.checked_add_months(chrono::Months::new(1))?.checked_sub_days(Days::new(1))
}

fn find_dates(text: &str) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let add = |found: &mut Vec<Found>, m: regex::Match, date: Option<NaiveDate>, shaky: bool| {
        if let Some(date) = date
            && !found.iter().any(|f| m.start() < f.end && f.start < m.end())
        {
            found.push(Found { date, start: m.start(), end: m.end(), shaky });
        }
    };
    let num = |s: &str| s.parse::<u32>().unwrap_or(0);
    for c in RE_YMD.captures_iter(text) {
        let date = NaiveDate::from_ymd_opt(num(&c[1]) as i32, num(&c[2]), num(&c[3]));
        add(&mut found, c.get(0).unwrap(), date, false);
    }
    for c in RE_DMY_EN.captures_iter(text) {
        let date = month_from(&c[2]).and_then(|m| NaiveDate::from_ymd_opt(num(&c[3]) as i32, m, num(&c[1])));
        add(&mut found, c.get(0).unwrap(), date, false);
    }
    for c in RE_MDY_EN.captures_iter(text) {
        let date = month_from(&c[1]).and_then(|m| NaiveDate::from_ymd_opt(num(&c[3]) as i32, m, num(&c[2])));
        add(&mut found, c.get(0).unwrap(), date, false);
    }
    for c in RE_COMPACT.captures_iter(text) {
        let date = NaiveDate::from_ymd_opt(num(&c[1]) as i32, num(&c[2]), num(&c[3]));
        add(&mut found, c.get(0).unwrap(), date, false);
    }
    for c in RE_DMY.captures_iter(text) {
        // 只認「日在前」：第一個數字大於 12 才不會與月／日順序混淆
        let date = (num(&c[1]) > 12).then(|| NaiveDate::from_ymd_opt(num(&c[3]) as i32, num(&c[2]), num(&c[1]))).flatten();
        add(&mut found, c.get(0).unwrap(), date, false);
    }
    for c in RE_YYMD.captures_iter(text) {
        let date = NaiveDate::from_ymd_opt(2000 + num(&c[1]) as i32, num(&c[2]), num(&c[3]));
        add(&mut found, c.get(0).unwrap(), date, true);
    }
    for c in RE_YM.captures_iter(text) {
        // 後面還接著「.日」的是寫壞的完整日期（例如 2027.02.30），不能當成只有年月
        let rest = &text.as_bytes()[c.get(0).unwrap().end()..];
        if matches!(rest, [b'.' | b'/' | b'-', d, ..] if d.is_ascii_digit()) {
            continue;
        }
        add(&mut found, c.get(0).unwrap(), last_day(num(&c[1]) as i32, num(&c[2])), true);
    }
    found.sort_by_key(|f| f.start);
    found
}

/// `hay` 中最右邊的關鍵字位置；英文關鍵字前後不能是英數字（避免 PD 出現在 PDF、BB 出現在 BBQ）
fn rightmost(hay: &str, words: &[&str], ascii: bool) -> Option<usize> {
    let bytes = hay.as_bytes();
    let mut best = None;
    for w in words {
        for (i, _) in hay.match_indices(w) {
            if ascii {
                let before = i.checked_sub(1).and_then(|j| bytes.get(j)).is_some_and(|b| b.is_ascii_alphanumeric());
                let after = bytes.get(i + w.len()).is_some_and(|b| b.is_ascii_alphanumeric());
                if before || after {
                    continue;
                }
            }
            best = best.max(Some(i));
        }
    }
    best
}

fn label_of(hay: &str) -> Option<Label> {
    let expiry = rightmost(hay, &EXPIRY_CJK, false).max(rightmost(hay, &EXPIRY_ASCII, true));
    let made = rightmost(hay, &MADE_CJK, false).max(rightmost(hay, &MADE_ASCII, true));
    match (expiry, made) {
        (Some(e), Some(m)) => Some(if e > m { Label::Expiry } else { Label::Made }),
        (Some(_), None) => Some(Label::Expiry),
        (None, Some(_)) => Some(Label::Made),
        (None, None) => None,
    }
}

fn tail(s: &str, n: usize) -> &str {
    let skip = s.chars().count().saturating_sub(n);
    s.char_indices().nth(skip).map_or("", |(i, _)| &s[i..])
}

fn head(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// 日期前面同一行的文字；日期在行首時，改看上一行（標籤常印在日期上方）
fn label_before(text: &str, start: usize) -> Option<Label> {
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let same_line = &text[line_start..start];
    if same_line.chars().filter(|c| !c.is_whitespace()).count() >= 2 {
        return label_of(tail(same_line, 14));
    }
    let previous = text[..line_start].trim_end().rsplit('\n').next().unwrap_or("");
    label_of(tail(previous, 14))
}

fn label_after(text: &str, end: usize) -> Option<Label> {
    let line_end = text[end..].find('\n').map_or(text.len(), |i| end + i);
    label_of(head(&text[end..line_end], 6))
}

/// 從辨識文字判讀到期日。`today` 用來排除不合理的日期。
pub fn suggest(text: &str, today: NaiveDate) -> Suggestion {
    let text = normalize(text);
    let (min, max) = (today - Days::new(30), today + Days::new(366 * 5));
    let mut expiry: Vec<(NaiveDate, bool)> = Vec::new();
    let mut other: Vec<NaiveDate> = Vec::new();
    for f in find_dates(&text).into_iter().filter(|f| (min..=max).contains(&f.date)) {
        match label_before(&text, f.start).or_else(|| label_after(&text, f.end)) {
            Some(Label::Made) => {}
            Some(Label::Expiry) => expiry.push((f.date, f.shaky)),
            None => other.push(f.date),
        }
    }
    let mut candidates: Vec<NaiveDate> = expiry.iter().map(|(d, _)| *d).chain(other.iter().copied()).collect();
    candidates.sort();
    candidates.dedup();
    candidates.truncate(4);

    let mut expiry_dates: Vec<NaiveDate> = expiry.iter().map(|(d, _)| *d).collect();
    expiry_dates.sort();
    expiry_dates.dedup();
    let mut other_dates = other;
    other_dates.sort();
    other_dates.dedup();

    match (expiry_dates.as_slice(), other_dates.as_slice()) {
        // 唯一一個標示為有效日期的日期
        ([date], _) => Suggestion { date: Some(*date), confident: !expiry.iter().any(|(_, shaky)| *shaky), candidates },
        // 沒有標示，只找到一個日期：建議但不確定
        ([], [date]) => Suggestion { date: Some(*date), confident: false, candidates },
        _ => Suggestion { date: None, confident: false, candidates },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    const TODAY: (i32, u32, u32) = (2026, 12, 23);

    fn run(text: &str) -> Suggestion {
        suggest(text, d(TODAY.0, TODAY.1, TODAY.2))
    }

    #[test]
    fn labelled_expiry_is_confident() {
        for text in ["有效日期：2027.03.15", "有效日期 2027/3/15", "有效日期：2027年3月15日", "EXP 2027-03-15", "BEST BEFORE: 15 MAR 2027", "Use by Mar 15, 2027", "賞味期限 20270315"] {
            let s = run(text);
            assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), true), "{text}");
        }
    }

    #[test]
    fn made_date_is_ignored_when_expiry_is_labelled() {
        let s = run("製造日期：2026.12.01\n有效日期：2027.06.01");
        assert_eq!((s.date, s.confident), (Some(d(2027, 6, 1)), true));
        assert_eq!(s.candidates, vec![d(2027, 6, 1)]);
        let s = run("MFG 2026.12.01  EXP 2027.06.01");
        assert_eq!((s.date, s.confident), (Some(d(2027, 6, 1)), true));
    }

    #[test]
    fn made_date_alone_is_never_suggested() {
        let s = run("製造日期：2026.12.20");
        assert_eq!(s, Suggestion::default());
    }

    #[test]
    fn label_on_the_previous_line() {
        let s = run("有效日期\n2027.03.15");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), true));
    }

    #[test]
    fn label_after_the_date() {
        let s = run("2027.03.15 EXP");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), true));
    }

    #[test]
    fn single_unlabelled_date_is_only_a_suggestion() {
        let s = run("2027.03.15");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), false));
    }

    #[test]
    fn several_dates_without_labels_give_candidates_only() {
        let s = run("2026.12.01 2027.03.15");
        assert_eq!((s.date, s.confident), (None, false));
        assert_eq!(s.candidates, vec![d(2026, 12, 1), d(2027, 3, 15)]);
    }

    #[test]
    fn two_expiry_dates_are_not_guessed() {
        let s = run("有效日期 2027.03.15 有效日期 2027.04.15");
        assert_eq!((s.date, s.confident), (None, false));
        assert_eq!(s.candidates.len(), 2);
    }

    #[test]
    fn ocr_confusions_are_repaired() {
        let s = run("EXP 2O27.O3.l5");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), true));
    }

    #[test]
    fn full_width_digits_are_read() {
        let s = run("有效日期：２０２７．０３．１５");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), true));
    }

    #[test]
    fn day_first_only_when_unambiguous() {
        let s = run("EXP 15.03.2027");
        assert_eq!(s.date, Some(d(2027, 3, 15)));
        // 03.04.2027 可能是 3 月 4 日也可能是 4 月 3 日：不猜
        assert_eq!(run("EXP 03.04.2027").date, None);
    }

    #[test]
    fn two_digit_year_is_not_confident() {
        let s = run("EXP 27.03.15");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 15)), false));
    }

    #[test]
    fn month_only_means_end_of_month_but_not_confident() {
        let s = run("EXP 2027/03");
        assert_eq!((s.date, s.confident), (Some(d(2027, 3, 31)), false));
    }

    #[test]
    fn implausible_dates_are_dropped() {
        assert_eq!(run("EXP 2019.01.01"), Suggestion::default());
        assert_eq!(run("EXP 2099.01.01"), Suggestion::default());
        assert_eq!(run("EXP 2027.02.30"), Suggestion::default());
        // 剛過期不久的仍然合理（讓人登記後立刻看到「已過期」）
        assert_eq!(run("EXP 2026.12.20").date, Some(d(2026, 12, 20)));
    }

    #[test]
    fn english_keywords_need_word_boundaries() {
        // "PDF" 不是 PD（製造日），"BBQ" 不是 BB（有效日）
        assert_eq!(run("PDF 2027.03.15").date, Some(d(2027, 3, 15)));
        assert!(!run("BBQ 2027.03.15").confident);
    }

    #[test]
    fn garbage_gives_nothing() {
        assert_eq!(run(""), Suggestion::default());
        assert_eq!(run("統一 優格 400g 營養標示 熱量 120 大卡 2027"), Suggestion::default());
    }
}
