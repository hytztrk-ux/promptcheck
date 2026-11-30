//! English and Turkish texts for everything promptcheck prints for people.
//!
//! Machine-readable output (JSON keys, JUnit attribute names, exit codes)
//! is the same in both languages. Templates use `{0}`, `{1}`, ... placeholders,
//! filled with [`fill`].

use std::fmt::Display;

use crate::config::Language;

pub struct Texts {
    pub lang: Language,
    // Statuses.
    pub pass: &'static str,
    pub fail: &'static str,
    pub error: &'static str,
    // Table.
    pub h_status: &'static str,
    pub h_test: &'static str,
    pub h_model: &'static str,
    pub h_latency: &'static str,
    pub h_tokens: &'static str,
    pub h_note: &'static str,
    pub h_passed: &'static str,
    pub h_avg_latency: &'static str,
    pub h_cost: &'static str,
    pub n_assertions_failed: &'static str,
    pub n_cached: &'static str,
    pub n_runs_passed: &'static str,
    pub n_request_failed: &'static str,
    pub n_snapshot_written: &'static str,
    // Sections and summary.
    pub plan: &'static str,
    pub failures: &'static str,
    pub models: &'static str,
    pub summary: &'static str,
    pub from_cache: &'static str,
    pub not_run: &'static str,
    pub judge_note: &'static str,
    pub no_match: &'static str,
    pub run_label: &'static str,
    pub on_model: &'static str,
    pub expected: &'static str,
    pub got: &'static str,
    pub snapshot: &'static str,
    pub more_lines: &'static str,
    // Assertion results.
    pub a_missing: &'static str,
    pub a_none_found: &'static str,
    pub a_found: &'static str,
    pub a_not_equal: &'static str,
    pub a_no_match: &'static str,
    pub a_not_start: &'static str,
    pub a_not_end: &'static str,
    pub a_too_short: &'static str,
    pub a_too_long: &'static str,
    pub u_chars: &'static str,
    pub u_words: &'static str,
    pub a_not_json: &'static str,
    pub a_schema: &'static str,
    pub a_path_missing: &'static str,
    pub a_path_value: &'static str,
    pub a_slow: &'static str,
    pub a_no_usage: &'static str,
    pub a_tokens_total: &'static str,
    pub a_tokens_input: &'static str,
    pub a_tokens_output: &'static str,
    pub a_cost: &'static str,
    pub a_judge_fail: &'static str,
    pub a_judge_unreadable: &'static str,
    pub a_judge_error: &'static str,
    pub a_no_snapshot: &'static str,
    pub a_snapshot_changed: &'static str,
    pub a_snapshot_io: &'static str,
    pub a_skipped_cached_latency: &'static str,
    // Other commands.
    pub check_ok: &'static str,
    pub check_calls: &'static str,
    pub warning: &'static str,
    pub wrote: &'static str,
    pub init_next: &'static str,
    pub judge_calls: &'static str,
    pub h_tags: &'static str,
    pub h_cases: &'static str,
    pub h_assertions: &'static str,
}

