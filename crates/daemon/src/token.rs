//! The connection token: created once per daemon start, compared without leaking timing.

use protocol::Token;

const TOKEN_BYTES: usize = 32;

/// Creates a token from the operating system's secure random source.
pub fn generate() -> Result<Token, getrandom::Error> {
    let mut bytes = [0_u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes)?;
    Ok(Token(hex(&bytes)))
}

/// Compares two tokens in time that depends only on their length, not on where they differ.
pub fn matches(expected: &Token, presented: &Token) -> bool {
    let expected = expected.0.as_bytes();
    let presented = presented.0.as_bytes();
    if expected.len() != presented.len() {
        return false;
    }
    expected
        .iter()
        .zip(presented)
        .fold(0_u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_hex_and_differ_between_calls() {
        let first = generate().unwrap();
        let second = generate().unwrap();
        assert_eq!(first.0.len(), TOKEN_BYTES * 2);
        assert!(first.0.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn matching_requires_the_exact_token() {
        let token = Token("abcd".into());
        assert!(matches(&token, &Token("abcd".into())));
        assert!(!matches(&token, &Token("abce".into())));
        assert!(!matches(&token, &Token("abc".into())));
        assert!(!matches(&token, &Token(String::new())));
    }
}
