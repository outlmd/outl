use super::query::{MAX_APPEND_BYTES, MAX_URL_BYTES};
use super::*;

fn append(url: &str) -> DailyAppend {
    match parse_deep_link(url) {
        Ok(DeepLinkTarget::DailyAppend(a)) => a,
        other => panic!("expected DailyAppend for {url}, got {other:?}"),
    }
}

fn day(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d)
}

#[test]
fn a_full_link_parses() {
    let a = append("outl://daily/2026-12-10?append=Weekly%20sync&key=uid%7C1&source=calblend");
    assert_eq!(
        a,
        DailyAppend {
            date: day(2026, 12, 10),
            markdown: "Weekly sync".into(),
            key: "uid|1".into(),
            source: Some("calblend".into()),
        }
    );
}

#[test]
fn today_means_no_date_and_the_source_is_optional() {
    let a = append("outl://daily/today?append=x&key=k");
    assert_eq!(a.date, None);
    assert_eq!(a.source, None);
}

#[test]
fn newlines_unicode_refs_and_reserved_characters_survive_decoding() {
    let md = "- Reunião\n  - [[@Nome]]\n  - a&b=c";
    let enc = "-%20Reuni%C3%A3o%0A%20%20-%20%5B%5B%40Nome%5D%5D%0A%20%20-%20a%26b%3Dc";
    let a = append(&format!("outl://daily/2026-12-10?append={enc}&key=k"));
    assert_eq!(a.markdown, md);
}

#[test]
fn raw_unicode_and_an_equals_sign_in_the_value_pass_through() {
    let a = append("outl://daily/2026-12-10?append=São=Paulo&key=k");
    assert_eq!(a.markdown, "São=Paulo");
}

#[test]
fn plus_is_a_literal_plus_not_a_space() {
    let a = append("outl://daily/2026-12-10?append=C%2B%2B+and+Rust&key=k");
    assert_eq!(a.markdown, "C+++and+Rust");
}

#[test]
fn hex_digits_are_case_insensitive() {
    let a = append("outl://daily/2026-12-10?append=%c3%A3&key=k");
    assert_eq!(a.markdown, "ã");
}

#[test]
fn bad_percent_escapes_and_non_utf8_are_rejected() {
    for bad in ["%", "%4", "%zz", "ab%2"] {
        assert_eq!(
            parse_deep_link(&format!("outl://daily/2026-12-10?append={bad}&key=k")),
            Err(DeepLinkError::BadPercentEncoding),
            "{bad}"
        );
    }
    assert_eq!(
        parse_deep_link("outl://daily/2026-12-10?append=%FF%FE&key=k"),
        Err(DeepLinkError::InvalidUtf8)
    );
}

#[test]
fn unknown_params_are_ignored_even_when_malformed() {
    let a = append("outl://daily/2026-12-10?utm=%zz&append=x&flag&key=k&&x=1");
    assert_eq!(a.markdown, "x");
}

#[test]
fn param_names_may_be_percent_encoded() {
    let a = append("outl://daily/2026-12-10?%61ppend=x&k%65y=k");
    assert_eq!((a.markdown.as_str(), a.key.as_str()), ("x", "k"));
}

#[test]
fn duplicates_of_a_known_param_reject() {
    for (url, name) in [
        ("outl://daily/today?append=a&append=b&key=k", "append"),
        ("outl://daily/today?append=a&key=k&key=j", "key"),
        (
            "outl://daily/today?append=a&key=k&source=a&source=b",
            "source",
        ),
    ] {
        assert_eq!(
            parse_deep_link(url),
            Err(DeepLinkError::DuplicateParam(name.into())),
            "{url}"
        );
    }
}

#[test]
fn an_unknown_param_repeated_is_fine() {
    append("outl://daily/today?x=1&x=2&append=a&key=k");
}

#[test]
fn append_must_not_be_blank() {
    for url in [
        "outl://daily/today?append=&key=k",
        "outl://daily/today?append&key=k",
        "outl://daily/today?append=%20%0A%09&key=k",
    ] {
        assert_eq!(
            parse_deep_link(url),
            Err(DeepLinkError::EmptyAppend),
            "{url}"
        );
    }
}

#[test]
fn the_decoded_payload_is_capped_at_8_kib() {
    let ok = "a".repeat(MAX_APPEND_BYTES);
    assert_eq!(
        append(&format!("outl://daily/today?append={ok}&key=k"))
            .markdown
            .len(),
        MAX_APPEND_BYTES
    );
    let big = "a".repeat(MAX_APPEND_BYTES + 1);
    assert_eq!(
        parse_deep_link(&format!("outl://daily/today?append={big}&key=k")),
        Err(DeepLinkError::AppendTooLarge)
    );
    // The cap is on decoded bytes, not characters.
    let wide = "ã".repeat(MAX_APPEND_BYTES / 2 + 1);
    assert_eq!(
        parse_deep_link(&format!("outl://daily/today?append={wide}&key=k")),
        Err(DeepLinkError::AppendTooLarge)
    );
}

#[test]
fn the_whole_url_is_capped_at_16_kib_before_decoding() {
    let pad = "x".repeat(MAX_URL_BYTES);
    assert_eq!(
        parse_deep_link(&format!("outl://daily/today?append=a&key=k&pad={pad}")),
        Err(DeepLinkError::TooLong)
    );
    // Under the cap an unknown param of any size is simply ignored.
    let pad = "x".repeat(MAX_URL_BYTES - 200);
    append(&format!("outl://daily/today?append=a&key=k&pad={pad}"));
}

