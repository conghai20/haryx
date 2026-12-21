//! Which account a "most quota left" target should carry.

/// One account a target may carry.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub email: String,
    /// Percent left before the binding window's limit (`None`: no reading yet).
    pub headroom: Option<f64>,
    /// Headroom at or under which the account counts as used up: `100 - its threshold`.
    pub floor: f64,
}

impl Candidate {
    fn is_fresh(&self) -> bool {
        self.headroom.is_none_or(|h| h > self.floor)
    }

    /// Accounts under their threshold first (most headroom first), then unread ones, then used-up
    /// ones (most headroom first).
    fn rank(&self) -> (u8, f64) {
        match self.headroom {
            Some(h) if h > self.floor => (2, h),
            None => (1, 0.0),
            Some(h) => (0, h),
        }
    }
}

/// The account to carry: the one carried now while it stays under its threshold (so the secret is
/// not rewritten on every small change), otherwise the best ranked. Ties go to the earlier account.
/// `None` only when there is no candidate.
pub fn choose<'a>(candidates: &'a [Candidate], current: Option<&str>) -> Option<&'a Candidate> {
    if let Some(kept) = current
        .and_then(|email| {
            candidates
                .iter()
                .find(|c| c.email.eq_ignore_ascii_case(email))
        })
        .filter(|c| c.is_fresh())
    {
        return Some(kept);
    }
    candidates.iter().fold(None, |best, c| match best {
        Some(b) if Candidate::rank(b) >= c.rank() => Some(b),
        _ => Some(c),
    })
}
