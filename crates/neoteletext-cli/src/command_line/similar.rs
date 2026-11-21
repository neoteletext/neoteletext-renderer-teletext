//! The name most like a mistyped one, for a usage error's tip.
//!
//! Similarity is Jaro's (M. A. Jaro, "Advances in record-linkage
//! methodology as applied to matching the 1985 census of Tampa, Florida",
//! Journal of the American Statistical Association 84, 1989): characters
//! match when they are equal and no further apart than half the longer
//! name less one, and the similarity is the mean of the matched share of
//! each name and of the matches in the same order.

/// The least similarity for a name to be suggested, the threshold the
/// command line's tips have always used.
const THRESHOLD: f64 = 0.7;

/// Jaro's similarity of `left` and `right`, from 0 (nothing in common) to
/// 1 (equal).
fn jaro(left: &str, right: &str) -> f64 {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    if left.is_empty() && right.is_empty() {
        return 1.0;
    }
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let window = (left.len().max(right.len()) / 2).saturating_sub(1);
    let mut right_matched = vec![false; right.len()];
    let mut left_matches: Vec<char> = Vec::new();
    for (at, &letter) in left.iter().enumerate() {
        let start = at.saturating_sub(window);
        let end = at.saturating_add(window).saturating_add(1).min(right.len());
        for other in start..end {
            let free = right_matched.get(other).is_some_and(|matched| !matched);
            if free && right.get(other) == Some(&letter) {
                if let Some(matched) = right_matched.get_mut(other) {
                    *matched = true;
                }
                left_matches.push(letter);
                break;
            }
        }
    }
    if left_matches.is_empty() {
        return 0.0;
    }
    let right_in_order = right.iter().zip(&right_matched).filter(|(_, matched)| **matched).map(|(letter, _)| letter);
    let out_of_order = left_matches.iter().zip(right_in_order).filter(|(a, b)| a != b).count();
    let matches = count(left_matches.len());
    let transpositions = count(out_of_order) / 2.0;
    (matches / count(left.len()) + matches / count(right.len()) + (matches - transpositions) / matches) / 3.0
}

/// A count as a float, exactly for any count a command line has.
fn count(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::from(u32::MAX), f64::from)
}

/// The candidate most similar to `typed`, if one is similar enough; of
/// equals, the last.
pub(super) fn most_similar<'candidate>(
    typed: &str,
    candidates: impl Iterator<Item = &'candidate str>,
) -> Option<&'candidate str> {
    candidates
        .map(|candidate| (jaro(typed, candidate), candidate))
        .filter(|(similarity, _)| *similarity > THRESHOLD)
        .max_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, candidate)| candidate)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, reason = "the similarities compared are exact fractions of small counts")]
    use super::*;

    /// The worked examples of Jaro's measure: MARTHA and MARHTA share six
    /// letters with one transposition, (1 + 1 + 5/6) / 3; DIXON and
    /// DICKSONX share four, (4/5 + 4/8 + 1) / 3.
    #[test]
    fn jaro_gives_the_known_values() {
        assert!((jaro("MARTHA", "MARHTA") - 17.0 / 18.0).abs() < 1e-12);
        assert!((jaro("DIXON", "DICKSONX") - (0.8 + 0.5 + 1.0) / 3.0).abs() < 1e-12);
        assert_eq!(jaro("abc", "xyz"), 0.0);
        assert_eq!(jaro("", ""), 1.0);
    }

    /// The tips neottx's errors have always given.
    #[test]
    fn similar_names_are_the_ones_suggested() {
        assert_eq!(most_similar("lvel", ["format", "level", "pid"].into_iter()), Some("level"));
        assert_eq!(most_similar("2", ["1", "1.5", "2.5", "3.5"].into_iter()), Some("2.5"));
        assert_eq!(most_similar("lst", ["list", "show", "view"].into_iter()), Some("list"));
        assert_eq!(most_similar("bogus", ["format", "level"].into_iter()), None);
    }
}
