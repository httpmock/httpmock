use std::fmt::Display;

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use serde_json::Value;

use crate::{
    common::{data::HttpMockRegex, util::HttpMockBytes},
    server::matchers::comparison::{
        distance_for, distance_for_prefix, distance_for_substring, distance_for_suffix, distance_for_usize,
        hostname_equals, regex_string_distance, regex_unmatched_length, string_distance, string_matches_regex,
    },
};

/// Compares an expected value with a value of the request.
///
/// A comparator only says whether two values match. Negating that, for methods like `path_not`, is
/// up to the matcher, which tells the comparator about it where the report depends on it.
pub trait ValueComparator {
    type Mock;
    type Request;

    fn matches(&self, mock_value: &Self::Mock, req_value: &Self::Request) -> bool;

    /// What the comparison is called in a mismatch report.
    fn name(&self, negated: bool) -> &'static str;

    /// How far the request value is from matching or, if `negated`, from not matching.
    fn distance(&self, negated: bool, mock_value: &Self::Mock, req_value: Option<&Self::Request>) -> usize;
}

/// A comparator whose values can be shown in a mismatch report.
pub trait PrintableComparator: ValueComparator<Mock: Display, Request: Display> {}

impl<C: ValueComparator<Mock: Display, Request: Display>> PrintableComparator for C {}

/// How two values are compared.
#[derive(Clone, Copy)]
enum Operation {
    Equals,
    Includes,
    Prefix,
    Suffix,
}

impl Operation {
    const fn name(self, negated: bool) -> &'static str {
        match (self, negated) {
            (Self::Equals, false) => "equals",
            (Self::Equals, true) => "not equal to",
            (Self::Includes, false) => "includes",
            (Self::Includes, true) => "excludes",
            (Self::Prefix, false) => "has prefix",
            (Self::Prefix, true) => "prefix not",
            (Self::Suffix, false) => "has suffix",
            (Self::Suffix, true) => "suffix not",
        }
    }
}

pub struct StringComparator {
    operation: Operation,
    case_sensitive: bool,
}

impl StringComparator {
    const fn new(operation: Operation) -> Self {
        Self {
            operation,
            case_sensitive: true,
        }
    }

    pub const fn equals() -> Self {
        Self::new(Operation::Equals)
    }

    pub const fn includes() -> Self {
        Self::new(Operation::Includes)
    }

    pub const fn prefix() -> Self {
        Self::new(Operation::Prefix)
    }

    pub const fn suffix() -> Self {
        Self::new(Operation::Suffix)
    }

    pub const fn ignore_case(self) -> Self {
        Self {
            case_sensitive: false,
            ..self
        }
    }
}

impl ValueComparator for StringComparator {
    type Mock = String;
    type Request = String;

    fn matches(&self, mock_value: &String, req_value: &String) -> bool {
        let compare = |mock_value: &str, req_value: &str| match self.operation {
            Operation::Equals => req_value == mock_value,
            Operation::Includes => req_value.contains(mock_value),
            Operation::Prefix => req_value.starts_with(mock_value),
            Operation::Suffix => req_value.ends_with(mock_value),
        };

        if self.case_sensitive {
            compare(mock_value, req_value)
        } else {
            compare(&mock_value.to_lowercase(), &req_value.to_lowercase())
        }
    }

    fn name(&self, negated: bool) -> &'static str {
        self.operation.name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &String, req_value: Option<&String>) -> usize {
        let distance = match self.operation {
            Operation::Equals => string_distance,
            Operation::Includes => distance_for_substring,
            Operation::Prefix => distance_for_prefix,
            Operation::Suffix => distance_for_suffix,
        };
        distance(
            self.case_sensitive,
            negated,
            mock_value,
            req_value.map_or("", String::as_str),
        )
    }
}

pub struct BytesComparator {
    operation: Operation,
}

impl BytesComparator {
    pub const fn equals() -> Self {
        Self {
            operation: Operation::Equals,
        }
    }

    pub const fn includes() -> Self {
        Self {
            operation: Operation::Includes,
        }
    }

    pub const fn prefix() -> Self {
        Self {
            operation: Operation::Prefix,
        }
    }

    pub const fn suffix() -> Self {
        Self {
            operation: Operation::Suffix,
        }
    }
}

