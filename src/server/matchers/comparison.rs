use regex::RegexBuilder;

use crate::common::data::HttpMockRegex;

pub fn distance_for_prefix(case_sensitive: bool, negated: bool, mock_value: &str, req_value: &str) -> usize {
    if mock_value.is_empty() {
        return 0;
    }

    let req_window = leading_window(req_value, mock_value.len());
    distance_for_substring(case_sensitive, negated, mock_value, req_window)
}

#[cfg(test)]
mod distance_for_prefix_tests {
    use super::*;

    #[test]
    fn test_distance_for_prefix_case_sensitive() {
        let mock_value_str = "hello".to_string();
        let req_value_str = "hello world".to_string();
        assert_eq!(distance_for_prefix(true, false, &mock_value_str, &req_value_str), 0);
    }

    #[test]
    fn test_distance_for_prefix_case_insensitive() {
        let mock_value_str = "Hello".to_string();
        let req_value_str = "hello world".to_string();
        assert_eq!(distance_for_prefix(false, false, &mock_value_str, &req_value_str), 0);
    }

    #[test]
    fn test_distance_for_prefix_negated() {
        let mock_value_str = "hello".to_string();
        let req_value_str = "hello world".to_string();
        assert_eq!(distance_for_prefix(true, true, &mock_value_str, &req_value_str), 5);
    }

    #[test]
    fn test_distance_for_prefix_no_match() {
        let mock_value_str = "world".to_string();
        let req_value_str = "hello world".to_string();
        assert!(distance_for_prefix(true, false, &mock_value_str, &req_value_str) > 0);
    }

    #[test]
    fn test_distance_for_prefix_partial_match() {
        let mock_value_str = "hell".to_string();
        let req_value_str = "hello world".to_string();
        assert_eq!(distance_for_prefix(true, false, &mock_value_str, &req_value_str), 0);
    }

    #[test]
    fn test_distance_for_prefix_window_splits_multibyte_char() {
        // A 1-byte expectation used to slice into the middle of the 2-byte 'é' and panic.
        let mock_value_str = "a".to_string();
        let req_value_str = "é".to_string();
        assert!(distance_for_prefix(true, false, &mock_value_str, &req_value_str) > 0);
    }

    #[test]
    fn test_distance_for_prefix_multibyte_request_longer_than_mock() {
        let mock_value_str = "ab".to_string();
        let req_value_str = "aé".to_string();
        assert!(distance_for_prefix(true, false, &mock_value_str, &req_value_str) > 0);
    }

    #[test]
    fn test_distance_for_prefix_empty_mock_value() {
        let mock_value_str = "".to_string();
        let req_value_str = "hello world".to_string();
        assert_eq!(distance_for_prefix(true, false, &mock_value_str, &req_value_str), 0);
    }

    #[test]
    fn test_distance_for_prefix_empty_req_value() {
        let mock_value_str = "hello".to_string();
        let req_value_str = "".to_string();
        assert_eq!(distance_for_prefix(true, false, &mock_value_str, &req_value_str), 5);
    }

    #[test]
    fn test_distance_for_prefix_both_empty() {
        let mock_value_str = "".to_string();
        let req_value_str = "".to_string();
        assert_eq!(distance_for_prefix(true, false, &mock_value_str, &req_value_str), 0);
    }
}

/// Calculates the distance between the suffix of a given string (`req_value`) and the expected suffix (`mock_value`).
///
/// # Arguments
///
/// * `case_sensitive` - A boolean indicating if the comparison should be case-sensitive.
/// * `negated` - A boolean indicating if the result should be negated.
/// * `mock_value` - The expected suffix.
/// * `req_value` - The string to be checked.
///
/// # Returns
///
/// A usize representing the distance between the suffix of `req_value` and `mock_value`.
/// If `negated` is true, the result will be the length of `mock_value` minus the calculated distance.
pub fn distance_for_suffix(case_sensitive: bool, negated: bool, mock_value: &str, req_value: &str) -> usize {
    // The suffix distance is currently computed identically to the prefix
    // distance (both compare against the leading window of `req_value`).
    // Delegating keeps the behavior byte-for-byte identical.
    distance_for_prefix(case_sensitive, negated, mock_value, req_value)
}

