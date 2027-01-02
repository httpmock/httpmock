//! How the matchers read their values from a mock and from a request.

/// The expected value of a requirement that can only be set once.
pub fn one<T>(value: Option<&T>) -> Vec<&T> {
    value.into_iter().collect()
}

/// The expected values of a requirement that can be repeated.
pub fn each<T>(values: Option<&Vec<T>>) -> Vec<&T> {
    values.into_iter().flatten().collect()
}

/// Expected keys without a value.
pub fn keys<K, V>(keys: Option<&Vec<K>>) -> Vec<(&K, Option<&V>)> {
    keys.into_iter().flatten().map(|k| (k, None)).collect()
}

/// Expected key-value pairs.
pub fn pairs<K, V>(pairs: Option<&Vec<(K, V)>>) -> Vec<(&K, Option<&V>)> {
    pairs.into_iter().flatten().map(|(k, v)| (k, Some(v))).collect()
}

/// Expected key-value pairs and how often they should appear.
pub fn counts<K, V>(counts: Option<&Vec<(K, V, usize)>>) -> Vec<(Option<&K>, Option<&V>, usize)> {
    counts
        .into_iter()
        .flatten()
        .map(|(k, v, c)| (Some(k), Some(v), *c))
        .collect()
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the matcher table stores every reader as the same fn pointer type, and some return None"
)]
pub mod request_value {
    use crate::{common::util::HttpMockBytes, prelude::HttpMockRequest};

    #[inline]
    pub fn scheme(req: &HttpMockRequest) -> Option<String> {
        Some(req.scheme())
    }

    #[inline]
    pub fn method(req: &HttpMockRequest) -> Option<String> {
        Some(req.method().to_string())
    }

    #[inline]
    pub fn host(req: &HttpMockRequest) -> Option<String> {
        req.host()
    }

    #[inline]
    pub fn port(req: &HttpMockRequest) -> Option<u16> {
        Some(req.port())
    }

    #[inline]
    pub fn path(req: &HttpMockRequest) -> Option<String> {
        Some(req.uri().path().to_string())
    }

    #[inline]
    pub fn query_params(req: &HttpMockRequest) -> Option<Vec<(String, Option<String>)>> {
        Some(
            req.query_params()
                .iter()
                .map(|(k, v)| (k.into(), Some(v.into())))
                .collect(),
        )
    }

    #[inline]
    pub fn headers(req: &HttpMockRequest) -> Option<Vec<(String, Option<String>)>> {
        Some(
            req.headers_vec()
                .iter()
                .map(|(k, v)| (k.into(), Some(v.into())))
                .collect(),
        )
    }

    #[cfg(feature = "cookies")]
    #[inline]
    pub fn cookies(req: &HttpMockRequest) -> Option<Vec<(String, Option<String>)>> {
        Some(req.cookies().iter().map(|(k, v)| (k.into(), Some(v.into()))).collect())
    }

    #[inline]
    pub fn body(req: &HttpMockRequest) -> Option<HttpMockBytes> {
        Some(req.body().clone())
    }

    #[inline]
    pub fn json_body(req: &HttpMockRequest) -> Option<serde_json::Value> {
        let body = req.body_ref();
        match serde_json::from_slice(body) {
            Err(e) => {
                tracing::trace!("Cannot parse json value: {}", e);
                None
            }
            Ok(v) => Some(v),
        }
    }

    pub fn form_urlencoded_body(req: &HttpMockRequest) -> Option<Vec<(String, Option<String>)>> {
        Some(
            form_urlencoded::parse(req.body_ref())
                .into_owned()
                .map(|(k, v)| (k, Some(v)))
                .collect(),
        )
    }

    #[inline]
    pub fn full_request(req: &HttpMockRequest) -> Option<&HttpMockRequest> {
        Some(req)
    }
}