pub const EN: Texts = Texts {
    lang: Language::En,
    pass: "PASS",
    fail: "FAIL",
    error: "ERROR",
    h_status: "STATUS",
    h_test: "TEST",
    h_model: "MODEL",
    h_latency: "LATENCY",
    h_tokens: "TOKENS",
    h_note: "NOTE",
    h_passed: "PASSED",
    h_avg_latency: "AVG LATENCY",
    h_cost: "COST",
    n_assertions_failed: "{0} of {1} assertion(s) failed",
    n_cached: "cached",
    n_runs_passed: "{0}/{1} runs passed, needs {2}",
    n_request_failed: "request failed",
    n_snapshot_written: "snapshot written",
    plan: "{0} test(s) on {1} model(s): {2} call(s)",
    failures: "Failures",
    models: "Models",
    summary: "{0} passed, {1} failed, {2} errors in {3}",
    from_cache: "{0} answer(s) from cache",
    not_run: "{0} not run (fail-fast)",
    judge_note: "Judge assertions are graded by a model; their verdicts can change between runs.",
    no_match: "No tests match the filter.",
    run_label: "run",
    on_model: "on",
    expected: "expected",
    got: "got",
    snapshot: "snapshot",
    more_lines: "... {0} more line(s)",
    a_missing: "does not contain {0}",
    a_none_found: "contains none of {0}",
    a_found: "contains {0}",
    a_not_equal: "differs from the expected text",
    a_no_match: "does not match {0}",
    a_not_start: "does not start with {0}",
    a_not_end: "does not end with {0}",
    a_too_short: "{0} {1}, at least {2} required",
    a_too_long: "{0} {1}, at most {2} allowed",
    u_chars: "characters",
    u_words: "words",
    a_not_json: "not valid JSON: {0}",
    a_schema: "{0} schema violation(s)",
    a_path_missing: "{0} not found",
    a_path_value: "{0} is {1}, expected {2}",
    a_slow: "took {0}, limit {1}",
    a_no_usage: "skipped: the provider did not report token usage",
    a_tokens_total: "{0} tokens in total, limit {1}",
    a_tokens_input: "{0} input tokens, limit {1}",
    a_tokens_output: "{0} output tokens, limit {1}",
    a_cost: "cost {0}, limit {1}",
    a_judge_fail: "judge says no: {0}",
    a_judge_unreadable: "the judge's reply could not be read: {0}",
    a_judge_error: "judge request failed: {0}",
    a_no_snapshot: "no snapshot recorded yet (run with --update-snapshots)",
    a_snapshot_changed: "the answer differs from the recorded snapshot",
    a_snapshot_io: "cannot access the snapshot file: {0}",
    a_skipped_cached_latency: "measured when the answer was first fetched (cached)",
    check_ok: "Test file OK: {0} test(s), {1} model(s), {2} provider(s).",
    check_calls: "A full run makes {0} model call(s){1}.",
    warning: "warning",
    wrote: "Wrote {0}",
    init_next: "Edit it, then run `promptcheck check` and `promptcheck run`.",
    judge_calls: " plus up to {0} judge call(s)",
    h_tags: "TAGS",
    h_cases: "CASES",
    h_assertions: "ASSERTIONS",
};

pub const TR: Texts = Texts {
    lang: Language::Tr,
    pass: "GEÇTİ",
    fail: "KALDI",
    error: "HATA",
    h_status: "DURUM",
    h_test: "TEST",
    h_model: "MODEL",
    h_latency: "SÜRE",
    h_tokens: "TOKEN",
    h_note: "NOT",
    h_passed: "GEÇEN",
    h_avg_latency: "ORT. SÜRE",
    h_cost: "MALİYET",
    n_assertions_failed: "{1} kontrolden {0} tanesi tutmadı",
    n_cached: "önbellekten",
    n_runs_passed: "{1} çalıştırmanın {0} tanesi geçti, gereken {2}",
    n_request_failed: "istek başarısız",
    n_snapshot_written: "anlık görüntü yazıldı",
    plan: "{0} test, {1} model: {2} çağrı",
    failures: "Başarısız olanlar",
    models: "Modeller",
    summary: "{0} geçti, {1} kaldı, {2} hata; süre {3}",
    from_cache: "{0} yanıt önbellekten geldi",
    not_run: "{0} test çalıştırılmadı (fail-fast)",
    judge_note: "Hakem (judge) kontrollerini bir model değerlendirir; kararları çalıştırmadan çalıştırmaya değişebilir.",
    no_match: "Filtreyle eşleşen test yok.",
    run_label: "çalıştırma",
    on_model: "model:",
    expected: "beklenen",
    got: "gelen",
    snapshot: "kayıt",
    more_lines: "... {0} satır daha",
    a_missing: "{0} içermiyor",
    a_none_found: "{0} değerlerinden hiçbirini içermiyor",
    a_found: "{0} içeriyor",
    a_not_equal: "beklenen metinden farklı",
    a_no_match: "{0} ile eşleşmiyor",
    a_not_start: "{0} ile başlamıyor",
    a_not_end: "{0} ile bitmiyor",
    a_too_short: "{0} {1}; en az {2} olmalı",
    a_too_long: "{0} {1}; en fazla {2} olabilir",
    u_chars: "karakter",
    u_words: "kelime",
    a_not_json: "geçerli JSON değil: {0}",
    a_schema: "{0} şema ihlali",
    a_path_missing: "{0} bulunamadı",
    a_path_value: "{0} değeri {1}, beklenen {2}",
    a_slow: "{0} sürdü, sınır {1}",
    a_no_usage: "atlandı: sağlayıcı token kullanımını bildirmedi",
    a_tokens_total: "toplam {0} token, sınır {1}",
    a_tokens_input: "{0} girdi tokenı, sınır {1}",
    a_tokens_output: "{0} çıktı tokenı, sınır {1}",
    a_cost: "maliyet {0}, sınır {1}",
    a_judge_fail: "hakem onaylamadı: {0}",
    a_judge_unreadable: "hakemin yanıtı okunamadı: {0}",
    a_judge_error: "hakem isteği başarısız: {0}",
    a_no_snapshot: "henüz kayıtlı anlık görüntü yok (--update-snapshots ile çalıştırın)",
    a_snapshot_changed: "yanıt kayıtlı anlık görüntüden farklı",
    a_snapshot_io: "anlık görüntü dosyasına erişilemiyor: {0}",
    a_skipped_cached_latency: "yanıt ilk alındığında ölçüldü (önbellekten)",
    check_ok: "Test dosyası geçerli: {0} test, {1} model, {2} sağlayıcı.",
    check_calls: "Tam bir çalıştırma {0} model çağrısı yapar{1}.",
    warning: "uyarı",
    wrote: "{0} yazıldı",
    init_next: "Düzenleyin, ardından `promptcheck check` ve `promptcheck run` çalıştırın.",
    judge_calls: ", artı en fazla {0} hakem çağrısı",
    h_tags: "ETİKETLER",
    h_cases: "DURUM",
    h_assertions: "KONTROLLER",
};

