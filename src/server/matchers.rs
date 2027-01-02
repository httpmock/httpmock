use serde_json::Value;

use crate::{
    common::{
        data::{HttpMockRegex, HttpMockRequest, Mismatch, RequestRequirements, Tokenizer},
        util::HttpMockBytes,
    },
    server::matchers::{
        comparators::{
            AnyValueComparator, BytesEqualsComparator, BytesIncludesComparator, BytesMatchesComparator,
            BytesPrefixComparator, BytesSuffixComparator, FunctionMatchesRequestComparator, HostEqualsComparator,
            JsonEqualsComparator, JsonIncludesComparator, StringEqualsComparator, StringIncludesComparator,
            StringMatchesComparator, StringPrefixComparator, StringSuffixComparator, U16EqualsComparator,
            ValueComparator,
        },
        generic::{
            FunctionValueMatcher, KeyValueRule, MatchingStrategy, MultiValueCountExpectation, MultiValueCountMatcher,
            MultiValueExpectation, MultiValueMatcher, MultiValueRequest, SingleValueExpectation, SingleValueMatcher,
        },
        readers::{counts, each, keys, one, pairs, request_value},
    },
};

mod comparators;
mod comparison;
pub(crate) mod generic;
mod readers;

/// A request part with a single value, like the path or the body.
struct Part<T> {
    entity: &'static str,
    request_value: fn(&HttpMockRequest) -> Option<T>,
    weight: usize,
    diff_with: Option<Tokenizer>,
}

impl<T> Part<T> {
    /// A matcher for a `When` method like `path_prefix`, which requires a matching value.
    const fn present<C: ValueComparator<Request = T>>(
        &self,
        method: &'static str,
        expectation: SingleValueExpectation<C::Mock>,
        comparator: C,
    ) -> SingleValueMatcher<C> {
        self.matcher(method, MatchingStrategy::Presence, expectation, comparator)
    }

    /// A matcher for a negated `When` method like `path_prefix_not`, which requires the
    /// value's absence.
    const fn absent<C: ValueComparator<Request = T>>(
        &self,
        method: &'static str,
        expectation: SingleValueExpectation<C::Mock>,
        comparator: C,
    ) -> SingleValueMatcher<C> {
        self.matcher(method, MatchingStrategy::Absence, expectation, comparator)
    }

    const fn matcher<C: ValueComparator<Request = T>>(
        &self,
        method: &'static str,
        matching_strategy: MatchingStrategy,
        expectation: SingleValueExpectation<C::Mock>,
        comparator: C,
    ) -> SingleValueMatcher<C> {
        SingleValueMatcher {
            entity_name: self.entity,
            matcher_method: method,
            matching_strategy,
            expectation,
            request_value: self.request_value,
            comparator,
            diff_with: self.diff_with,
            weight: self.weight,
        }
    }
}

/// A request part made of key-value pairs, like query parameters or headers. Its twelve `When`
/// methods only differ in how they compare, so each one gets a constructor here.
struct KeyValuePart {
    entity: &'static str,
    request_value: MultiValueRequest<String, String>,
    case_sensitive_keys: bool,
}

type KeyValueExpectation = MultiValueExpectation<String, String>;
type KeyValueMatcher<C> = MultiValueMatcher<StringEqualsComparator, C>;
type KeyValueRegexMatcher = MultiValueMatcher<StringMatchesComparator, StringMatchesComparator>;
type KeyValueCountMatcher = MultiValueCountMatcher<StringMatchesComparator, StringMatchesComparator>;

// `not`, `excludes`, `prefix_not` and `suffix_not` still require the key to be present and only
// negate the value comparison, so their key comparator isn't negated. Only `missing` negates
// the key.
impl KeyValuePart {
    const fn key_equals(&self) -> StringEqualsComparator {
        if self.case_sensitive_keys {
            StringEqualsComparator::new()
        } else {
            StringEqualsComparator::new().ignore_case()
        }
    }

    const fn key_matches(&self) -> StringMatchesComparator {
        if self.case_sensitive_keys {
            StringMatchesComparator::new()
        } else {
            StringMatchesComparator::new().ignore_case()
        }
    }

