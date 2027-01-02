use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

use crate::{
    common::data::{
        Diff, DiffResult, FunctionComparison, HttpMockRequest, KeyValueComparison, KeyValueComparisonAttribute,
        KeyValueComparisonKeyValuePair, Mismatch, RequestPredicate, RequestRequirements, SingleValueComparison,
        Tokenizer,
    },
    server::matchers::{
        Matcher,
        comparators::{PrintableComparator, ValueComparator},
    },
};

// ************************************************************************************************
// SingleValueMatcher
// ************************************************************************************************
pub(crate) type SingleValueExpectation<S> = for<'a> fn(&'a RequestRequirements) -> Vec<&'a S>;

pub(crate) type MultiValueExpectation<EK, EV> = for<'a> fn(&'a RequestRequirements) -> Vec<(&'a EK, Option<&'a EV>)>;
pub(crate) type MultiValueRequest<RK, RV> = fn(&HttpMockRequest) -> Option<Vec<(RK, Option<RV>)>>;

pub(crate) struct SingleValueMatcher<C: ValueComparator> {
    pub entity_name: &'static str,
    pub matcher_method: &'static str,
    pub matching_strategy: MatchingStrategy,
    pub expectation: SingleValueExpectation<C::Mock>,
    pub request_value: fn(&HttpMockRequest) -> Option<C::Request>,
    pub comparator: C,
    pub diff_with: Option<Tokenizer>,
    pub weight: usize,
}

/// Whether the request value is as expected. Without an expected value, any will do.
fn value_matches<C: ValueComparator>(comparator: &C, expected: Option<&C::Mock>, actual: Option<&C::Request>) -> bool {
    expected.is_none_or(|expected| actual.is_some_and(|actual| comparator.matches(expected, actual)))
}

impl<C: ValueComparator> SingleValueMatcher<C> {
    fn negated(&self) -> bool {
        self.matching_strategy == MatchingStrategy::Absence
    }

    fn find_unmatched<'a>(&self, req_value: Option<&C::Request>, mock_values: &[&'a C::Mock]) -> Vec<&'a C::Mock> {
        mock_values
            .iter()
            .copied()
            .filter(|e| value_matches(&self.comparator, Some(e), req_value) == self.negated())
            .collect()
    }
}

impl<C: PrintableComparator> Matcher for SingleValueMatcher<C> {
    fn matches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> bool {
        let mock_value = (self.expectation)(mock);
        if mock_value.is_empty() {
            return true;
        }

        let req_value = (self.request_value)(req);
        self.find_unmatched(req_value.as_ref(), &mock_value).is_empty()
    }

    fn distance(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> usize {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return 0;
        }

        let req_value = (self.request_value)(req);
        self.find_unmatched(req_value.as_ref(), &mock_values)
            .into_iter()
            .map(|s| self.comparator.distance(self.negated(), s, req_value.as_ref()))
            .map(|d| d * self.weight)
            .sum()
    }

    fn mismatches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> Vec<Mismatch> {
        let mock_value = (self.expectation)(mock);
        if mock_value.is_empty() {
            return Vec::new();
        }

        let req_value = (self.request_value)(req);
        self.find_unmatched(req_value.as_ref(), &mock_value)
            .into_iter()
            .map(|mock_value| {
                let mock_value = mock_value.to_string();
                let req_value = req_value.as_ref().map_or(String::new(), |v| v.to_string());
                Mismatch {
                    matcher_method: self.matcher_method.to_string(),
                    comparison: Some(SingleValueComparison {
                        operator: self.comparator.name(self.negated()).to_string(),
                        expected: mock_value.clone(),
                        actual: req_value.clone(),
                    }),
                    key_value_comparison: None,
                    function_comparison: None,
                    entity: self.entity_name.to_string(),
                    diff: self.diff_with.map(|t| diff_str(&mock_value, &req_value, t)),
                    best_match: false,
                    matching_strategy: Some(self.matching_strategy.clone()),
                }
            })
            .collect()
    }
}

/// What a key-value matcher requires of the request for one expected pair.
pub enum KeyValueRule {
    /// A pair with the key and a matching value, like `header` or `header_prefix`.
    Present,
    /// The key, but none of its values matching, like `header_not` or `header_excludes`.
    ValueAbsent,
    /// No pair with the key, like `header_missing`.
    KeyAbsent,
}

impl KeyValueRule {
    fn negates_key(&self) -> bool {
        matches!(self, KeyValueRule::KeyAbsent)
    }

