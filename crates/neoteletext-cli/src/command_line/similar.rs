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

/// The longest typed name, in characters, compared with the names a
/// command has. Jaro's similarity costs about half the typed name's length
/// times each candidate's, and a command line can hold an argument of
/// megabytes (TODO-7184 finding I1), so a longer name gets no tip. No tip
/// is lost: matches are at most the shorter name's length, so the
/// similarity is at most (candidate ÷ typed + 1 + 1) ÷ 3, which is not
/// above [`THRESHOLD`] once the typed name is `NEVER_SIMILAR_RATIO` times
/// the candidate's length, and every name neottx has is at most that
/// fraction of this limit (checked by a test of the command line's
/// description).
pub(crate) const LONGEST_NAME_COMPARED: usize = 256;

/// How many times a candidate's length a typed name must be for the
/// candidate never to be suggested: at this ratio the similarity is at most
/// (1 ÷ 11 + 2) ÷ 3, under [`THRESHOLD`] (asserted by a test). Ten is the
/// exact bound; eleven keeps clear of rounding.
#[cfg(test)]
pub(crate) const NEVER_SIMILAR_RATIO: usize = 11;

/// Jaro's similarity of `left` and `right`, from 0 (nothing in common) to
/// 1 (equal).
#[cfg(test)]
fn jaro(left: &str, right: &str) -> f64 {
    let left: Vec<char> = left.chars().collect();
    jaro_of(&left, right)
}

/// Jaro's similarity of the characters `left` and of `right`.
fn jaro_of(left: &[char], right: &str) -> f64 {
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
/// equals, the last. A name longer than [`LONGEST_NAME_COMPARED`] is like
/// none.
pub(super) fn most_similar<'candidate>(
    typed: &str,
    candidates: impl Iterator<Item = &'candidate str>,
) -> Option<&'candidate str> {
    let typed: Vec<char> = typed.chars().take(LONGEST_NAME_COMPARED.saturating_add(1)).collect();
    if typed.len() > LONGEST_NAME_COMPARED {
        return None;
    }
    candidates
        .map(|candidate| (jaro_of(&typed, candidate), candidate))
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

    /// A typed name the ratio times a candidate's length is never similar
    /// enough to it, so the limit loses no tip.
    #[test]
    fn the_ratio_rules_out_a_tip() {
        assert!((1.0 / count(NEVER_SIMILAR_RATIO) + 2.0) / 3.0 < THRESHOLD);
        let candidate = "abc";
        let typed = candidate.repeat(NEVER_SIMILAR_RATIO);
        assert_eq!(most_similar(&typed, [candidate].into_iter()), None);
    }

    /// A name longer than the limit gets no tip, however like a candidate
    /// it starts; one at the limit is still compared.
    #[test]
    fn a_very_long_name_is_not_compared() {
        let at_limit = "a".repeat(LONGEST_NAME_COMPARED);
        assert_eq!(most_similar(&at_limit, [at_limit.as_str()].into_iter()), Some(at_limit.as_str()));
        let longer = "a".repeat(LONGEST_NAME_COMPARED + 1);
        assert_eq!(most_similar(&longer, [longer.as_str()].into_iter()), None);
    }
}
