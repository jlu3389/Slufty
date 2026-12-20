use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Text(String),
    Number { value: u128, raw_len: usize },
}

impl Ord for Segment {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (
                Self::Number {
                    value: a_val,
                    raw_len: a_len,
                },
                Self::Number {
                    value: b_val,
                    raw_len: b_len,
                },
            ) => a_val.cmp(b_val).then_with(|| a_len.cmp(b_len)),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Number { .. }, Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number { .. }) => Ordering::Greater,
        }
    }
}

impl PartialOrd for Segment {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Precomputed natural sort key (`file2.txt` < `file10.txt`), computed once on directory load
/// so `O(N log N)` comparisons do zero heap allocations.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NaturalSortKey {
    segments: Vec<Segment>,
}

impl NaturalSortKey {
    pub fn new(input: &str) -> Self {
        let mut segments = Vec::new();
        let mut chars = input.chars().peekable();

        while let Some(&ch) = chars.peek() {
            if ch.is_ascii_digit() {
                let mut raw_len = 0usize;
                let mut value = 0u128;
                let mut overflowed = false;
                let mut raw_digits = String::new();

                while let Some(&d) = chars.peek() {
                    if !d.is_ascii_digit() {
                        break;
                    }
                    chars.next();
                    raw_len += 1;
                    if !overflowed {
                        let digit = u128::from(d as u8 - b'0');
                        if let Some(next) = value.checked_mul(10).and_then(|v| v.checked_add(digit))
                        {
                            value = next;
                        } else {
                            overflowed = true;
                            raw_digits = value.to_string();
                            raw_digits.push(d);
                        }
                    } else {
                        raw_digits.push(d);
                    }
                }

                if overflowed {
                    // Fallback for >38-digit numeric runs: preserve length-first numeric ordering in text.
                    segments.push(Segment::Text(format!("#{raw_len:08}:{raw_digits}")));
                } else {
                    segments.push(Segment::Number { value, raw_len });
                }
            } else {
                let mut text = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_digit() {
                        break;
                    }
                    chars.next();
                    for lower in c.to_lowercase() {
                        text.push(lower);
                    }
                }
                segments.push(Segment::Text(text));
            }
        }

        Self { segments }
    }
}

#[cfg(test)]
mod tests {
    use super::NaturalSortKey;

    #[test]
    fn orders_numeric_runs_naturally() {
        let mut names = vec![
            "file10.rs",
            "file2.rs",
            "file1.rs",
            "File02.rs",
            "file20.rs",
        ];
        names.sort_by_key(|n| NaturalSortKey::new(n));
        assert_eq!(
            names,
            vec![
                "file1.rs",
                "file2.rs",
                "File02.rs",
                "file10.rs",
                "file20.rs"
            ]
        );
    }

    #[test]
    fn orders_cjk_and_huge_numbers_safely() {
        let a = NaturalSortKey::new("第2章_架构.md");
        let b = NaturalSortKey::new("第10章_总结.md");
        assert!(a < b);

        let huge_small = NaturalSortKey::new("id_999999999999999999999999999999999999999");
        let huge_large = NaturalSortKey::new("id_1000000000000000000000000000000000000000");
        assert!(huge_small < huge_large);
    }
}