#[test]
fn key_is_required_and_restricted() {
    assert_eq!(
        parse_deep_link("outl://daily/today?append=a"),
        Err(DeepLinkError::MissingKey)
    );
    let too_long = "k".repeat(129);
    for key in ["", "a b", "a%2Fb", "a%23b", "caf%C3%A9", "a%0Ab", &too_long] {
        assert_eq!(
            parse_deep_link(&format!("outl://daily/today?append=a&key={key}")),
            Err(DeepLinkError::InvalidKey),
            "{key:?}"
        );
    }
    let longest = "k".repeat(128);
    append(&format!("outl://daily/today?append=a&key={longest}"));
    for key in ["AZaz09._:@|-", "ABC123%40x.com%7C1767225600"] {
        append(&format!("outl://daily/today?append=a&key={key}"));
    }
}

#[test]
fn source_is_optional_but_must_be_valid_when_given() {
    let too_long = "s".repeat(33);
    for source in ["", "Calblend", "cal_blend", "cal blend", &too_long] {
        assert_eq!(
            parse_deep_link(&format!(
                "outl://daily/today?append=a&key=k&source={source}"
            )),
            Err(DeepLinkError::InvalidSource),
            "{source:?}"
        );
    }
    let longest = "s".repeat(32);
    let a = append(&format!(
        "outl://daily/today?append=a&key=k&source={longest}"
    ));
    assert_eq!(a.source, Some(longest));
}

#[test]
fn dates_must_be_canonical_real_and_in_range() {
    for bad in [
        "2026-13-01",
        "2026-02-30",
        "yesterday",
        "2026-1-5",
        "+2026-01-05",
        "",
    ] {
        assert_eq!(
            parse_deep_link(&format!("outl://daily/{bad}?append=a&key=k")),
            Err(DeepLinkError::InvalidDate(bad.into())),
            "{bad:?}"
        );
    }
    for out in ["1899-12-31", "3000-01-01", "0001-01-01"] {
        assert_eq!(
            parse_deep_link(&format!("outl://daily/{out}?append=a&key=k")),
            Err(DeepLinkError::DateOutOfRange(out.into())),
            "{out}"
        );
    }
    assert_eq!(
        append("outl://daily/1900-01-01?append=a&key=k").date,
        day(1900, 1, 1)
    );
    assert_eq!(
        append("outl://daily/2999-12-31?append=a&key=k").date,
        day(2999, 12, 31)
    );
}

#[test]
fn a_fragment_is_refused_so_an_unencoded_hash_cannot_truncate_silently() {
    assert_eq!(
        parse_deep_link("outl://daily/today?append=#tag&key=k"),
        Err(DeepLinkError::Malformed)
    );
    assert_eq!(
        append("outl://daily/today?append=%23tag&key=k").markdown,
        "#tag"
    );
}

#[test]
fn a_query_without_append_is_rejected_as_it_always_was() {
    for url in [
        "outl://daily/2026-12-10?x=1",
        "outl://daily/today?",
        "outl://daily/today?key=k&source=s",
    ] {
        let payload = url.strip_prefix("outl://daily/").unwrap();
        assert_eq!(
            parse_deep_link(url),
            Err(DeepLinkError::InvalidDate(payload.into())),
            "{url}"
        );
    }
}

#[test]
fn without_a_query_daily_is_exactly_what_it_was() {
    assert_eq!(
        parse_deep_link("outl://daily/today"),
        Ok(DeepLinkTarget::Today)
    );
    assert_eq!(
        parse_deep_link("outl://daily/2026-06-25"),
        Ok(DeepLinkTarget::Daily(day(2026, 6, 25).unwrap()))
    );
    // The 1900..=2999 range belongs to the append form; a plain date keeps
    // taking whatever chrono accepts.
    assert!(matches!(
        parse_deep_link("outl://daily/3000-01-01"),
        Ok(DeepLinkTarget::Daily(_))
    ));
}

#[test]
fn page_and_capture_keep_their_query_behaviour() {
    // Pinned to what the parser did before `append` existed: neither kind
    // reads a query, so it stays part of the payload.
    assert_eq!(
        parse_deep_link("outl://page/foo?x=1"),
        Ok(DeepLinkTarget::Page("foo?x=1".into()))
    );
    assert_eq!(
        parse_deep_link("outl://page/foo?append=x&key=k"),
        Ok(DeepLinkTarget::Page("foo?append=x&key=k".into()))
    );
    assert_eq!(
        parse_deep_link("outl://capture?x=1"),
        Err(DeepLinkError::UnknownKind("capture?x=1".into()))
    );
    assert_eq!(
        parse_deep_link("outl://capture/?append=x&key=k"),
        Err(DeepLinkError::Malformed)
    );
}

#[test]
fn a_url_round_tripped_through_the_url_crate_still_parses() {
    // The deep-link plugin hands the client a `url::Url`, which re-encodes
    // what it was given. Percent-escapes it adds must decode back.
    let a = append("outl://daily/2026-12-10?append=Reuni%C3%A3o%20de%20equipe&key=k");
    assert_eq!(a.markdown, "Reunião de equipe");
}