impl ValueComparator for BytesComparator {
    type Mock = HttpMockBytes;
    type Request = HttpMockBytes;

    fn matches(&self, mock_value: &HttpMockBytes, req_value: &HttpMockBytes) -> bool {
        let mock_value: &[u8] = mock_value.as_ref();
        let req_value: &[u8] = req_value.as_ref();

        match self.operation {
            Operation::Equals => req_value == mock_value,
            // `windows` panics for an empty value, which is part of every body.
            Operation::Includes => {
                mock_value.is_empty() || req_value.windows(mock_value.len()).any(|window| window == mock_value)
            }
            Operation::Prefix => req_value.starts_with(mock_value),
            Operation::Suffix => req_value.ends_with(mock_value),
        }
    }

    fn name(&self, negated: bool) -> &'static str {
        self.operation.name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &HttpMockBytes, req_value: Option<&HttpMockBytes>) -> usize {
        let mock_value: &[u8] = mock_value.as_ref();
        let req_value: &[u8] = req_value.map_or(&[], AsRef::as_ref);

        match self.operation {
            Operation::Equals | Operation::Includes => distance_for(mock_value, req_value),
            Operation::Prefix => bytes_affix_distance(negated, false, mock_value, req_value),
            Operation::Suffix => bytes_affix_distance(negated, true, mock_value, req_value),
        }
    }
}

/// Shared implementation of the byte prefix/suffix distance.
///
/// The mock slice is compared against a mock-length window of the request
/// slice: the leading window for prefixes (`from_end = false`) and the
/// trailing window for suffixes (`from_end = true`).
fn bytes_affix_distance(negated: bool, from_end: bool, mock_slice: &[u8], req_slice: &[u8]) -> usize {
    // If request does not contain any data
    if req_slice.is_empty() {
        return mock_slice.len();
    }

    // Compare only up to the length of the mock_slice
    let compared_window = std::cmp::min(mock_slice.len(), req_slice.len());
    let req_window = if from_end {
        &req_slice[req_slice.len() - compared_window..]
    } else {
        &req_slice[..compared_window]
    };
    // Unit-weight Levenshtein distance counts the number of differing bytes,
    // which is what we need to derive the negated distance below.
    let distance = distance_for(&mock_slice[..compared_window], req_window);

    // if negated, we want to find out how many bytes differ
    if negated { compared_window - distance } else { distance }
}

pub struct JsonEqualsComparator;

impl ValueComparator for JsonEqualsComparator {
    type Mock = Value;
    type Request = Value;

    fn matches(&self, mock_value: &Value, req_value: &Value) -> bool {
        assert_json_matches_no_panic(req_value, mock_value, Config::new(CompareMode::Strict)).is_ok()
    }

    fn name(&self, negated: bool) -> &'static str {
        Operation::Equals.name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &Value, req_value: Option<&Value>) -> usize {
        json_distance(negated, mock_value, req_value)
    }
}

pub struct JsonIncludesComparator;

impl ValueComparator for JsonIncludesComparator {
    type Mock = Value;
    type Request = Value;

    fn matches(&self, mock_value: &Value, req_value: &Value) -> bool {
        assert_json_matches_no_panic(req_value, mock_value, Config::new(CompareMode::Inclusive)).is_ok()
    }

    fn name(&self, negated: bool) -> &'static str {
        Operation::Includes.name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &Value, req_value: Option<&Value>) -> usize {
        json_distance(negated, mock_value, req_value)
    }
}

fn json_distance(negated: bool, mock_value: &Value, req_value: Option<&Value>) -> usize {
    let mock_value = mock_value.to_string();
    let req_value = req_value.map_or(String::new(), Value::to_string);
    string_distance(true, negated, &mock_value, &req_value)
}

pub struct HostEqualsComparator;

impl ValueComparator for HostEqualsComparator {
    type Mock = String;
    type Request = String;

    fn matches(&self, mock_value: &String, req_value: &String) -> bool {
        hostname_equals(mock_value, req_value)
    }

    fn name(&self, negated: bool) -> &'static str {
        Operation::Equals.name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &String, req_value: Option<&String>) -> usize {
        string_distance(false, negated, mock_value, req_value.map_or("", String::as_str))
    }
}

pub struct U16EqualsComparator;

impl ValueComparator for U16EqualsComparator {
    type Mock = u16;
    type Request = u16;

