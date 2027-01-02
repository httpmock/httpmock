use std::{cmp::Ordering, fmt, fmt::Debug, num::NonZero, str::FromStr, sync::Arc};

use bytes::Bytes;
#[cfg(feature = "cookies")]
use headers::{Cookie, HeaderMapExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type ResponseCallback = Arc<dyn Fn(&HttpMockRequest) -> HttpMockResponse + Send + Sync>;
pub type RequestPredicate = Arc<dyn Fn(&HttpMockRequest) -> bool + Send + Sync>;

use crate::{
    common::util::HttpMockBytes,
    server::{RequestMetadata, matchers::generic::MatchingStrategy},
};

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("Cannot deserialize header: {0}")]
    HeaderDeserialization(String),
    #[error("cannot convert to/from static mock: {0}")]
    StaticMockConversion(String),
    #[error("Response conversion error: {0}")]
    ResponseConversion(String),
}

/// A general abstraction of an HTTP request of `httpmock`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct HttpMockRequest {
    scheme: String,
    #[serde(with = "as_string")]
    uri: http::Uri,
    #[serde(with = "as_string")]
    method: http::Method,
    #[serde(with = "header_strings")]
    headers: http::HeaderMap,
    #[serde(with = "version_name")]
    version: http::Version,
    body: HttpMockBytes,
}

impl HttpMockRequest {
    /// Parses and returns the URI of the request.
    ///
    /// # Attention
    ///
    /// - This method returns the full URI of the request as an `http::Uri` object.
    /// - The URI returned by this method does not include the `Host` part. In HTTP/1.1,
    ///   the request line typically contains only the path and query, not the full URL with the host.
    /// - To retrieve the host, you should use the `HttpMockRequest::host` method which extracts the `Host`
    ///   header (for HTTP/1.1) or the `:authority` pseudo-header (for HTTP/2 and HTTP/3).
    ///
    /// # Returns
    ///
    /// An `http::Uri` object representing the full URI of the request.
    pub fn uri(&self) -> http::Uri {
        self.uri.clone()
    }

    /// Parses the scheme from the request.
    ///
    /// This function extracts the scheme (protocol) used in the request. If the request contains a relative path,
    /// the scheme will be inferred based on how the server received the request. For instance, if the request was
    /// sent to the server using HTTPS, the scheme will be set to "https"; otherwise, it will be set to "http".
    ///
    /// # Returns
    ///
    /// A `String` representing the scheme of the request, either "https" or "http".
    pub fn scheme(&self) -> String {
        self.uri.scheme_str().unwrap_or(&self.scheme).to_string()
    }

    /// Returns the URI of the request as a string.
    ///
    /// # Attention
    ///
    /// - This method returns the full URI as a string.
    /// - The URI string returned by this method does not include the `Host` part. In HTTP/1.1,
    ///   the request line typically contains only the path and query, not the full URL with the host.
    /// - To retrieve the host, you should use the `host` method which extracts the `Host`
    ///   header (for HTTP/1.1) or the `:authority` pseudo-header (for HTTP/2 and HTTP/3).
    ///
    /// # Returns
    ///
    /// A string representing the full URI of the request.
    pub fn uri_str(&self) -> String {
        self.uri.to_string()
    }

    /// Returns the host that the request was sent to, based on the `Host` header or `:authority` pseudo-header.
    ///
    /// # Attention
    ///
    /// - This method retrieves the host from the `Host` header of the HTTP request for HTTP/1.1 requests.
    ///   For HTTP/2 and HTTP/3 requests, it retrieves the host from the `:authority` pseudo-header.
    /// - If you use the `HttpMockRequest::uri` method to get the full URI, note that
    ///   the URI might not include the host part. In HTTP/1.1, the request line
    ///   typically contains only the path and query, not the full URL.
    ///
    /// # Returns
    ///
    /// An `Option<String>` containing the host if the `Host` header or `:authority` pseudo-header is present, or
    /// `None` if neither is found. An IPv6 address keeps its brackets, as in `[::1]`.
    pub fn host(&self) -> Option<String> {
        self.host_header()
            .or_else(|| self.uri.authority().cloned())
            .map(|authority| authority.host().to_string())
    }

    /// Returns the port that the request was sent to, based on the `Host` header or `:authority` pseudo-header.
    ///
    /// # Attention
    ///
    /// 1. This method retrieves the port from the `Host` header of the HTTP request for HTTP/1.1 requests.
    ///    For HTTP/2 and HTTP/3 requests, it retrieves the port from the `:authority` pseudo-header.
    ///    This method attempts to parse the port as a `u16`. If the port cannot be parsed as a `u16`, this method will continue as if the port was not specified (see point 2).
    /// 2. If the port is not specified in the `Host` header or `:authority` pseudo-header, this method will return 443 (https) or 80 (http) based on the used scheme.
    ///
    /// # Returns
    ///
    /// An `u16` containing the port if the `Host` header or `:authority` pseudo-header is present and includes a valid port,
    /// or 443 (https) or 80 (http) based on the used scheme otherwise.
    pub fn port(&self) -> u16 {
        self.host_header()
            .and_then(|authority| authority.port_u16())
            .or_else(|| self.uri.authority()?.port_u16())
            .unwrap_or_else(|| if self.scheme() == "https" { 443 } else { 80 })
    }