    fn negates_value(&self) -> bool {
        matches!(self, KeyValueRule::ValueAbsent)
    }

    fn matching_strategy(&self) -> MatchingStrategy {
        match self {
            KeyValueRule::Present => MatchingStrategy::Presence,
            KeyValueRule::ValueAbsent | KeyValueRule::KeyAbsent => MatchingStrategy::Absence,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MatchingStrategy {
    Presence,
    Absence,
}

// ************************************************************************************************
// MultiValueMatcher
// ************************************************************************************************
pub(crate) struct MultiValueMatcher<KC: ValueComparator, VC: ValueComparator> {
    pub entity_name: &'static str,
    pub matcher_method: &'static str,
    pub rule: KeyValueRule,
    pub expectation: MultiValueExpectation<KC::Mock, VC::Mock>,
    pub request_value: MultiValueRequest<KC::Request, VC::Request>,
    pub key_comparator: KC,
    pub value_comparator: VC,
    pub weight: usize,
}

impl<KC: PrintableComparator, VC: PrintableComparator> MultiValueMatcher<KC, VC> {
    fn find_unmatched<'a>(
        &self,
        req_values: &[(KC::Request, Option<VC::Request>)],
        mock_values: &'a Vec<(&'a KC::Mock, Option<&'a VC::Mock>)>,
    ) -> Vec<&'a (&'a KC::Mock, Option<&'a VC::Mock>)> {
        mock_values
            .iter()
            .filter(|(ek, ev)| {
                let key_matches = |rk: &KC::Request| self.key_comparator.matches(ek, rk);
                let pair_matches = req_values
                    .iter()
                    .any(|(rk, rv)| key_matches(rk) && value_matches(&self.value_comparator, *ev, rv.as_ref()));

                let is_match = match self.rule {
                    KeyValueRule::Present => pair_matches,
                    KeyValueRule::ValueAbsent => !pair_matches && req_values.iter().any(|(rk, _)| key_matches(rk)),
                    KeyValueRule::KeyAbsent => !pair_matches,
                };

                // We negate here, since we are filtering for "unmatched" expectations -> true = unmatched
                !is_match
            })
            .collect()
    }

    fn find_best_match<'a>(
        &self,
        sk: &KC::Mock,
        sv: Option<&VC::Mock>,
        req_values: &'a [(KC::Request, Option<VC::Request>)],
    ) -> Option<(&'a KC::Request, &'a Option<VC::Request>)> {
        if req_values.is_empty() {
            return None;
        }

        if let Some((fk, fv)) = req_values.iter().find(|(k, _)| k.to_string() == sk.to_string()) {
            return Some((fk, fv));
        }

        req_values
            .iter()
            .map(|(tk, tv)| (tk, tv))
            .min_by_key(|(tk, tv)| self.pair_distance(sk, sv, Some(tk), tv.as_ref()))
    }

    fn pair_distance(
        &self,
        mock_key: &KC::Mock,
        mock_value: Option<&VC::Mock>,
        req_key: Option<&KC::Request>,
        req_value: Option<&VC::Request>,
    ) -> usize {
        let key_distance = self.key_comparator.distance(self.rule.negates_key(), mock_key, req_key);
        let value_distance = mock_value.map_or(0, |mock_value| {
            self.value_comparator
                .distance(self.rule.negates_value(), mock_value, req_value)
        });
        key_distance + value_distance
    }
}

impl<KC: PrintableComparator, VC: PrintableComparator> Matcher for MultiValueMatcher<KC, VC> {
    fn matches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> bool {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return true;
        }