    fn matches(&self, mock_value: &u16, req_value: &u16) -> bool {
        mock_value == req_value
    }

    fn name(&self, negated: bool) -> &'static str {
        Operation::Equals.name(negated)
    }

    fn distance(&self, _negated: bool, mock_value: &u16, req_value: Option<&u16>) -> usize {
        distance_for_usize(Some(mock_value), req_value)
    }
}

pub struct StringMatchesComparator {
    case_sensitive: bool,
}

impl StringMatchesComparator {
    pub const fn new() -> Self {
        Self { case_sensitive: true }
    }

    pub const fn ignore_case(self) -> Self {
        Self { case_sensitive: false }
    }
}

impl ValueComparator for StringMatchesComparator {
    type Mock = HttpMockRegex;
    type Request = String;

    fn matches(&self, mock_value: &HttpMockRegex, req_value: &String) -> bool {
        string_matches_regex(self.case_sensitive, mock_value, req_value)
    }

    fn name(&self, negated: bool) -> &'static str {
        regex_name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &HttpMockRegex, req_value: Option<&String>) -> usize {
        regex_string_distance(self.case_sensitive, negated, mock_value, req_value.map(String::as_str))
    }
}

pub struct BytesMatchesComparator;

impl ValueComparator for BytesMatchesComparator {
    type Mock = HttpMockRegex;
    type Request = HttpMockBytes;

    fn matches(&self, mock_value: &HttpMockRegex, req_value: &HttpMockBytes) -> bool {
        mock_value.0.is_match(&req_value.to_maybe_lossy_str())
    }

    fn name(&self, negated: bool) -> &'static str {
        regex_name(negated)
    }

    fn distance(&self, negated: bool, mock_value: &HttpMockRegex, req_value: Option<&HttpMockBytes>) -> usize {
        let req_value = req_value.map(HttpMockBytes::to_maybe_lossy_str).unwrap_or_default();
        let unmatched_len = regex_unmatched_length(&req_value, mock_value);

        if negated {
            req_value.len() - unmatched_len
        } else {
            unmatched_len
        }
    }
}

const fn regex_name(negated: bool) -> &'static str {
    if negated {
        "does not match regex"
    } else {
        "matches regex"
    }
}

#[cfg(test)]
mod test {
    use regex::Regex;
    use serde_json::json;

    use crate::{
        common::{data::HttpMockRegex, util::HttpMockBytes},
        server::matchers::comparators::{
            BytesComparator, JsonEqualsComparator, JsonIncludesComparator, StringComparator, StringMatchesComparator,
            ValueComparator,
        },
    };

    fn run_test<C: ValueComparator>(
        comparator: &C,
        v1: &C::Mock,
        v2: &C::Request,
        expected_match: bool,
        expected_distance: usize,
        expected_name: &str,
    ) {
        // Act
        let match_result = comparator.matches(v1, v2);
        let distance_result = comparator.distance(false, v1, Some(v2));
        let name_result = comparator.name(false);

        // Assert
        assert_eq!(match_result, expected_match);
        assert_eq!(distance_result, expected_distance);
        assert_eq!(name_result, expected_name);
    }

    #[test]
    fn json_equals_match() {
        run_test(
            &JsonEqualsComparator,
            &json!({"name" : "Peter", "surname" : "Griffin"}),
            &json!({"name" : "Peter", "surname" : "Griffin"}),
            true,
            0,
            "equals",
        );
    }

    #[test]
    fn json_equals_no_match() {
        run_test(
            &JsonEqualsComparator,
            &json!({"name" : "Peter", "surname" : "Griffin"}),
            &json!({"name" : "Walter", "surname" : "White"}),
            false,
            9,
            "equals",
        );
    }

    #[test]
    fn json_includes_match() {
        run_test(
            &JsonIncludesComparator,
            &json!({ "other" : { "human" : { "surname" : "Griffin" }}}),
            &json!({ "name" : "Peter", "other" : { "human" : { "surname" : "Griffin" }}}),
            true,
            15, // compute distance even if values match!
            "includes",
        );
    }

    #[test]
    fn json_includes_no_match() {
        run_test(
            &JsonIncludesComparator,
            &json!({ "surname" : "Griffin" }),
            &json!({ "name" : "Peter", "other" : { "human" : { "surname" : "Griffin" }}}),
            false,
            35, // compute distance even if values match!
            "includes",
        );
    }