    // The Host header (HTTP/1.1) as an authority. HTTP/2 and HTTP/3 carry it in the URI instead.
    fn host_header(&self) -> Option<http::uri::Authority> {
        self.headers.get(http::header::HOST)?.as_bytes().try_into().ok()
    }

    pub fn method(&self) -> http::Method {
        self.method.clone()
    }

    pub fn method_str(&self) -> &str {
        self.method.as_str()
    }

    pub fn headers(&self) -> http::HeaderMap<http::HeaderValue> {
        self.headers.clone()
    }

    /// Returns the headers as strings. Bytes that aren't valid UTF-8 are replaced with `�`.
    pub fn headers_vec(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
            .collect()
    }

    pub fn query_params(&self) -> Vec<(String, String)> {
        form_urlencoded::parse(self.uri.query().unwrap_or("").as_bytes())
            .into_owned()
            .collect()
    }

    /// Converts this request to an HTTP request with a byte body.
    pub fn to_http_request(&self) -> http::Request<Bytes> {
        self.into()
    }

    pub fn query_param_length(&self) -> usize {
        form_urlencoded::parse(self.uri.query().unwrap_or("").as_bytes()).count()
    }

    pub fn body(&self) -> &HttpMockBytes {
        &self.body
    }

    pub fn body_string(&self) -> String {
        self.body.to_string()
    }

    pub fn body_ref(&self) -> &[u8] {
        self.body.as_ref()
    }

    pub fn body_vec(&self) -> Vec<u8> {
        self.body.to_vec()
    }

    pub fn body_bytes(&self) -> Bytes {
        self.body.to_bytes()
    }

    pub fn version(&self) -> http::Version {
        self.version
    }

    pub fn version_ref(&self) -> &str {
        version_name::of(self.version)
    }

    #[cfg(feature = "cookies")]
    pub(crate) fn cookies(&self) -> Vec<(String, String)> {
        self.headers.typed_get::<Cookie>().map_or_else(Vec::new, |cookie| {
            cookie
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect()
        })
    }
}

/// (De)serializes a URI or method as a string.
mod as_string {
    use std::{fmt::Display, str::FromStr};

    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<T: Display, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }

    pub fn deserialize<'de, T: FromStr<Err: Display>, D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(Error::custom)
    }
}

/// (De)serializes headers as pairs of strings.
mod header_strings {
    use http::{HeaderMap, HeaderName, HeaderValue};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(headers: &HeaderMap, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            headers
                .iter()
                .map(|(name, value)| (name.as_str(), String::from_utf8_lossy(value.as_bytes()))),
        )
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<HeaderMap, D::Error> {
        Vec::<(String, String)>::deserialize(deserializer)?
            .into_iter()
            .map(|(name, value)| {
                let name = name.parse::<HeaderName>().map_err(Error::custom)?;
                let value = HeaderValue::from_bytes(value.as_bytes()).map_err(Error::custom)?;
                Ok((name, value))
            })
            .collect()
    }
}

/// (De)serializes an HTTP version as the name `http` prints with `Debug`.
mod version_name {
    use http::Version;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    const NAMES: [(Version, &str); 5] = [
        (Version::HTTP_09, "HTTP/0.9"),
        (Version::HTTP_10, "HTTP/1.0"),
        (Version::HTTP_11, "HTTP/1.1"),
        (Version::HTTP_2, "HTTP/2.0"),
        (Version::HTTP_3, "HTTP/3.0"),
    ];

    pub fn of(version: Version) -> &'static str {
        NAMES
            .iter()
            .find(|(known, _)| *known == version)
            .map(|(_, name)| *name)
            .unwrap_or_else(|| panic!("unknown HTTP version: {version:?}"))
    }

    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde passes a reference")]
    pub fn serialize<S: Serializer>(version: &Version, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(of(*version))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Version, D::Error> {
        let name = String::deserialize(deserializer)?;
        NAMES
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(version, _)| *version)
            .ok_or_else(|| Error::custom(format!("unknown HTTP version: {name}")))
    }
}

// The scheme the server received the request with, which a request built elsewhere doesn't carry.
// Then it's the URI's, or "http" for an origin-form URI.
fn request_scheme<B>(req: &http::Request<B>) -> String {
    req.extensions()
        .get::<RequestMetadata>()
        .map(|metadata| metadata.scheme)
        .or_else(|| req.uri().scheme_str())
        .unwrap_or("http")
        .to_string()
}