        let req_values = (self.request_value)(req).unwrap_or_default();
        self.find_unmatched(&req_values, &mock_values).is_empty()
    }

    fn distance(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> usize {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return 0;
        }

        let req_values = (self.request_value)(req).unwrap_or_default();
        self.find_unmatched(&req_values, &mock_values)
            .iter()
            .map(|(k, v)| match self.find_best_match(k, *v, &req_values) {
                None => self.pair_distance(k, *v, None, None),
                Some((bmk, bmv)) => self.pair_distance(k, *v, Some(bmk), bmv.as_ref()),
            })
            .map(|d| d * self.weight)
            .sum()
    }

    fn mismatches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> Vec<Mismatch> {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return Vec::new();
        }

        let req_values = (self.request_value)(req).unwrap_or_default();
        self.find_unmatched(&req_values, &mock_values)
            .iter() // Use iter to avoid ownership issues and unnecessary data moving.
            .map(|(k, v)| {
                let best_match = self.find_best_match(k, *v, &req_values);
                Mismatch {
                    entity: self.entity_name.to_string(),
                    matcher_method: self.matcher_method.to_string(),
                    comparison: None,
                    function_comparison: None,
                    key_value_comparison: Some(KeyValueComparison {
                        key: Some(KeyValueComparisonAttribute {
                            operator: self.key_comparator.name(self.rule.negates_key()).to_string(),
                            expected: k.to_string(),
                            actual: best_match.map(|(bmk, _)| bmk.to_string()),
                        }),
                        value: v.map(|v| KeyValueComparisonAttribute {
                            operator: self.value_comparator.name(self.rule.negates_value()).to_string(),
                            expected: v.to_string(),
                            actual: best_match.and_then(|(_, bmv)| bmv.as_ref().map(|bmv| bmv.to_string())),
                        }),
                        expected_count: None,
                        actual_count: None,
                        all: (req_values)
                            .iter()
                            .map(|(key, value)| KeyValueComparisonKeyValuePair {
                                key: key.to_string(),
                                value: value.as_ref().map(|v| v.to_string()),
                            })
                            .collect(),
                    }),
                    matching_strategy: Some(self.rule.matching_strategy()),
                    diff: None,
                    best_match: best_match.is_some(),
                }
            })
            .collect()
    }
}

// ************************************************************************************************
// MultiValueCountMatcher
// ************************************************************************************************
pub(crate) type MultiValueCountExpectation<EK, EV> =
    for<'a> fn(&'a RequestRequirements) -> Vec<ExpectedCount<'a, EK, EV>>;

/// The key and value to count, either of which may be left open, and how many pairs should match.
type ExpectedCount<'a, EK, EV> = (Option<&'a EK>, Option<&'a EV>, usize);

pub(crate) struct MultiValueCountMatcher<KC: ValueComparator, VC: ValueComparator> {
    pub entity_name: &'static str,
    pub matcher_method: &'static str,
    pub expectation: MultiValueCountExpectation<KC::Mock, VC::Mock>,
    pub request_value: MultiValueRequest<KC::Request, VC::Request>,
    pub key_comparator: KC,
    pub value_comparator: VC,
    pub weight: usize,
}

impl<KC: ValueComparator, VC: ValueComparator> MultiValueCountMatcher<KC, VC> {
    fn find_unmatched<'a>(
        &self,
        req_values: &[(KC::Request, Option<VC::Request>)],
        mock_values: &'a [ExpectedCount<'a, KC::Mock, VC::Mock>],
    ) -> Vec<&'a ExpectedCount<'a, KC::Mock, VC::Mock>> {
        let matched_idx = self.find_matched_indices(req_values, mock_values);
        self.filter_unmatched_indices(mock_values, &matched_idx)
    }

    fn find_matched_indices<'a>(
        &self,
        req_values: &[(KC::Request, Option<VC::Request>)],
        mock_values: &'a [ExpectedCount<'a, KC::Mock, VC::Mock>],
    ) -> HashSet<usize> {
        let mut matched_idx = HashSet::new();

        for (idx, (ek, ev, count)) in mock_values.iter().enumerate() {
            let matches = self.count_matching_req_values(req_values, *ek, *ev);
            if matches == *count {
                matched_idx.insert(idx);
            }
        }

        matched_idx
    }

    fn count_matching_req_values(
        &self,
        req_values: &[(KC::Request, Option<VC::Request>)],
        ek: Option<&KC::Mock>,
        ev: Option<&VC::Mock>,
    ) -> usize {
        req_values
            .iter()
            .filter(|(rk, rv)| {
                value_matches(&self.key_comparator, ek, Some(rk))
                    && value_matches(&self.value_comparator, ev, rv.as_ref())
            })
            .count()
    }

    fn filter_unmatched_indices<'a>(
        &self,
        mock_values: &'a [ExpectedCount<'a, KC::Mock, VC::Mock>],
        matched_idx: &HashSet<usize>,
    ) -> Vec<&'a ExpectedCount<'a, KC::Mock, VC::Mock>> {
        mock_values
            .iter()
            .enumerate()
            .filter(|(i, _)| !matched_idx.contains(i))
            .map(|(_, item)| item)
            .collect()
    }
}