pub fn texts(lang: Language) -> &'static Texts {
    match lang {
        Language::En => &EN,
        Language::Tr => &TR,
    }
}

/// Replace `{0}`, `{1}`, ... with the given values.
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = template.to_owned();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), &a.to_string());
    }
    out
}

/// Pick a language from the usual locale variables (`LC_ALL`,
/// `LC_MESSAGES`, `LANG`): Turkish if the first one set starts with `tr`.
pub fn detect(lookup: &dyn Fn(&str) -> Option<String>) -> Language {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(v) = lookup(var).filter(|v| !v.is_empty()) {
            return if v.to_ascii_lowercase().starts_with("tr") {
                Language::Tr
            } else {
                Language::En
            };
        }
    }
    Language::En
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_replaces_numbered_placeholders() {
        assert_eq!(
            fill(EN.n_assertions_failed, &[&1, &3]),
            "1 of 3 assertion(s) failed"
        );
        assert_eq!(
            fill(TR.n_assertions_failed, &[&1, &3]),
            "3 kontrolden 1 tanesi tutmadı"
        );
    }

    #[test]
    fn detects_turkish_locale() {
        let env = |v: &str| (v == "LANG").then(|| "tr_TR.UTF-8".to_owned());
        assert_eq!(detect(&env), Language::Tr);
        let env = |v: &str| match v {
            "LC_ALL" => Some("C".to_owned()),
            "LANG" => Some("tr_TR.UTF-8".to_owned()),
            _ => None,
        };
        assert_eq!(detect(&env), Language::En);
        assert_eq!(detect(&|_| None), Language::En);
    }

    #[test]
    fn both_languages_use_the_same_placeholders() {
        let pairs = [
            (EN.summary, TR.summary),
            (EN.n_runs_passed, TR.n_runs_passed),
            (EN.a_path_value, TR.a_path_value),
            (EN.a_too_short, TR.a_too_short),
            (EN.check_calls, TR.check_calls),
            (EN.plan, TR.plan),
        ];
        for (en, tr) in pairs {
            for i in 0..4 {
                let p = format!("{{{i}}}");
                assert_eq!(en.contains(&p), tr.contains(&p), "{en} / {tr}");
            }
        }
    }
}