impl<B> TryFrom<&http::Request<B>> for HttpMockRequest
where
    B: Clone + Into<HttpMockBytes>,
{
    type Error = Error;

    fn try_from(value: &http::Request<B>) -> Result<Self, Self::Error> {
        Ok(Self {
            scheme: request_scheme(value),
            uri: value.uri().clone(),
            method: value.method().clone(),
            headers: value.headers().clone(),
            version: value.version(),
            body: value.body().clone().into(),
        })
    }
}

impl<B> From<http::Request<B>> for HttpMockRequest
where
    B: Into<HttpMockBytes>,
{
    fn from(req: http::Request<B>) -> Self {
        let scheme = request_scheme(&req);
        let (parts, body) = req.into_parts();
        Self {
            scheme,
            uri: parts.uri,
            method: parts.method,
            headers: parts.headers,
            version: parts.version,
            body: body.into(),
        }
    }
}

impl From<&HttpMockRequest> for http::Request<Bytes> {
    fn from(req: &HttpMockRequest) -> Self {
        let mut request = http::Request::new(req.body_bytes());
        *request.method_mut() = req.method();
        *request.uri_mut() = req.uri();
        *request.version_mut() = req.version();
        *request.headers_mut() = req.headers();
        request
    }
}

impl From<&HttpMockRequest> for http::Request<String> {
    fn from(req: &HttpMockRequest) -> Self {
        req.to_http_request()
            .map(|body| String::from_utf8(body.into()).expect("request body is not valid UTF-8"))
    }
}

impl From<&HttpMockRequest> for http::Request<()> {
    fn from(req: &HttpMockRequest) -> Self {
        req.to_http_request().map(|_| ())
    }
}

/// A general abstraction of an HTTP response for all handlers.
#[derive(Serialize, Deserialize, Clone)]
pub struct HttpMockResponse {
    pub status: Option<u16>,
    pub headers: Option<Vec<(String, String)>>,
    #[serde(default, with = "opt_vector_serde_base64")]
    pub body: Option<HttpMockBytes>,
}

impl HttpMockResponse {
    pub fn builder() -> HttpMockResponseBuilder {
        HttpMockResponseBuilder::new()
    }

    /// Converts this response to an HTTP response with a byte body.
    ///
    /// # Errors
    /// Returns an error if the status is missing or invalid, or a header is invalid.
    ///
    /// # Example
    /// ```
    /// use httpmock::HttpMockResponse;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let response = HttpMockResponse::builder().status(200).body("hello").build();
    /// let http_response = response.to_http_response()?;
    /// assert_eq!(http_response.status(), 200);
    /// assert_eq!(http_response.body().as_ref(), b"hello");
    /// # Ok(())
    /// # }
    /// ```
    pub fn to_http_response(&self) -> Result<http::Response<Bytes>, Error> {
        http::Response::<Bytes>::try_from(self)
    }
}

/// Converts an `HttpMockResponse` into a real `http::Response<Bytes>`.
impl TryFrom<HttpMockResponse> for http::Response<Bytes> {
    type Error = Error;

    fn try_from(res: HttpMockResponse) -> Result<Self, Self::Error> {
        (&res).try_into() // reuse the by-ref impl
    }
}

impl TryFrom<&HttpMockResponse> for http::Response<Bytes> {
    type Error = Error;

    fn try_from(res: &HttpMockResponse) -> Result<Self, Self::Error> {
        let raw_status = res
            .status
            .ok_or_else(|| Error::ResponseConversion("missing status".into()))?;

        let status = http::StatusCode::from_u16(raw_status)
            .map_err(|_| Error::ResponseConversion(format!("invalid status: {raw_status}")))?;

        let mut builder = http::Response::builder().status(status);

        if let Some(headers) = &res.headers {
            for (name, value) in headers {
                let header_name = http::header::HeaderName::try_from(name.clone())
                    .map_err(|_| Error::ResponseConversion(format!("invalid header name: {name}")))?;

                let header_value = http::header::HeaderValue::from_bytes(value.as_bytes())
                    .map_err(|_| Error::ResponseConversion(format!("invalid header value for '{name}': {value}")))?;

                builder = builder.header(header_name, header_value);
            }
        }

        let body = res.body.as_ref().map_or(Bytes::new(), |b| b.0.clone());

        builder
            .body(body)
            .map_err(|e| Error::ResponseConversion(format!("http build error: {e}")))
    }
}

