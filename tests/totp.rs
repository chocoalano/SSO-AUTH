use app::support::totp;

const RFC_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

#[test]
fn codes_match_the_rfc_6238_vectors() {
    for (time, code) in [
        (59, "287082"),
        (1_111_111_109, "081804"),
        (1_234_567_890, "005924"),
        (2_000_000_000, "279037"),
    ] {
        assert_eq!(totp::code_at(RFC_SECRET, time / totp::PERIOD).as_deref(), Some(code));
    }
}

#[test]
fn a_code_is_accepted_one_step_either_side_and_no_further() {
    let code = totp::code_at(RFC_SECRET, 100).unwrap();

    for step in [99, 100, 101] {
        assert_eq!(totp::matching_step(RFC_SECRET, &code, step * totp::PERIOD), Some(100));
    }
    for step in [98, 102] {
        assert_eq!(totp::matching_step(RFC_SECRET, &code, step * totp::PERIOD), None);
    }
}

#[test]
fn a_new_secret_is_160_bits_an_authenticator_can_read() {
    let secret = totp::generate_secret();

    assert_eq!(secret.len(), 32);
    assert!(totp::code_at(&secret, 1).is_some());
    assert_ne!(secret, totp::generate_secret());
    assert_eq!(
        totp::uri(&secret, "budi+uji@example.com", "Acme Suite"),
        format!("otpauth://totp/Acme%20Suite:budi%2Buji%40example.com?secret={secret}&issuer=Acme%20Suite")
    );
}