impl<KC: PrintableComparator, VC: PrintableComparator> Matcher for MultiValueCountMatcher<KC, VC> {
    fn matches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> bool {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return true;
        }

        let req_values = (self.request_value)(req).unwrap_or_default();
        self.find_unmatched(&req_values, &mock_values).is_empty()
    }

    fn distance(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> usize {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return 0;
        }

        let req_values = (self.request_value)(req).unwrap_or_default();
        self.find_unmatched(&req_values, &mock_values)
            .iter()
            .map(|(k, v, c)| {
                let num_matching = self.count_matching_req_values(&req_values, *k, *v);
                num_matching.abs_diff(*c)
            })
            .map(|d| d * self.weight)
            .sum()
    }

    fn mismatches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> Vec<Mismatch> {
        let mock_values = (self.expectation)(mock);
        if mock_values.is_empty() {
            return Vec::new();
        }

        let req_values = (self.request_value)(req).unwrap_or_default();
        self.find_unmatched(&req_values, &mock_values)
            .iter() // Use iter to avoid ownership issues and unnecessary data moving.
            .map(|(k, v, expected_count)| {
                let actual_count = self.count_matching_req_values(&req_values, *k, *v);
                Mismatch {
                    entity: self.entity_name.to_string(),
                    matcher_method: self.matcher_method.to_string(),
                    comparison: None,
                    key_value_comparison: Some(KeyValueComparison {
                        key: k.map(|k| KeyValueComparisonAttribute {
                            operator: self.key_comparator.name(false).to_string(),
                            expected: k.to_string(),
                            actual: None,
                        }),
                        value: v.map(|v| KeyValueComparisonAttribute {
                            operator: self.value_comparator.name(false).to_string(),
                            expected: v.to_string(),
                            actual: None,
                        }),
                        expected_count: Some(*expected_count),
                        actual_count: Some(actual_count),
                        all: (req_values)
                            .iter()
                            .map(|(key, value)| KeyValueComparisonKeyValuePair {
                                key: key.to_string(),
                                value: value.as_ref().map(|v| v.to_string()),
                            })
                            .collect(),
                    }),
                    matching_strategy: None,
                    function_comparison: None,
                    diff: None,
                    best_match: false,
                }
            })
            .collect()
    }
}

// ************************************************************************************************
// FunctionValueMatcher
// ************************************************************************************************
/// A matcher for the predicates given to `is_true` and `is_false`.
pub(crate) struct FunctionValueMatcher {
    pub matcher_function: &'static str,
    pub negated: bool,
    pub expectation: SingleValueExpectation<RequestPredicate>,
}

impl FunctionValueMatcher {
    /// The indices of the predicates that didn't return what they should.
    fn find_unmatched(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> Vec<usize> {
        (self.expectation)(mock)
            .into_iter()
            .enumerate()
            .filter(|(_, predicate)| predicate(req) == self.negated)
            .map(|(idx, _)| idx)
            .collect()
    }
}

impl Matcher for FunctionValueMatcher {
    fn matches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> bool {
        self.find_unmatched(req, mock).is_empty()
    }

    fn distance(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> usize {
        self.find_unmatched(req, mock).len()
    }

    fn mismatches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> Vec<Mismatch> {
        self.find_unmatched(req, mock)
            .into_iter()
            .map(|idx| Mismatch {
                entity: "custom matcher function".to_string(),
                matcher_method: self.matcher_function.to_string(),
                function_comparison: Some(FunctionComparison { index: idx }),
                comparison: None,
                key_value_comparison: None,
                diff: None,
                best_match: false,
                matching_strategy: None,
            })
            .collect()
    }
}

#[inline]
pub fn diff_str(base: &str, edit: &str, tokenizer: Tokenizer) -> DiffResult {
    let changes = match tokenizer {
        Tokenizer::Line => TextDiff::from_lines(base, edit),
        Tokenizer::Word => TextDiff::from_words(base, edit),
        Tokenizer::Character => TextDiff::from_chars(base, edit),
    };

    DiffResult {
        tokenizer,
        distance: changes.ratio(),
        differences: changes
            .iter_all_changes()
            .map(|change| match change.tag() {
                ChangeTag::Equal => Diff::Same(change.to_string_lossy().to_string()),
                ChangeTag::Insert => Diff::Add(change.to_string_lossy().to_string()),
                ChangeTag::Delete => Diff::Rem(change.to_string_lossy().to_string()),
            })
            .collect(),
    }
}