impl<B> TryFrom<&http::Response<B>> for HttpMockResponse
where
    B: Clone + Into<HttpMockBytes>,
{
    type Error = Error;

    fn try_from(resp: &http::Response<B>) -> Result<Self, Self::Error> {
        // headers -> Vec<(String, String)> (UTF-8 strict)
        let mut headers = Vec::with_capacity(resp.headers().len());
        for (name, value) in resp.headers() {
            let name = name.as_str().to_string();
            let val = std::str::from_utf8(value.as_bytes())
                .map_err(|_| Error::ResponseConversion(format!("non-utf8 header value for '{name}'")))?;
            headers.push((name, val.to_string()));
        }

        let body = resp.body().clone().into();

        Ok(HttpMockResponse {
            status: Some(resp.status().as_u16()),
            headers: Some(headers),
            body: Some(body),
        })
    }
}

impl<B> From<http::Response<B>> for HttpMockResponse
where
    B: Into<HttpMockBytes>,
{
    fn from(resp: http::Response<B>) -> Self {
        let (parts, body) = resp.into_parts();
        let headers = parts
            .headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_string(),
                    std::str::from_utf8(value.as_bytes())
                        .unwrap_or_else(|_| panic!("non-UTF-8 value for response header '{name}'"))
                        .to_string(),
                )
            })
            .collect();

        Self {
            status: Some(parts.status.as_u16()),
            headers: Some(headers),
            body: Some(body.into()),
        }
    }
}

#[cfg(test)]
mod http_body_conversion_tests {
    use super::*;

    struct NonCloneBody(&'static [u8]);

    impl From<NonCloneBody> for HttpMockBytes {
        fn from(body: NonCloneBody) -> Self {
            body.0.into()
        }
    }

    #[test]
    fn owned_message_conversions_accept_non_clone_bodies() {
        let mut request = http::Request::new(NonCloneBody(b"request"));
        request.extensions_mut().insert(RequestMetadata::new("http"));
        let request: HttpMockRequest = request.into();

        let response = http::Response::new(NonCloneBody(b"response"));
        let response: HttpMockResponse = response.into();

        assert_eq!(request.body().as_ref(), b"request");
        assert_eq!(response.body.as_ref().unwrap().as_ref(), b"response");
    }

    #[test]
    fn borrowed_message_conversions_still_accept_clone_bodies() {
        let mut request = http::Request::new(Vec::from(b"request"));
        request.extensions_mut().insert(RequestMetadata::new("http"));
        let request = HttpMockRequest::try_from(&request).unwrap();

        let response = http::Response::new(Vec::from(b"response"));
        let response = HttpMockResponse::try_from(&response).unwrap();

        assert_eq!(request.body().as_ref(), b"request");
        assert_eq!(response.body.as_ref().unwrap().as_ref(), b"response");
    }

    #[test]
    fn requests_without_metadata_take_the_scheme_from_the_uri() {
        let request = http::Request::builder()
            .uri("https://example.com/")
            .body(Vec::new())
            .unwrap();
        assert_eq!(HttpMockRequest::try_from(&request).unwrap().scheme(), "https");

        let request: HttpMockRequest = http::Request::builder().uri("/path").body(Vec::new()).unwrap().into();
        assert_eq!(request.scheme(), "http");
    }

    #[test]
    fn every_http_version_keeps_its_name() {
        for (version, name) in [
            (http::Version::HTTP_09, "HTTP/0.9"),
            (http::Version::HTTP_10, "HTTP/1.0"),
            (http::Version::HTTP_11, "HTTP/1.1"),
            (http::Version::HTTP_2, "HTTP/2.0"),
            (http::Version::HTTP_3, "HTTP/3.0"),
        ] {
            let request: HttpMockRequest = http::Request::builder()
                .version(version)
                .uri("/")
                .body(Vec::new())
                .unwrap()
                .into();
            assert_eq!(request.version(), version);
            assert_eq!(request.version_ref(), name);
        }
    }

    #[test]
    fn repeated_headers_are_kept_in_every_http_request() {
        let request: HttpMockRequest = http::Request::builder()
            .header("x-a", "1")
            .header("x-a", "2")
            .body("body")
            .unwrap()
            .into();

        let bytes = http::Request::<Bytes>::from(&request);
        let string = http::Request::<String>::from(&request);
        let empty = http::Request::<()>::from(&request);

        assert_eq!(bytes.body(), "body");
        assert_eq!(string.body(), "body");
        for headers in [bytes.headers(), string.headers(), empty.headers()] {
            assert_eq!(headers.get_all("x-a").iter().collect::<Vec<_>>(), ["1", "2"]);
        }
    }

    #[test]
    fn requests_are_serialized_as_strings() {
        let request: HttpMockRequest = http::Request::post("/path?a=b")
            .header("x-name", http::HeaderValue::from_bytes("Jürgen".as_bytes()).unwrap())
            .body(())
            .unwrap()
            .into();

        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["uri"], "/path?a=b");
        assert_eq!(json["method"], "POST");
        assert_eq!(json["version"], "HTTP/1.1");
        assert_eq!(json["headers"], serde_json::json!([["x-name", "Jürgen"]]));

        let restored: HttpMockRequest = serde_json::from_value(json).unwrap();
        assert_eq!(restored.uri(), request.uri());
        assert_eq!(restored.method(), request.method());
        assert_eq!(restored.version(), request.version());
        assert_eq!(restored.headers(), request.headers());
    }

