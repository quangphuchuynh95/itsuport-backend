use rstest::rstest;

use super::*;

fn mask(text: &str) -> String {
    Masking::new([text]).mask(text)
}

#[rstest]
#[case("mail ann@example.com now", "mail [EMAIL_1] now")]
#[case("call 0912345678", "call [PHONE_1]")]
#[case("sđt: 0912 345 678.", "sđt: [PHONE_1].")]
#[case("gọi 84912345678 nhé", "gọi [PHONE_1] nhé")]
#[case("+84 (0)912-345-678", "[PHONE_1]")]
#[case("office (028) 3822 1234", "office ([PHONE_1]")]
#[case("+1 415 555 0132", "[PHONE_1]")]
#[case("card 4111 1111 1111 1111", "card [CARD_1]")]
#[case("DE89370400440532013000", "[IBAN_1]")]
#[case("CCCD: 001099123456", "CCCD: [ID_1]")]
#[case(
    "số căn cước công dân của tôi là 001 099 123 456",
    "số căn cước công dân của tôi là [ID_1]"
)]
#[case("can cuoc 001099123456, CMND 123456789", "can cuoc [ID_1], CMND [ID_2]")]
#[case("ping 10.0.0.5.", "ping [IP_1].")]
#[case("http://10.0.0.5:8080/x", "http://[IP_1]:8080/x")]
#[case("from fe80::1%eth0 to 2001:db8::7: lost", "from [IP_1]%eth0 to [IP_2]: lost")]
#[case("mac 00:1A:2B:3C:4D:5E", "mac [MAC_1]")]
fn personal_data_gets_a_placeholder_and_comes_back(#[case] text: &str, #[case] expected: &str) {
    let mut masking = Masking::new([text]);
    let masked = masking.mask(text);
    assert_eq!(masked, expected);
    assert_eq!(masking.restore(&masked), text);
}

#[rstest]
#[case("password: hunter", "password: [SECRET]")]
#[case("DB_PASSWORD=a\"b,c;d next", "DB_PASSWORD=[SECRET] next")]
#[case(
    r#"{"password":"two words","user":"ann"}"#,
    r#"{"password":"[SECRET]","user":"ann"}"#
)]
#[case("**Password:** abc", "**Password:** [SECRET]")]
#[case("Mật khẩu: abc", "Mật khẩu: [SECRET]")]
#[case("mat khau wifi la Abc12345", "mat khau wifi la [SECRET]")]
#[case("mật khẩu của em là 123456 ạ", "mật khẩu của em là [SECRET] ạ")]
#[case("The password for the VPN is Tr0ub4dor.", "The password for the VPN is [SECRET]")]
#[case("api_key = k3yk3y", "api_key = [SECRET]")]
#[case("token: abcdefghijklmnopqrst", "token: [SECRET]")]
#[case("Authorization: Basic YW5uOnB3", "Authorization: [SECRET]")]
#[case("sent Bearer abcdefghijklmnop12", "sent Bearer [SECRET]")]
#[case("https://ann:pw@git.example.com/x", "https://[SECRET]@git.example.com/x")]
#[case("key AKIAIOSFODNN7EXAMPLE", "key [SECRET]")]
#[case("glpat-abcdefghij0123456789", "[SECRET]")]
#[case("ghp_abcdefghijklmnopqrstuvwxyz0123456789", "[SECRET]")]
#[case("sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789", "[SECRET]")]
#[case(
    "a -----BEGIN RSA PRIVATE KEY-----\nMII\n-----END RSA PRIVATE KEY----- b",
    "a [SECRET] b"
)]
#[case("a -----BEGIN PRIVATE KEY-----\nMII cut", "a [SECRET]")]
#[case(r#"["-----BEGIN PRIVATE KEY-----\nMII","b"]"#, r#"["[SECRET]","b"]"#)]
fn secrets_are_gone_for_good(#[case] text: &str, #[case] expected: &str) {
    let mut masking = Masking::new([text]);
    let masked = masking.mask(text);
    assert_eq!(masked, expected);
    assert_eq!(masking.restore(&masked), expected);
}

#[rstest]
#[case("thread panicked at std::fmt::Display, a::b, core::fmt")]
#[case("01912345-6789-7012-8345-091234567890")]
#[case("2026-12-28 10:11:12,123 and 03-04-2026 10:20 and 12:30:45")]
#[case("IT-1001 failed 1048576 times, exit code 137, version 10.0.19045")]
#[case("the password is wrong. My password is not-working")]
#[case("password reset failed")]
#[case("token: expired, api key: missing")]
#[case("mật khẩu là gì? Tôi quên mật khẩu")]
#[case("commit 9ed9560f091234567812ab")]
fn ordinary_text_stays(#[case] text: &str) {
    assert_eq!(mask(text), text);
}

#[test]
fn a_value_keeps_its_placeholder_and_typed_placeholders_are_not_reused() {
    let texts = ["[EMAIL_1] ann@example.com", "bob@example.com, ann@example.com"];
    let mut masking = Masking::new(texts);
    let masked = texts.map(|text| masking.mask(text));
    assert_eq!(masked, ["[EMAIL_1] [EMAIL_2]", "[EMAIL_3], [EMAIL_2]"]);
    assert_eq!(masked.map(|text| masking.restore(&text)), texts);
}

#[test]
fn escaped_line_breaks_are_not_part_of_a_value() {
    let text = r#"{"text":"Hi\nann@example.com\n0912345678\t\u003cbob@example.com"}"#;
    let expected = r#"{"text":"Hi\n[EMAIL_1]\n[PHONE_1]\t\u003c[EMAIL_2]"}"#;
    assert_eq!(mask(text), expected);
    // The backslash may belong to the password, so rather too much disappears.
    assert_eq!(mask(r"password: x\nThen it failed"), "password: [SECRET] it failed");
}

#[test]
fn overlapping_values_leave_nothing() {
    assert_eq!(mask("password: 0912345678,ann@example.com"), "password: [SECRET]");
}

#[test]
fn debug_does_not_show_the_values() {
    let mut masking = Masking::new([]);
    masking.mask("ann@example.com");
    assert_eq!(format!("{masking:?}"), "Masking { values: 1, .. }");
}

#[rstest]
#[case("plain", 5)]
#[case("to [EMA", 3)]
#[case("to [", 3)]
#[case("[EMAIL_1]", 9)]
#[case("[link](x)", 9)]
#[case("[AAAAAAAAAAAAAAAAAAAAAAAAAAAA", 29)]
fn only_a_possible_placeholder_has_to_wait(#[case] text: &str, #[case] expected: usize) {
    assert_eq!(complete_len(text), expected);
}
