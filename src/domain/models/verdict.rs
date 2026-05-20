/// Normalized verdict constants returned by the Argos gateway.
pub struct Verdict;

impl Verdict {
    pub const ALLOW: &'static str = "ALLOW";
    pub const BLOCK: &'static str = "BLOCK";
    pub const FLAG:  &'static str = "FLAG";

    pub fn is_block(raw: &str) -> bool {
        raw.eq_ignore_ascii_case(Self::BLOCK)
    }
}