    #[test]
    fn header_strings_replace_invalid_utf8() {
        let request: HttpMockRequest = http::Request::builder()
            .header("x-binary", http::HeaderValue::from_bytes(b"a\x80").unwrap())
            .body(())
            .unwrap()
            .into();

        assert_eq!(request.headers()["x-binary"].as_bytes(), b"a\x80");
        assert_eq!(
            request.headers_vec(),
            [("x-binary".to_string(), "a\u{fffd}".to_string())]
        );
    }

    #[test]
    fn response_conversions_keep_non_ascii_header_values() {
        let response = http::Response::builder()
            .header("x-name", http::HeaderValue::from_bytes("Jürgen".as_bytes()).unwrap())
            .body(())
            .unwrap();

        for mock_response in [HttpMockResponse::try_from(&response).unwrap(), response.into()] {
            let response = http::Response::<Bytes>::try_from(mock_response).unwrap();
            assert_eq!(response.headers()["x-name"].as_bytes(), "Jürgen".as_bytes());
        }
    }

    #[test]
    fn unit_is_an_empty_http_body() {
        let response: HttpMockResponse = http::Response::new(()).into();

        assert!(response.body.unwrap().is_empty());
    }
}

#[cfg(test)]
mod host_tests {
    use super::*;

    fn request_to(host: &str) -> HttpMockRequest {
        http::Request::builder()
            .uri(format!("http://{host}/"))
            .header("host", host)
            .body(())
            .unwrap()
            .into()
    }

    #[test]
    fn host_and_port_are_read_from_the_host_header() {
        let request = request_to("example.com:8080");
        assert_eq!(request.host().as_deref(), Some("example.com"));
        assert_eq!(request.port(), 8080);

        let request = request_to("[::1]:5050");
        assert_eq!(request.host().as_deref(), Some("[::1]"));
        assert_eq!(request.port(), 5050);

        let request = request_to("[::1]");
        assert_eq!(request.host().as_deref(), Some("[::1]"));
        assert_eq!(request.port(), 80);
    }
}

#[derive(Default, Debug, Clone)]
pub struct HttpMockResponseBuilder {
    status: Option<u16>,
    headers: Vec<(String, String)>,
    body: Option<HttpMockBytes>,
}

impl HttpMockResponseBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set an HTTP status (e.g., 200, 404).
    pub fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// Add a single header (appends; duplicates are allowed).
    pub fn header<K, V>(mut self, key: K, val: V) -> Self
    where
        K: Into<String>,
        V: Into<String>,
    {
        self.headers.push((key.into(), val.into()));
        self
    }

    /// Replace all headers at once.
    pub fn headers<I, K, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.headers = headers.into_iter().map(|(k, v)| (k.into(), v.into())).collect();
        self
    }

    /// Set a body from anything convertible into `HttpMockBytes`.
    pub fn body<B>(mut self, body: B) -> Self
    where
        B: Into<HttpMockBytes>,
    {
        self.body = Some(body.into());
        self
    }

    /// Explicitly clear the body.
    pub fn no_body(mut self) -> Self {
        self.body = None;
        self
    }

    /// Finalize into `HttpMockResponse`.
    pub fn build(self) -> HttpMockResponse {
        HttpMockResponse {
            status: self.status,
            headers: if self.headers.is_empty() {
                None
            } else {
                Some(self.headers)
            },
            body: self.body,
        }
    }
}

/// A general abstraction of an HTTP response for all handlers.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct MockServerHttpResponse {
    pub status: Option<u16>,
    pub headers: Option<Vec<(String, String)>>,
    #[serde(default, with = "opt_vector_serde_base64")]
    pub body: Option<HttpMockBytes>,
    pub delay: Option<u64>,
    #[serde(skip)]
    pub respond_with: Option<ResponseCallback>,
}

impl TryFrom<&http::Response<Bytes>> for MockServerHttpResponse {
    type Error = Error;

    fn try_from(value: &http::Response<Bytes>) -> Result<Self, Self::Error> {
        let mut headers = Vec::with_capacity(value.headers().len());

        for (key, value) in value.headers() {
            let value =
                std::str::from_utf8(value.as_bytes()).map_err(|err| Error::HeaderDeserialization(err.to_string()))?;

            headers.push((key.as_str().to_string(), value.to_string()))
        }

        Ok(Self {
            status: Some(value.status().as_u16()),
            headers: (!headers.is_empty()).then_some(headers),
            body: (!value.body().is_empty()).then(|| HttpMockBytes::from(value.body().clone())),
            delay: None,
            respond_with: None,
        })
    }
}

