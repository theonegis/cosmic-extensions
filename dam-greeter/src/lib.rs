// SPDX-License-Identifier: GPL-3.0-only
//! Shared presentation only. Neither authentication backend is linked into this library.
pub mod avatar;
mod glass;
pub mod power;
pub mod status;
pub mod theme;
pub mod view;

pub const INPUT_HINT: &str = "仅支持英文、数字、空格和英文符号";
pub fn password_text(input: &str) -> bool {
    input.bytes().all(|c| c.is_ascii_graphic() || c == b' ')
}
#[test]
fn password_alphabet() {
    assert!(password_text("Aa Zz 0!@#$%^&*()_+-="));
    for s in ["abc中", "１２", "\t", "x\n", "\0", "é"] {
        assert!(!password_text(s))
    }
}