    #[test]
    fn string_equals_match() {
        run_test(
            &StringComparator::equals(),
            &"test string".to_string(),
            &"test string".to_string(),
            true,
            0, // compute distance even if values match!
            "equals",
        );
    }

    #[test]
    fn string_equals_no_match() {
        run_test(
            &StringComparator::equals(),
            &"test string".to_string(),
            &"not a test string".to_string(),
            false,
            6, // compute distance even if values match!
            "equals",
        );
    }

    #[test]
    fn string_equals_case_insensitive_match() {
        run_test(
            &StringComparator::equals().ignore_case(),
            &"TEST string".to_string(),
            &"test STRING".to_string(),
            true,
            0,
            "equals",
        );
    }

    #[test]
    fn string_includes_match() {
        run_test(
            &StringComparator::includes(),
            &"st st".to_string(),
            &"test string".to_string(),
            true,
            6, // compute distance even if values match!
            "includes",
        );
    }

    #[test]
    fn string_includes_no_match() {
        run_test(
            &StringComparator::includes(),
            &"xxx".to_string(),
            &"yyy".to_string(),
            false,
            3, // compute distance even if values match!
            "includes",
        );
    }

    #[test]
    fn string_includes_case_insensitive_match() {
        run_test(
            &StringComparator::includes().ignore_case(),
            &"ST st".to_string(),
            &"test STRING".to_string(),
            true,
            6,
            "includes",
        );
    }

    #[test]
    fn regex_match() {
        run_test(
            &StringMatchesComparator::new(),
            &HttpMockRegex(Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap()),
            &"2014-01-01".to_string(),
            true,
            0, // compute distance even if values match!
            "matches regex",
        );
    }

    #[test]
    fn regex_no_match() {
        run_test(
            &StringMatchesComparator::new(),
            &HttpMockRegex(Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap()),
            &"xxx".to_string(),
            false,
            3,
            "matches regex",
        );
    }

    /// The expected value, the request value, and whether the request value equals, includes,
    /// starts with and ends with the expected one.
    const COMPARISONS: &[(&str, &str, [bool; 4])] = &[
        ("hello", "hello", [true, true, true, true]),
        ("hello", "hello world", [false, true, true, false]),
        ("world", "hello world", [false, true, false, true]),
        ("lo wo", "hello world", [false, true, false, false]),
        ("World", "hello world", [false, false, false, false]),
        ("hello world", "hello", [false, false, false, false]),
        ("hello world", "world", [false, false, false, false]),
        ("   b\n c", "a   b\n c  \ncd ef", [false, true, false, false]),
        ("", "hello", [false, true, true, true]),
        ("hello", "", [false, false, false, false]),
        ("", "", [true, true, true, true]),
    ];

    #[test]
    fn strings_and_bytes_compare_the_same() {
        let strings = [
            StringComparator::equals(),
            StringComparator::includes(),
            StringComparator::prefix(),
            StringComparator::suffix(),
        ];
        let bytes = [
            BytesComparator::equals(),
            BytesComparator::includes(),
            BytesComparator::prefix(),
            BytesComparator::suffix(),
        ];

        for (mock, req, expected) in COMPARISONS {
            let actual = strings.each_ref().map(|c| c.matches(&(*mock).into(), &(*req).into()));
            assert_eq!(actual, *expected, "strings {mock:?} and {req:?}");

            let actual = bytes
                .each_ref()
                .map(|c| c.matches(&HttpMockBytes::from(*mock), &HttpMockBytes::from(*req)));
            assert_eq!(actual, *expected, "bytes {mock:?} and {req:?}");
        }
    }

    #[test]
    fn strings_can_ignore_case() {
        let matches = |comparator: StringComparator, mock: &str| {
            comparator.ignore_case().matches(&mock.into(), &"Hello World".into())
        };

        assert!(matches(StringComparator::equals(), "HELLO world"));
        assert!(matches(StringComparator::includes(), "LO wo"));
        assert!(matches(StringComparator::prefix(), "hELLO"));
        assert!(matches(StringComparator::suffix(), "wORLD"));
        assert!(!matches(StringComparator::suffix(), "hELLO"));
    }
}