/// Serializes and deserializes the response body to/from a Base64 string.
mod opt_vector_serde_base64 {
    use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
    use bytes::Bytes;
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::common::util::HttpMockBytes;

    // See the following references:
    // https://github.com/serde-rs/serde/blob/master/serde/src/ser/impls.rs#L99
    // https://github.com/serde-rs/serde/issues/661
    #[expect(clippy::ref_option, reason = "serde's `with` passes the field by reference")]
    pub fn serialize<T, S>(bytes: &Option<T>, serializer: S) -> Result<S::Ok, S::Error>
    where
        T: AsRef<[u8]>,
        S: Serializer,
    {
        match bytes {
            Some(value) => serializer.serialize_bytes(BASE64.encode(value).as_bytes()),
            None => serializer.serialize_none(),
        }
    }

    // See the following references:
    // https://github.com/serde-rs/serde/issues/1444
    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<HttpMockBytes>, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wrapper(#[serde(deserialize_with = "from_base64")] HttpMockBytes);

        let v = Option::deserialize(deserializer)?;
        Ok(v.map(|Wrapper(a)| a))
    }

    fn from_base64<'de, D>(deserializer: D) -> Result<HttpMockBytes, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = Vec::deserialize(deserializer)?;
        let decoded = BASE64.decode(value).map_err(serde::de::Error::custom)?;
        Ok(HttpMockBytes::from(Bytes::from(decoded)))
    }
}

/// Prints the response body as UTF8 string
impl Debug for MockServerHttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockServerHttpResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field(
                "body",
                &self
                    .body
                    .as_ref()
                    .map(|x| String::from_utf8_lossy(x.as_ref()).to_string()),
            )
            .field("delay", &self.delay)
            .finish_non_exhaustive()
    }
}