    const fn equals(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringEqualsComparator> {
        let value = StringEqualsComparator::new();
        self.with_key(method, KeyValueRule::Present, expectation, value)
    }

    const fn not(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringEqualsComparator> {
        let value = StringEqualsComparator::new().negated();
        self.with_key(method, KeyValueRule::ValueAbsent, expectation, value)
    }

    const fn exists(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<AnyValueComparator> {
        let value = AnyValueComparator::new();
        self.with_key(method, KeyValueRule::Present, expectation, value)
    }

    const fn missing(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<AnyValueComparator> {
        MultiValueMatcher {
            entity_name: self.entity,
            matcher_method: method,
            rule: KeyValueRule::KeyAbsent,
            expectation,
            request_value: self.request_value,
            key_comparator: self.key_equals().negated(),
            value_comparator: AnyValueComparator::new(),
            weight: 1,
        }
    }

    const fn includes(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringIncludesComparator> {
        let value = StringIncludesComparator::new();
        self.with_key(method, KeyValueRule::Present, expectation, value)
    }

    const fn excludes(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringIncludesComparator> {
        let value = StringIncludesComparator::new().negated();
        self.with_key(method, KeyValueRule::ValueAbsent, expectation, value)
    }

    const fn prefix(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringPrefixComparator> {
        let value = StringPrefixComparator::new();
        self.with_key(method, KeyValueRule::Present, expectation, value)
    }

    const fn prefix_not(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringPrefixComparator> {
        let value = StringPrefixComparator::new().negated();
        self.with_key(method, KeyValueRule::ValueAbsent, expectation, value)
    }

    const fn suffix(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringSuffixComparator> {
        let value = StringSuffixComparator::new();
        self.with_key(method, KeyValueRule::Present, expectation, value)
    }

    const fn suffix_not(
        &self,
        method: &'static str,
        expectation: KeyValueExpectation,
    ) -> KeyValueMatcher<StringSuffixComparator> {
        let value = StringSuffixComparator::new().negated();
        self.with_key(method, KeyValueRule::ValueAbsent, expectation, value)
    }

    const fn matches(
        &self,
        method: &'static str,
        expectation: MultiValueExpectation<HttpMockRegex, HttpMockRegex>,
    ) -> KeyValueRegexMatcher {
        MultiValueMatcher {
            entity_name: self.entity,
            matcher_method: method,
            rule: KeyValueRule::Present,
            expectation,
            request_value: self.request_value,
            key_comparator: self.key_matches(),
            value_comparator: StringMatchesComparator::new(),
            weight: 1,
        }
    }

    const fn count(
        &self,
        method: &'static str,
        expectation: MultiValueCountExpectation<HttpMockRegex, HttpMockRegex>,
    ) -> KeyValueCountMatcher {
        MultiValueCountMatcher {
            entity_name: self.entity,
            matcher_method: method,
            expectation,
            request_value: self.request_value,
            key_comparator: self.key_matches(),
            value_comparator: StringMatchesComparator::new(),
            weight: 1,
        }
    }

    /// A matcher that compares the key exactly.
    const fn with_key<C: ValueComparator<Mock = String, Request = String>>(
        &self,
        method: &'static str,
        rule: KeyValueRule,
        expectation: KeyValueExpectation,
        value_comparator: C,
    ) -> KeyValueMatcher<C> {
        MultiValueMatcher {
            entity_name: self.entity,
            matcher_method: method,
            rule,
            expectation,
            request_value: self.request_value,
            key_comparator: self.key_equals(),
            value_comparator,
            weight: 1,
        }
    }
}

const SCHEME: Part<String> = Part {
    entity: "scheme",
    request_value: request_value::scheme,
    weight: 3,
    diff_with: None,
};
const METHOD: Part<String> = Part {
    entity: "method",
    request_value: request_value::method,
    ..SCHEME
};
const HOST: Part<String> = Part {
    entity: "host",
    request_value: request_value::host,
    ..SCHEME
};
const PORT: Part<u16> = Part {
    entity: "port",
    request_value: request_value::port,
    weight: 2,
    diff_with: None,
};
const PATH: Part<String> = Part {
    entity: "path",
    request_value: request_value::path,
    weight: 10,
    diff_with: None,
};
const BODY: Part<HttpMockBytes> = Part {
    entity: "body",
    request_value: request_value::body,
    weight: 1,
    diff_with: Some(Tokenizer::Line),
};
const JSON_BODY: Part<Value> = Part {
    entity: "body",
    request_value: request_value::json_body,
    weight: 1,
    diff_with: Some(Tokenizer::Line),
};
// `json_body_includes` and `json_body_excludes` report their mismatches under a name of their own.
const PARTIAL_JSON_BODY: Part<Value> = Part {
    entity: "JSON body",
    ..JSON_BODY
};

const QUERY_PARAMS: KeyValuePart = KeyValuePart {
    entity: "query parameter",
    request_value: request_value::query_params,
    case_sensitive_keys: true,
};
const HEADERS: KeyValuePart = KeyValuePart {
    entity: "header",
    request_value: request_value::headers,
    case_sensitive_keys: false,
};
#[cfg(feature = "cookies")]
const COOKIES: KeyValuePart = KeyValuePart {
    entity: "cookie",
    request_value: request_value::cookies,
    case_sensitive_keys: true,
};
const FORM: KeyValuePart = KeyValuePart {
    entity: "form-urlencoded body",
    request_value: request_value::form_urlencoded_body,
    case_sensitive_keys: true,
};

// Grouped by request part, so the cookie matchers can be left out as a whole. One matcher per
// line reads better than what rustfmt makes of these calls.
#[rustfmt::skip]
static MATCHERS: &[&[&(dyn Matcher + Sync)]] = &[
    &[
        &SCHEME.present("scheme", |m| one(m.scheme.as_ref()), StringEqualsComparator::new().ignore_case()),
        &SCHEME.absent("scheme_not", |m| one(m.scheme_not.as_ref()), StringEqualsComparator::new().ignore_case().negated()),
    ],
    &[
        &METHOD.present("method", |m| one(m.method.as_ref()), StringEqualsComparator::new().ignore_case()),
        &METHOD.absent("method_not", |m| each(m.method_not.as_ref()), StringEqualsComparator::new().ignore_case().negated()),
    ],
    &[
        &HOST.present("host", |m| one(m.host.as_ref()), HostEqualsComparator::new()),
        &HOST.absent("host_not", |m| each(m.host_not.as_ref()), HostEqualsComparator::new().negated()),
        &HOST.present("host_includes", |m| each(m.host_contains.as_ref()), StringIncludesComparator::new().ignore_case()),
        &HOST.absent(
            "host_excludes", |m| each(m.host_excludes.as_ref()), StringIncludesComparator::new().ignore_case().negated(),
        ),
        &HOST.present("host_prefix", |m| each(m.host_prefix.as_ref()), StringPrefixComparator::new().ignore_case()),
        &HOST.absent(
            "host_prefix_not", |m| each(m.host_prefix_not.as_ref()), StringPrefixComparator::new().ignore_case().negated(),
        ),
        &HOST.present("host_suffix", |m| each(m.host_suffix.as_ref()), StringSuffixComparator::new().ignore_case()),
        &HOST.absent(
            "host_suffix_not", |m| each(m.host_suffix_not.as_ref()), StringSuffixComparator::new().ignore_case().negated(),
        ),
        &HOST.present("host_matches", |m| each(m.host_matches.as_ref()), StringMatchesComparator::new()),
    ],
    &[
        &PORT.present("port", |m| one(m.port.as_ref()), U16EqualsComparator::new()),
        &PORT.absent("port_not", |m| each(m.port_not.as_ref()), U16EqualsComparator::new().negated()),
    ],
    &[
        &PATH.present("path", |m| one(m.path.as_ref()), StringEqualsComparator::new()),
        &PATH.absent("path_not", |m| each(m.path_not.as_ref()), StringEqualsComparator::new().negated()),
        &PATH.present("path_includes", |m| each(m.path_includes.as_ref()), StringIncludesComparator::new()),
        &PATH.absent("path_excludes", |m| each(m.path_excludes.as_ref()), StringIncludesComparator::new().negated()),
        &PATH.present("path_prefix", |m| each(m.path_prefix.as_ref()), StringPrefixComparator::new()),
        &PATH.absent("path_prefix_not", |m| each(m.path_prefix_not.as_ref()), StringPrefixComparator::new().negated()),
        &PATH.present("path_suffix", |m| each(m.path_suffix.as_ref()), StringSuffixComparator::new()),
        &PATH.absent("path_suffix_not", |m| each(m.path_suffix_not.as_ref()), StringSuffixComparator::new().negated()),
        &PATH.present("path_matches", |m| each(m.path_matches.as_ref()), StringMatchesComparator::new()),
    ],
    &[
        &QUERY_PARAMS.equals("query_param", |m| pairs(m.query_param.as_ref())),
        &QUERY_PARAMS.not("query_param_not", |m| pairs(m.query_param_not.as_ref())),
        &QUERY_PARAMS.exists("query_param_exists", |m| keys(m.query_param_exists.as_ref())),
        &QUERY_PARAMS.missing("query_param_missing", |m| keys(m.query_param_missing.as_ref())),
        &QUERY_PARAMS.includes("query_param_includes", |m| pairs(m.query_param_includes.as_ref())),
        &QUERY_PARAMS.excludes("query_param_excludes", |m| pairs(m.query_param_excludes.as_ref())),
        &QUERY_PARAMS.prefix("query_param_prefix", |m| pairs(m.query_param_prefix.as_ref())),
        &QUERY_PARAMS.prefix_not("query_param_prefix_not", |m| pairs(m.query_param_prefix_not.as_ref())),
        &QUERY_PARAMS.suffix("query_param_suffix", |m| pairs(m.query_param_suffix.as_ref())),
        &QUERY_PARAMS.suffix_not("query_param_suffix_not", |m| pairs(m.query_param_suffix_not.as_ref())),
        &QUERY_PARAMS.matches("query_param_matches", |m| pairs(m.query_param_matches.as_ref())),
        &QUERY_PARAMS.count("query_param_count", |m| counts(m.query_param_count.as_ref())),
    ],
    &[
        &HEADERS.equals("header", |m| pairs(m.header.as_ref())),
        &HEADERS.not("header_not", |m| pairs(m.header_not.as_ref())),
        &HEADERS.exists("header_exists", |m| keys(m.header_exists.as_ref())),
        &HEADERS.missing("header_missing", |m| keys(m.header_missing.as_ref())),
        &HEADERS.includes("header_includes", |m| pairs(m.header_includes.as_ref())),
        &HEADERS.excludes("header_excludes", |m| pairs(m.header_excludes.as_ref())),
        &HEADERS.prefix("header_prefix", |m| pairs(m.header_prefix.as_ref())),
        &HEADERS.prefix_not("header_prefix_not", |m| pairs(m.header_prefix_not.as_ref())),
        &HEADERS.suffix("header_suffix", |m| pairs(m.header_suffix.as_ref())),
        &HEADERS.suffix_not("header_suffix_not", |m| pairs(m.header_suffix_not.as_ref())),
        &HEADERS.matches("header_matches", |m| pairs(m.header_matches.as_ref())),
        &HEADERS.count("header_count", |m| counts(m.header_count.as_ref())),
    ],
    #[cfg(feature = "cookies")]
    &[
        &COOKIES.equals("cookie", |m| pairs(m.cookie.as_ref())),
        &COOKIES.not("cookie_not", |m| pairs(m.cookie_not.as_ref())),
        &COOKIES.exists("cookie_exists", |m| keys(m.cookie_exists.as_ref())),
        &COOKIES.missing("cookie_missing", |m| keys(m.cookie_missing.as_ref())),
        &COOKIES.includes("cookie_includes", |m| pairs(m.cookie_includes.as_ref())),
        &COOKIES.excludes("cookie_excludes", |m| pairs(m.cookie_excludes.as_ref())),
        &COOKIES.prefix("cookie_prefix", |m| pairs(m.cookie_prefix.as_ref())),
        &COOKIES.prefix_not("cookie_prefix_not", |m| pairs(m.cookie_prefix_not.as_ref())),
        &COOKIES.suffix("cookie_suffix", |m| pairs(m.cookie_suffix.as_ref())),
        &COOKIES.suffix_not("cookie_suffix_not", |m| pairs(m.cookie_suffix_not.as_ref())),
        &COOKIES.matches("cookie_matches", |m| pairs(m.cookie_matches.as_ref())),
        &COOKIES.count("cookie_count", |m| counts(m.cookie_count.as_ref())),
    ],
    &[
        &BODY.present("body", |m| one(m.body.as_ref()), BytesEqualsComparator::new()),
        &BODY.absent("body_not", |m| each(m.body_not.as_ref()), BytesEqualsComparator::new().negated()),
        &BODY.present("body_includes", |m| each(m.body_includes.as_ref()), BytesIncludesComparator::new()),
        &BODY.absent("body_excludes", |m| each(m.body_excludes.as_ref()), BytesIncludesComparator::new().negated()),
        &BODY.present("body_prefix", |m| each(m.body_prefix.as_ref()), BytesPrefixComparator::new()),
        &BODY.absent("body_prefix_not", |m| each(m.body_prefix_not.as_ref()), BytesPrefixComparator::new().negated()),
        &BODY.present("body_suffix", |m| each(m.body_suffix.as_ref()), BytesSuffixComparator::new()),
        &BODY.absent("body_suffix_not", |m| each(m.body_suffix_not.as_ref()), BytesSuffixComparator::new().negated()),
        &BODY.present("body_matches", |m| each(m.body_matches.as_ref()), BytesMatchesComparator::new()),
    ],
    &[
        &JSON_BODY.present("json_body", |m| one(m.json_body.as_ref()), JsonEqualsComparator::new()),
        &PARTIAL_JSON_BODY
            .present("json_body_includes", |m| each(m.json_body_includes.as_ref()), JsonIncludesComparator::new()),
        &PARTIAL_JSON_BODY
            .absent("json_body_excludes", |m| each(m.json_body_excludes.as_ref()), JsonIncludesComparator::new().negated()),
    ],
    &[
        &FunctionValueMatcher {
            entity_name: "custom matcher function",
            matcher_function: "is_true",
            comparator: FunctionMatchesRequestComparator::new(),
            expectation: |m| each(m.is_true.as_ref()),
            request_value: request_value::full_request,
            weight: 1,
        },
        &FunctionValueMatcher {
            entity_name: "custom matcher function",
            matcher_function: "is_false",
            comparator: FunctionMatchesRequestComparator::new().negated(),
            expectation: |m| each(m.is_false.as_ref()),
            request_value: request_value::full_request,
            weight: 1,
        },
    ],
    &[
        &FORM.equals("form_urlencoded_tuple", |m| pairs(m.form_urlencoded_tuple.as_ref())),
        &FORM.not("form_urlencoded_tuple_not", |m| pairs(m.form_urlencoded_tuple_not.as_ref())),
        &FORM.exists("form_urlencoded_tuple_exists", |m| keys(m.form_urlencoded_tuple_exists.as_ref())),
        &FORM.missing("form_urlencoded_tuple_missing", |m| keys(m.form_urlencoded_tuple_missing.as_ref())),
        &FORM.includes("form_urlencoded_tuple_includes", |m| pairs(m.form_urlencoded_tuple_includes.as_ref())),
        &FORM.excludes("form_urlencoded_tuple_excludes", |m| pairs(m.form_urlencoded_tuple_excludes.as_ref())),
        &FORM.prefix("form_urlencoded_tuple_prefix", |m| pairs(m.form_urlencoded_tuple_prefix.as_ref())),
        &FORM.prefix_not("form_urlencoded_tuple_prefix_not", |m| pairs(m.form_urlencoded_tuple_prefix_not.as_ref())),
        &FORM.suffix("form_urlencoded_tuple_suffix", |m| pairs(m.form_urlencoded_tuple_suffix.as_ref())),
        &FORM.suffix_not("form_urlencoded_tuple_suffix_not", |m| pairs(m.form_urlencoded_tuple_suffix_not.as_ref())),
        &FORM.matches("form_urlencoded_tuple_matches", |m| pairs(m.form_urlencoded_tuple_matches.as_ref())),
        &FORM.count("form_urlencoded_tuple_count", |m| counts(m.form_urlencoded_tuple_count.as_ref())),
    ],
];

pub(crate) fn all() -> impl Iterator<Item = &'static (dyn Matcher + Sync)> {
    MATCHERS.iter().flat_map(|part| part.iter().copied())
}

pub(crate) trait Matcher {
    fn matches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> bool;
    fn distance(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> usize;
    fn mismatches(&self, req: &HttpMockRequest, mock: &RequestRequirements) -> Vec<Mismatch>;
}