#[cfg(test)]
mod distance_for_suffix_tests {
    use super::*;

    #[test]
    fn test_distance_for_suffix_window_splits_multibyte_char() {
        // A 1-byte expectation used to slice into the middle of the 2-byte 'é' and panic.
        let mock_value_str = "a".to_string();
        let req_value_str = "é".to_string();
        assert!(distance_for_suffix(true, false, &mock_value_str, &req_value_str) > 0);
    }

    #[test]
    fn test_distance_for_suffix_ascii_unchanged() {
        let mock_value_str = "hello".to_string();
        let req_value_str = "hello world".to_string();
        assert_eq!(distance_for_suffix(true, false, &mock_value_str, &req_value_str), 0);
    }
}

pub fn distance_for_substring(case_sensitive: bool, negated: bool, mock_value: &str, req_value: &str) -> usize {
    let lcs_length = longest_common_substring(case_sensitive, mock_value, req_value);

    if negated {
        lcs_length
    } else {
        std::cmp::max(mock_value.len(), req_value.len()) - lcs_length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_distance_for_substring_case_sensitive_match() {
        let mock_value = "Hello";
        let req_value = "Hello World";
        assert_eq!(distance_for_substring(true, false, mock_value, req_value), 6);
    }

    #[test]
    fn test_distance_for_substring_case_sensitive_no_match() {
        let mock_value = "Hello";
        let req_value = "World";
        assert_eq!(distance_for_substring(true, false, mock_value, req_value), 4);
    }

    #[test]
    fn test_distance_for_substring_case_insensitive_match() {
        let mock_value = "hello";
        let req_value = "Hello World";
        assert_eq!(distance_for_substring(false, false, mock_value, req_value), 6);
    }

    #[test]
    fn test_distance_for_substring_case_insensitive_no_match() {
        let mock_value = "hello";
        let req_value = "WORLD";
        assert_eq!(distance_for_substring(false, false, mock_value, req_value), 4);
    }

    #[test]
    fn test_distance_for_substring_negated_match() {
        let mock_value = "Hello";
        let req_value = "Hello World";
        assert_eq!(distance_for_substring(true, true, mock_value, req_value), 5);
    }

    #[test]
    fn test_distance_for_substring_negated_no_match() {
        let mock_value = "Hello";
        let req_value = "World";
        assert_eq!(distance_for_substring(true, true, mock_value, req_value), 1);
    }

    #[test]
    fn test_distance_for_substring_empty_mock_value() {
        let mock_value = "";
        let req_value = "Hello";
        assert_eq!(distance_for_substring(true, false, mock_value, req_value), 5);
    }

    #[test]
    fn test_distance_for_substring_empty_req_value() {
        let mock_value = "Hello";
        let req_value = "";
        assert_eq!(distance_for_substring(true, false, mock_value, req_value), 5);
    }

    #[test]
    fn test_distance_for_substring_both_empty() {
        let mock_value = "";
        let req_value = "";
        assert_eq!(distance_for_substring(true, false, mock_value, req_value), 0);
    }
}

pub fn longest_common_substring(case_sensitive: bool, s1: &str, s2: &str) -> usize {
    let (long_s, short_s) = if s1.len() < s2.len() { (s2, s1) } else { (s1, s2) };

    let mut previous = vec![0; short_s.chars().count() + 1];
    let mut current = vec![0; short_s.chars().count() + 1];
    let mut longest = 0;

    for long_char in long_s.chars() {
        for (j, short_char) in short_s.chars().enumerate() {
            let long_char = if case_sensitive {
                long_char
            } else {
                long_char.to_lowercase().next().unwrap()
            };

            let short_char = if case_sensitive {
                short_char
            } else {
                short_char.to_lowercase().next().unwrap()
            };

            if long_char == short_char {
                current[j + 1] = previous[j] + 1;
                if current[j + 1] > longest {
                    longest = current[j + 1];
                }
            } else {
                current[j + 1] = 0;
            }
        }
        std::mem::swap(&mut previous, &mut current);
    }
    longest
}

#[cfg(test)]
mod longest_common_substring_tests {
    use super::*;

    #[test]
    fn test_case_sensitive_match() {
        let s1 = "abcdef";
        let s2 = "zabcy";
        assert_eq!(longest_common_substring(true, s1, s2), 3);

        let s1 = "abcdef";
        let s2 = "zabCY";
        assert_eq!(longest_common_substring(true, s1, s2), 2);

        let s1 = "abcDEF";
        let s2 = "zabcy";
        assert_eq!(longest_common_substring(true, s1, s2), 3);
    }

    #[test]
    fn test_case_insensitive_match() {
        let s1 = "abcdef";
        let s2 = "zabcy";
        assert_eq!(longest_common_substring(false, s1, s2), 3);

        let s1 = "abcDEF";
        let s2 = "zabcY";
        assert_eq!(longest_common_substring(false, s1, s2), 3);

        let s1 = "ABCdef";
        let s2 = "ZABcy";
        assert_eq!(longest_common_substring(false, s1, s2), 3);
    }

    #[test]
    fn test_no_common_substring() {
        let s1 = "abc";
        let s2 = "xyz";
        assert_eq!(longest_common_substring(true, s1, s2), 0);
        assert_eq!(longest_common_substring(false, s1, s2), 0);
    }

    #[test]
    fn test_empty_strings() {
        let s1 = "";
        let s2 = "abcdef";
        assert_eq!(longest_common_substring(true, s1, s2), 0);
        assert_eq!(longest_common_substring(false, s1, s2), 0);

        let s1 = "abcdef";
        let s2 = "";
        assert_eq!(longest_common_substring(true, s1, s2), 0);
        assert_eq!(longest_common_substring(false, s1, s2), 0);

        let s1 = "";
        let s2 = "";
        assert_eq!(longest_common_substring(true, s1, s2), 0);
        assert_eq!(longest_common_substring(false, s1, s2), 0);
    }

    #[test]
    fn test_full_string_match() {
        let s1 = "abcdef";
        let s2 = "abcdef";
        assert_eq!(longest_common_substring(true, s1, s2), 6);
        assert_eq!(longest_common_substring(false, s1, s2), 6);
    }

    #[test]
    fn test_utf8_support() {
        let s1 = "你好世界";
        let s2 = "世界你好";
        assert_eq!(longest_common_substring(true, s1, s2), 2);

        let s1 = "你好世界";
        let s2 = "世界HELLO";
        assert_eq!(longest_common_substring(false, s1, s2), 2);
    }
}

pub fn hostname_equals(mock_value: &str, req_value: &str) -> bool {
    let is_localhost = |host: &str| host.eq_ignore_ascii_case("localhost") || host.eq_ignore_ascii_case("127.0.0.1");

    (is_localhost(mock_value) && is_localhost(req_value)) || mock_value.to_lowercase() == req_value.to_lowercase()
}

#[cfg(test)]
mod hostname_equals_tests {
    use super::*;

    #[test]
    fn test_hostname_is_not_equal() {
        let mock_value_str = "github.com".to_string();
        let req_value_str = "not_github.com".to_string();

        assert!(!hostname_equals(&mock_value_str, &req_value_str));
    }

    #[test]
    fn test_hostname_is_equal() {
        let mock_value_str = "github.com".to_string();
        let req_value_str = "github.com".to_string();

        assert!(hostname_equals(&mock_value_str, &req_value_str));
    }

    #[test]
    fn test_hostname_localhost_equals() {
        let localhost_str = "localhost".to_string();
        let ip_str = "127.0.0.1".to_string();

        assert!(hostname_equals(&localhost_str, &localhost_str));

        assert!(hostname_equals(&localhost_str, &ip_str));

        assert!(hostname_equals(&ip_str, &localhost_str));

        assert!(hostname_equals(&ip_str, &ip_str));
    }

    #[test]
    fn test_hostname_is_not_equal_to_localhost() {
        let github_str = "github.com".to_string();
        let localhost_str = "localhost".to_string();

        assert!(!hostname_equals(&github_str, &localhost_str));

        assert!(!hostname_equals(&localhost_str, &github_str));
    }
}

/// Computes the distance between two strings (`mock_value` and `req_value`),
/// with optional case sensitivity and negation.
///
/// # Arguments
///
/// * `case_sensitive` - A boolean indicating if the comparison should be case-sensitive.
/// * `negated` - A boolean indicating if the result should be negated.
/// * `mock_value` - The first string to compare.
/// * `req_value` - The second string to compare.
///
/// # Returns
///
/// A `usize` representing the distance between `mock_value` and `req_value`,
/// taking into account case sensitivity and negation.
pub fn string_distance(case_sensitive: bool, negated: bool, mock_value: &str, req_value: &str) -> usize {
    let (mock_slice, req_slice) = if case_sensitive {
        (mock_value.to_string(), req_value.to_string())
    } else {
        (mock_value.to_lowercase(), req_value.to_lowercase())
    };

    let distance = distance_for(mock_slice.as_bytes(), req_slice.as_bytes());

    if negated {
        std::cmp::max(mock_slice.len(), req_slice.len()) - distance
    } else {
        distance
    }
}

#[cfg(test)]
mod string_distance_tests {
    use super::*;

    #[test]
    fn test_string_distance_case_sensitive() {
        let mock_value_str = "Hello".to_string();
        let req_value_str = "Hello".to_string();
        assert_eq!(string_distance(true, false, &mock_value_str, &req_value_str), 0);

        let mock_value_str = "Hello".to_string();
        let req_value_str = "hello".to_string();
        assert_eq!(string_distance(true, false, &mock_value_str, &req_value_str), 1);
    }

    #[test]
    fn test_string_distance_case_insensitive() {
        let mock_value_str = "Hello".to_string();
        let req_value_str = "hello".to_string();
        assert_eq!(string_distance(false, false, &mock_value_str, &req_value_str), 0);

        let mock_value_str = "HELLO".to_string();
        let req_value_str = "hello".to_string();
        assert_eq!(string_distance(false, false, &mock_value_str, &req_value_str), 0);
    }

    #[test]
    fn test_string_distance_negated() {
        let mock_value_str = "Hello".to_string();
        let req_value_str = "Hello".to_string();
        assert_eq!(string_distance(true, true, &mock_value_str, &req_value_str), 5);

        let mock_value_str = "Hello".to_string();
        let req_value_str = "hello".to_string();
        assert_eq!(string_distance(true, true, &mock_value_str, &req_value_str), 4);
    }

    #[test]
    fn test_string_distance_no_match() {
        let mock_value_str = "Hello".to_string();
        let req_value_str = "World".to_string();
        assert_eq!(string_distance(true, false, &mock_value_str, &req_value_str), 4);
    }

    #[test]
    fn test_string_distance_empty_mock_value() {
        let mock_value_str = "".to_string();
        let req_value_str = "hello".to_string();
        assert_eq!(string_distance(true, false, &mock_value_str, &req_value_str), 5);
    }

    #[test]
    fn test_string_distance_empty_req_value() {
        let mock_value_str = "hello".to_string();
        let req_value_str = "".to_string();
        assert_eq!(string_distance(true, false, &mock_value_str, &req_value_str), 5);
    }

    #[test]
    fn test_string_distance_both_empty() {
        let mock_value_str = "".to_string();
        let req_value_str = "".to_string();
        assert_eq!(string_distance(true, false, &mock_value_str, &req_value_str), 0);
    }
}

// *************************************************************************************************
// Helper functions
// *************************************************************************************************
/// Returns the leading window of `text`, at most `max_bytes` long.
///
/// The window is trimmed back to the nearest `char` boundary so that a
/// multi-byte character is never split. Slicing on the raw byte offset would
/// panic whenever `max_bytes` landed inside a character. For ASCII input every
/// offset is a boundary, so the window is exactly `max_bytes` long as before.
#[expect(clippy::string_slice, reason = "`end` is moved back to a char boundary first")]
fn leading_window(text: &str, max_bytes: usize) -> &str {
    if max_bytes >= text.len() {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Computes the unit-weight Levenshtein (edit) distance between two slices.
///
/// Insertions, deletions, and substitutions each cost 1. The comparison is
/// performed element-wise, so callers control the granularity (e.g. bytes or
/// chars) by choosing the slice element type.
pub fn distance_for<T>(expected: &[T], actual: &[T]) -> usize
where
    T: PartialEq + Sized,
{
    // Trim the common prefix and suffix first: distances are often computed between
    // large, mostly identical values (e.g. request bodies), where trimming reduces the
    // quadratic algorithm below to the small differing middle part. Trimming does not
    // change the result, because an optimal edit sequence never touches equal
    // leading/trailing parts.
    let prefix_len = expected.iter().zip(actual).take_while(|(e, a)| e == a).count();
    let (expected, actual) = (&expected[prefix_len..], &actual[prefix_len..]);

    let suffix_len = expected
        .iter()
        .rev()
        .zip(actual.iter().rev())
        .take_while(|(e, a)| e == a)
        .count();
    let (a, b) = (
        &expected[..expected.len() - suffix_len],
        &actual[..actual.len() - suffix_len],
    );

    // The distance is symmetric, so let `b` be the shorter sequence to bound the DP row
    // allocation below by the shorter operand (e.g. a small expected value compared
    // against a large request body).
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };

    // The classic single-row dynamic programming algorithm. row[j] holds the distance
    // between the first `i` elements of `a` (0 before the outer loop's first iteration)
    // and the first `j` elements of `b`.
    let mut row: Vec<usize> = (0..=b.len()).collect();

    for (i, a_elem) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;

        for (j, b_elem) in b.iter().enumerate() {
            let substitution = diagonal + usize::from(a_elem != b_elem);
            let insertion = row[j] + 1;
            let deletion = row[j + 1] + 1;

            diagonal = row[j + 1];
            row[j + 1] = substitution.min(insertion).min(deletion);
        }
    }

    row[b.len()]
}

pub fn regex_unmatched_length(text: &str, re: &HttpMockRegex) -> usize {
    let mut last_end = 0;
    let mut total_unmatched_length = 0;

    // Iterate through all matches and sum the lengths of unmatched parts
    for mat in re.0.find_iter(text) {
        if last_end != mat.start() {
            total_unmatched_length += mat.start() - last_end;
        }
        last_end = mat.end();
    }

    // Add any characters after the last match to the total
    if last_end < text.len() {
        total_unmatched_length += text.len() - last_end;
    }

    total_unmatched_length
}

/// Calculates the "distance" between two optional numeric values.
///
/// The distance is defined as the absolute difference between the two values
/// if both are present. If one is present and the other is not, the distance
/// is the present value, unless it is zero, in which case the distance is 1.
/// If both values are `None`, the distance is 0.
///
/// # Arguments
///
/// * `mock_value` - An optional reference to a u16 that may or may not be present.
/// * `req_value` - An optional reference to a u16 that may or may not be present.
///
/// # Returns
///
/// Returns a usize representing the distance as defined above.
///
pub fn distance_for_usize<T>(expected: Option<&T>, actual: Option<&T>) -> usize
where
    T: TryInto<usize> + Copy,
{
    let mock_size = expected.map_or(0, |&v| v.try_into().unwrap_or(0));
    let req_size = actual.map_or(0, |&v| v.try_into().unwrap_or(0));

    match (expected, actual) {
        (Some(_), Some(_)) => mock_size.abs_diff(req_size),
        (Some(_), None) | (None, Some(_)) => {
            if mock_size == 0 {
                1
            } else {
                mock_size
            }
        }
        (None, None) => 0,
        // Redundant pattern, logically unnecessary but included for completeness
    }
}

#[cfg(test)]
mod distance_for_usize_test {
    use crate::server::matchers::comparison::distance_for_usize;

    #[test]
    fn tree_map_fully_contains_other() {
        assert_eq!(distance_for_usize::<usize>(Some(&4), None), 4);
        assert_eq!(distance_for_usize::<usize>(Some(&0), None), 1);
        assert_eq!(distance_for_usize::<usize>(Some(&5), Some(&3)), 2);
        assert_eq!(distance_for_usize::<usize>(None, None), 0);
    }
}

pub fn string_matches_regex(case_sensitive: bool, mock_value: &HttpMockRegex, req_value: &str) -> bool {
    if case_sensitive {
        mock_value.0.is_match(req_value)
    } else {
        // Lowercasing the pattern would change escapes like `\D` into `\d`. The pattern
        // compiled already, so this only fails past the size limit, and then doesn't match.
        RegexBuilder::new(mock_value.0.as_str())
            .case_insensitive(true)
            .build()
            .is_ok_and(|regex| regex.is_match(req_value))
    }
}

#[cfg(test)]
mod string_matches_regex_tests {
    use super::*;
    use regex::Regex;

    #[test]
    fn test_string_matches_regex() {
        let pattern = HttpMockRegex(Regex::new(r"^Hello.*").unwrap());

        let req_value = "Hello, world!".to_string();
        assert!(string_matches_regex(true, &pattern, &req_value));

        let req_value = "Goodbye, world!".to_string();
        assert!(!string_matches_regex(true, &pattern, &req_value));
    }

    #[test]
    fn case_insensitive_regex_keeps_its_character_classes() {
        let pattern = HttpMockRegex(Regex::new(r"^x-\D+$").unwrap());

        let req_value = "X-Abc".to_string();
        assert!(string_matches_regex(false, &pattern, &req_value));

        let req_value = "x-123".to_string();
        assert!(!string_matches_regex(false, &pattern, &req_value));
    }

    #[test]
    fn test_string_matches_regex_empty_pattern() {
        let pattern = HttpMockRegex(Regex::new(r"").unwrap());

        let req_value = "Anything".to_string();
        assert!(string_matches_regex(true, &pattern, &req_value));
    }

    #[test]
    fn test_string_matches_regex_empty_request_value() {
        let pattern = HttpMockRegex(Regex::new(r"^Hello.*").unwrap());

        let req_value = "".to_string();
        assert!(!string_matches_regex(true, &pattern, &req_value));
    }

    #[test]
    fn test_string_matches_regex_empty_pattern_and_request_value() {
        let pattern = HttpMockRegex(Regex::new(r"").unwrap());

        let req_value = "".to_string();
        assert!(string_matches_regex(true, &pattern, &req_value));
    }

    #[test]
    fn test_string_matches_regex_pattern_with_special_chars() {
        let pattern = HttpMockRegex(Regex::new(r"^\d{3}-\d{2}-\d{4}$").unwrap());

        let req_value = "123-45-6789".to_string();
        assert!(string_matches_regex(true, &pattern, &req_value));

        let req_value = "123-45-678".to_string();
        assert!(!string_matches_regex(true, &pattern, &req_value));
    }

    #[test]
    fn test_string_matches_regex_case_insensitive() {
        let pattern = HttpMockRegex(Regex::new(r"(?i)^hello.*").unwrap());

        let req_value = "Hello, world!".to_string();
        assert!(string_matches_regex(false, &pattern, &req_value));

        let req_value = "hello, world!".to_string();
        assert!(string_matches_regex(false, &pattern, &req_value));

        let req_value = "HELLO, WORLD!".to_string();
        assert!(string_matches_regex(false, &pattern, &req_value));
    }
}
/// Computes the distance between a given string and a regex pattern based on whether the match is negated or not.
///
/// # Arguments
/// * `negated` - A boolean indicating whether the match should be negated.
/// * `mock_value` - The regex to match against.
/// * `req_value` - The string to be matched, if the request has one.
///
/// # Returns
/// * `usize` - The computed distance. In the negated case, it returns the number of characters that did match the regex.
///   In the non-negated case, it returns the number of characters that did not match the regex.
pub fn regex_string_distance(
    case_sensitive: bool,
    negated: bool,
    mock_value: &HttpMockRegex,
    req_value: Option<&str>,
) -> usize {
    let Some(text) = req_value.filter(|text| !text.is_empty()) else {
        let matches = req_value.is_some_and(|text| string_matches_regex(case_sensitive, mock_value, text));
        return if matches == negated {
            mock_value.0.as_str().len()
        } else {
            0
        };
    };

    let unmatched_len = regex_unmatched_length(text, mock_value);

    if negated {
        text.len() - unmatched_len
    } else {
        unmatched_len
    }
}

#[cfg(test)]
mod regex_string_distance_tests {
    use super::*;
    use regex::Regex;

    #[test]
    fn test_non_negated_full_match() {
        let pattern = HttpMockRegex(Regex::new("a+").unwrap());
        let req_value_str = String::from("aaaa");
        let req_value = Some(req_value_str.as_str());
        assert_eq!(regex_string_distance(true, false, &pattern, req_value), 0);
    }

    #[test]
    fn test_negated_full_match() {
        let pattern = HttpMockRegex(Regex::new("a+").unwrap());
        let req_value_str = String::from("aaaa");
        let req_value = Some(req_value_str.as_str());
        assert_eq!(regex_string_distance(true, true, &pattern, req_value), 4);
    }

    #[test]
    fn test_non_negated_partial_match() {
        let pattern = HttpMockRegex(Regex::new("a+").unwrap());
        let req_value_str = String::from("aaabbb");
        let req_value = Some(req_value_str.as_str());
        assert_eq!(regex_string_distance(true, false, &pattern, req_value), 3);
    }

    #[test]
    fn test_negated_partial_match() {
        let pattern = HttpMockRegex(Regex::new("a+").unwrap());
        let req_value_str = String::from("aaaabbb");
        let req_value = Some(req_value_str.as_str());
        assert_eq!(regex_string_distance(true, true, &pattern, req_value), 4);
    }

    #[test]
    fn test_non_negated_no_match() {
        let pattern = HttpMockRegex(Regex::new("c+").unwrap());
        let req_value_str = String::from("aaabbb");
        let req_value = Some(req_value_str.as_str());
        assert_eq!(regex_string_distance(true, false, &pattern, req_value), 6);
    }

    #[test]
    fn test_negated_no_match() {
        let pattern = HttpMockRegex(Regex::new("c+").unwrap());
        let req_value_str = String::from("aaabbb");
        let req_value = Some(req_value_str.as_str());
        assert_eq!(regex_string_distance(true, true, &pattern, req_value), 0);
    }

    #[test]
    fn test_no_req_value() {
        let pattern = HttpMockRegex(Regex::new("a+").unwrap());
        let req_value = None;
        assert_eq!(regex_string_distance(true, false, &pattern, req_value), 2);
    }

    #[test]
    fn test_empty_rv_non_negated_match() {
        let pattern = HttpMockRegex(Regex::new(".*").unwrap());
        let req_value = None;
        assert_eq!(regex_string_distance(true, false, &pattern, req_value), 2);
    }

    #[test]
    fn test_empty_rv_non_negated_no_match() {
        let pattern = HttpMockRegex(Regex::new(".+").unwrap());
        let req_value = None; // This will make rv empty
        assert_eq!(
            regex_string_distance(true, false, &pattern, req_value),
            pattern.0.as_str().len()
        );
    }

    #[test]
    fn test_empty_rv_negated_match() {
        let pattern = HttpMockRegex(Regex::new(".*").unwrap());
        let req_value = None;

        assert_eq!(
            // When request does not have any value, it is never a match. Since we have "negate=true",
            // it is a match. Hence, distance is 0.
            regex_string_distance(true, true, &pattern, req_value),
            0
        );
    }

    #[test]
    fn test_empty_rv_negated_no_match() {
        let pattern = HttpMockRegex(Regex::new(".+").unwrap());
        let req_value = None;
        // Body does not match, but negated = true, so its a match, hence distance is a 0.
        assert_eq!(regex_string_distance(true, true, &pattern, req_value), 0);
    }
}