/// (De)serializes a [`regex::Regex`] as its pattern string.
mod regex_string {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(value: &regex::Regex, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(value.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<regex::Regex, D::Error> {
        let pattern = std::borrow::Cow::<str>::deserialize(deserializer)?;
        pattern.parse().map_err(Error::custom)
    }
}

/// A general abstraction of an HTTP request for all handlers.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HttpMockRegex(#[serde(with = "regex_string")] pub regex::Regex);

impl Ord for HttpMockRegex {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.as_str().cmp(other.0.as_str())
    }
}

impl PartialOrd for HttpMockRegex {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for HttpMockRegex {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Eq for HttpMockRegex {}

impl From<regex::Regex> for HttpMockRegex {
    fn from(value: regex::Regex) -> Self {
        HttpMockRegex(value)
    }
}

impl From<&str> for HttpMockRegex {
    fn from(value: &str) -> Self {
        let re = regex::Regex::from_str(value).expect("cannot parse value as regex");
        HttpMockRegex::from(re)
    }
}

impl From<String> for HttpMockRegex {
    fn from(value: String) -> Self {
        HttpMockRegex::from(value.as_str())
    }
}

impl fmt::Display for HttpMockRegex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A general abstraction of an HTTP request for all handlers.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct RequestRequirements {
    pub scheme: Option<String>,
    pub scheme_not: Option<String>,
    pub host: Option<String>,
    pub host_not: Option<Vec<String>>,
    pub host_contains: Option<Vec<String>>,
    pub host_excludes: Option<Vec<String>>,
    pub host_prefix: Option<Vec<String>>,
    pub host_suffix: Option<Vec<String>>,
    pub host_prefix_not: Option<Vec<String>>,
    pub host_suffix_not: Option<Vec<String>>,
    pub host_matches: Option<Vec<HttpMockRegex>>,
    pub port: Option<u16>,
    pub port_not: Option<Vec<u16>>,
    pub method: Option<String>,
    pub method_not: Option<Vec<String>>,
    pub path: Option<String>,
    pub path_not: Option<Vec<String>>,
    pub path_includes: Option<Vec<String>>,
    pub path_excludes: Option<Vec<String>>,
    pub path_prefix: Option<Vec<String>>,
    pub path_suffix: Option<Vec<String>>,
    pub path_prefix_not: Option<Vec<String>>,
    pub path_suffix_not: Option<Vec<String>>,
    pub path_matches: Option<Vec<HttpMockRegex>>,
    pub query_param: Option<Vec<(String, String)>>,
    pub query_param_not: Option<Vec<(String, String)>>,
    pub query_param_exists: Option<Vec<String>>,
    pub query_param_missing: Option<Vec<String>>,
    pub query_param_includes: Option<Vec<(String, String)>>,
    pub query_param_excludes: Option<Vec<(String, String)>>,
    pub query_param_prefix: Option<Vec<(String, String)>>,
    pub query_param_suffix: Option<Vec<(String, String)>>,
    pub query_param_prefix_not: Option<Vec<(String, String)>>,
    pub query_param_suffix_not: Option<Vec<(String, String)>>,
    pub query_param_matches: Option<Vec<(HttpMockRegex, HttpMockRegex)>>,
    pub query_param_count: Option<Vec<(HttpMockRegex, HttpMockRegex, usize)>>,
    pub header: Option<Vec<(String, String)>>,
    pub header_not: Option<Vec<(String, String)>>,
    pub header_exists: Option<Vec<String>>,
    pub header_missing: Option<Vec<String>>,
    pub header_includes: Option<Vec<(String, String)>>,
    pub header_excludes: Option<Vec<(String, String)>>,
    pub header_prefix: Option<Vec<(String, String)>>,
    pub header_suffix: Option<Vec<(String, String)>>,
    pub header_prefix_not: Option<Vec<(String, String)>>,
    pub header_suffix_not: Option<Vec<(String, String)>>,
    pub header_matches: Option<Vec<(HttpMockRegex, HttpMockRegex)>>,
    pub header_count: Option<Vec<(HttpMockRegex, HttpMockRegex, usize)>>,
    pub cookie: Option<Vec<(String, String)>>,
    pub cookie_not: Option<Vec<(String, String)>>,
    pub cookie_exists: Option<Vec<String>>,
    pub cookie_missing: Option<Vec<String>>,
    pub cookie_includes: Option<Vec<(String, String)>>,
    pub cookie_excludes: Option<Vec<(String, String)>>,
    pub cookie_prefix: Option<Vec<(String, String)>>,
    pub cookie_suffix: Option<Vec<(String, String)>>,
    pub cookie_prefix_not: Option<Vec<(String, String)>>,
    pub cookie_suffix_not: Option<Vec<(String, String)>>,
    pub cookie_matches: Option<Vec<(HttpMockRegex, HttpMockRegex)>>,
    pub cookie_count: Option<Vec<(HttpMockRegex, HttpMockRegex, usize)>>,
    pub body: Option<HttpMockBytes>,
    pub body_not: Option<Vec<HttpMockBytes>>,
    pub body_includes: Option<Vec<HttpMockBytes>>,
    pub body_excludes: Option<Vec<HttpMockBytes>>,
    pub body_prefix: Option<Vec<HttpMockBytes>>,
    pub body_suffix: Option<Vec<HttpMockBytes>>,
    pub body_prefix_not: Option<Vec<HttpMockBytes>>,
    pub body_suffix_not: Option<Vec<HttpMockBytes>>,
    pub body_matches: Option<Vec<HttpMockRegex>>,
    pub json_body: Option<Value>,
    pub json_body_not: Option<Value>,
    pub json_body_includes: Option<Vec<Value>>,
    pub json_body_excludes: Option<Vec<Value>>,
    pub form_urlencoded_tuple: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_not: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_exists: Option<Vec<String>>,
    pub form_urlencoded_tuple_missing: Option<Vec<String>>,
    pub form_urlencoded_tuple_includes: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_excludes: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_prefix: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_suffix: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_prefix_not: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_suffix_not: Option<Vec<(String, String)>>,
    pub form_urlencoded_tuple_matches: Option<Vec<(HttpMockRegex, HttpMockRegex)>>,
    pub form_urlencoded_tuple_count: Option<Vec<(HttpMockRegex, HttpMockRegex, usize)>>,
    #[serde(skip)]
    pub is_true: Option<Vec<RequestPredicate>>,
    #[serde(skip)]
    pub is_false: Option<Vec<RequestPredicate>>,
}

/// A Request that is made to set a new mock.
#[derive(Serialize, Deserialize, Clone)]
pub struct MockDefinition {
    pub request: RequestRequirements,
    pub response: MockServerHttpResponse,
    /// The number of calls after which the mock stops matching requests, if any. The server
    /// validates it and moves it to [`ActiveMock::up_to_n_times`] when adding the mock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to_n_times: Option<usize>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ActiveMock {
    pub id: usize,
    pub call_counter: usize,
    pub definition: MockDefinition,
    pub is_static: bool,
    /// The validated limit on the number of calls the mock serves, if any. Clients use its
    /// presence to detect servers that do not support the limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to_n_times: Option<NonZero<usize>>,
}

impl ActiveMock {
    /// Returns whether the mock has served all the calls it is allowed to serve.
    pub fn is_exhausted(&self) -> bool {
        self.up_to_n_times.is_some_and(|limit| self.call_counter >= limit.get())
    }
}

/// A request to limit the number of calls an existing mock serves.
#[derive(Serialize, Deserialize, Clone)]
pub struct UpToNTimesConfig {
    pub up_to_n_times: usize,
}

#[cfg(feature = "proxy")]
#[derive(Serialize, Deserialize, Clone)]
pub struct ActiveForwardingRule {
    pub id: usize,
    pub config: ForwardingRuleConfig,
}

#[cfg(feature = "proxy")]
#[derive(Serialize, Deserialize, Clone)]
pub struct ActiveProxyRule {
    pub id: usize,
    pub config: ProxyRuleConfig,
}

#[cfg(feature = "record")]
#[derive(Serialize, Deserialize, Clone)]
pub struct ActiveRecording {
    pub id: usize,
    pub config: RecordingRuleConfig,
    pub mocks: Vec<MockDefinition>,
}

#[derive(Serialize, Deserialize)]
pub struct ClosestMatch {
    pub request: HttpMockRequest,
    pub request_index: usize,
    pub mismatches: Vec<Mismatch>,
}

#[derive(Serialize, Deserialize)]
pub struct ErrorResponse {
    pub message: String,
}

impl ErrorResponse {
    pub fn new<T>(message: &T) -> ErrorResponse
    where
        T: ToString,
    {
        ErrorResponse {
            message: message.to_string(),
        }
    }
}

// *************************************************************************************************
// Diff and Change correspond to difference::Changeset and Difference structs. They are duplicated
// here only for the reason to make them serializable/deserializable using serde.
// *************************************************************************************************
#[derive(PartialEq, Debug, Serialize, Deserialize)]
pub enum Diff {
    Same(String),
    Add(String),
    Rem(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiffResult {
    pub differences: Vec<Diff>,
    pub distance: f32,
    pub tokenizer: Tokenizer,
}

#[derive(PartialEq, Debug, Serialize, Deserialize, Clone, Copy)]
pub enum Tokenizer {
    Line,
    Word,
    Character,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KeyValueComparisonKeyValuePair {
    pub key: String,
    pub value: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KeyValueComparisonAttribute {
    pub operator: String,
    pub expected: String,
    pub actual: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct KeyValueComparison {
    pub key: Option<KeyValueComparisonAttribute>,
    pub value: Option<KeyValueComparisonAttribute>,
    pub expected_count: Option<usize>,
    pub actual_count: Option<usize>,
    pub all: Vec<KeyValueComparisonKeyValuePair>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FunctionComparison {
    pub index: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SingleValueComparison {
    pub operator: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Mismatch {
    pub entity: String,
    pub matcher_method: String,
    pub comparison: Option<SingleValueComparison>,
    pub key_value_comparison: Option<KeyValueComparison>,
    pub function_comparison: Option<FunctionComparison>,
    pub matching_strategy: Option<MatchingStrategy>,
    pub best_match: bool,
    pub diff: Option<DiffResult>,
}

// *************************************************************************************************
// Configs and Builders
// *************************************************************************************************

#[cfg(feature = "record")]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct RecordingRuleConfig {
    pub request_requirements: RequestRequirements,
    pub record_headers: Vec<String>,
    pub record_response_delays: bool,
    // If empty (the default), all response headers are kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub record_response_headers: Vec<String>,
}

#[cfg(feature = "proxy")]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ProxyRuleConfig {
    pub request_requirements: RequestRequirements,
    pub request_header: Vec<(String, String)>,
}

#[cfg(feature = "proxy")]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ForwardingRuleConfig {
    pub target_base_url: String,
    pub request_requirements: RequestRequirements,
    pub request_header: Vec<(String, String)>,
}

/// Represents an HTTP method.
#[derive(Serialize, Deserialize, Debug)]
#[non_exhaustive]
pub enum Method {
    GET,
    HEAD,
    POST,
    PUT,
    DELETE,
    CONNECT,
    OPTIONS,
    TRACE,
    PATCH,
    QUERY,
}

impl PartialEq<Method> for http::method::Method {
    fn eq(&self, other: &Method) -> bool {
        self.to_string().to_uppercase() == other.to_string().to_uppercase()
    }
}

impl FromStr for Method {
    type Err = String;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        match input.to_uppercase().as_str() {
            "GET" => Ok(Method::GET),
            "HEAD" => Ok(Method::HEAD),
            "POST" => Ok(Method::POST),
            "PUT" => Ok(Method::PUT),
            "DELETE" => Ok(Method::DELETE),
            "CONNECT" => Ok(Method::CONNECT),
            "OPTIONS" => Ok(Method::OPTIONS),
            "TRACE" => Ok(Method::TRACE),
            "PATCH" => Ok(Method::PATCH),
            "QUERY" => Ok(Method::QUERY),
            _ => Err(format!("Invalid HTTP method {input}")),
        }
    }
}

impl From<&str> for Method {
    fn from(value: &str) -> Self {
        value
            .parse()
            .unwrap_or_else(|error| panic!("Cannot parse HTTP method from string {value:?}: {error:?}"))
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(self, f)
    }
}
