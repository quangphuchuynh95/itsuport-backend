use super::*;

#[test]
fn tokens_are_long_and_different() {
    let token = generate();
    assert_eq!(token.len(), 43);
    assert_ne!(token, generate());
}

#[test]
fn hashes_match_a_known_value() {
    assert_eq!(
        sha256_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
