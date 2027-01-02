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
    #[error("Cannot convert request to/from internal structure: {0}")]
    RequestConversion(String),
}

/// A general abstraction of an HTTP request of `httpmock`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct HttpMockRequest {
    scheme: String,
    uri: String,
    method: String,
    headers: Vec<(String, String)>,
    version: String,
    body: HttpMockBytes,
}

impl HttpMockRequest {
    pub(crate) fn new(
        scheme: String,
        uri: String,
        method: String,
        headers: Vec<(String, String)>,
        version: String,
        body: HttpMockBytes,
    ) -> Self {
        // TODO: Many fields from the struct are exposed as structures from http package to the user.
        //  These values here are also converted to these http crate structures every call.
        //  ==> Convert these values here into http crate structures and allow returning an error
        //      here instead of "unwrap" all the time later (see functions below).
        //      Convert into http crate structures once here and store the converted
        //          values in the struct instance here rather than only String values everywhere.
        //     This will require to make the HttpMockRequest serde compatible
        //     (http types are not serializable by default).
        Self {
            scheme,
            uri,
            method,
            headers,
            version,
            body,
        }
    }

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
        self.uri.parse().unwrap()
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
        let uri = self.uri();
        if let Some(scheme) = uri.scheme() {
            return scheme.to_string();
        }

        self.scheme.clone()
    }

    /// Returns the URI of the request as a string slice.
    ///
    /// # Attention
    ///
    /// - This method returns the full URI as a string slice.
    /// - The URI string returned by this method does not include the `Host` part. In HTTP/1.1,
    ///   the request line typically contains only the path and query, not the full URL with the host.
    /// - To retrieve the host, you should use the `host` method which extracts the `Host`
    ///   header (for HTTP/1.1) or the `:authority` pseudo-header (for HTTP/2 and HTTP/3).
    ///
    /// # Returns
    ///
    /// A string slice representing the full URI of the request.
    pub fn uri_str(&self) -> &str {
        self.uri.as_ref()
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
            .or_else(|| self.uri().authority().cloned())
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
            .or_else(|| self.uri().authority().and_then(|authority| authority.port_u16()))
            .unwrap_or_else(|| if self.scheme() == "https" { 443 } else { 80 })
    }

    // The Host header (HTTP/1.1) as an authority. HTTP/2 and HTTP/3 carry it in the URI instead.
    fn host_header(&self) -> Option<http::uri::Authority> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("host"))
            .and_then(|(_, host)| host.parse().ok())
    }

    pub fn method(&self) -> http::Method {
        http::Method::from_bytes(self.method.as_bytes()).unwrap()
    }

    pub fn method_str(&self) -> &str {
        self.method.as_ref()
    }

    pub fn headers(&self) -> http::HeaderMap<http::HeaderValue> {
        let mut header_map: http::HeaderMap<http::HeaderValue> = http::HeaderMap::new();
        for (key, value) in &self.headers {
            let header_name = http::HeaderName::from_bytes(key.as_bytes()).unwrap();
            let header_value = http::HeaderValue::from_str(value).unwrap();

            header_map.append(header_name, header_value);
        }

        header_map
    }

    pub fn headers_vec(&self) -> &Vec<(String, String)> {
        self.headers.as_ref()
    }

    pub fn query_params(&self) -> Vec<(String, String)> {
        form_urlencoded::parse(self.uri().query().unwrap_or("").as_bytes())
            .into_owned()
            .collect()
    }

    /// Converts this request to an HTTP request with a byte body.
    pub fn to_http_request(&self) -> http::Request<Bytes> {
        self.into()
    }

    pub fn query_param_length(&self) -> usize {
        form_urlencoded::parse(self.uri().query().unwrap_or("").as_bytes()).count()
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
        VERSION_NAMES
            .iter()
            .find(|(_, name)| *name == self.version)
            .map(|(version, _)| *version)
            // Attention: This scenario is highly unlikely, so we panic here for the users
            // convenience (user does not need to deal with errors for this reason alone).
            .unwrap_or_else(|| panic!("unknown HTTP version: {:?}", self.version))
    }

    pub fn version_ref(&self) -> &str {
        self.version.as_ref()
    }

    #[cfg(feature = "cookies")]
    pub(crate) fn cookies(&self) -> Vec<(String, String)> {
        self.headers().typed_get::<Cookie>().map_or_else(Vec::new, |cookie| {
            cookie
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect()
        })
    }
}

// How a request stores its HTTP version. These are the names `http` prints with `Debug`, which
// the strings came from before, so serialized requests keep the same format.
const VERSION_NAMES: [(http::Version, &str); 5] = [
    (http::Version::HTTP_09, "HTTP/0.9"),
    (http::Version::HTTP_10, "HTTP/1.0"),
    (http::Version::HTTP_11, "HTTP/1.1"),
    (http::Version::HTTP_2, "HTTP/2.0"),
    (http::Version::HTTP_3, "HTTP/3.0"),
];

fn version_name(version: http::Version) -> String {
    VERSION_NAMES
        .iter()
        .find(|(known, _)| *known == version)
        .map_or_else(|| format!("{version:?}"), |(_, name)| name.to_string())
}

fn http_headers_to_vec<T>(req: &http::Request<T>) -> Result<Vec<(String, String)>, Error> {
    req.headers()
        .iter()
        .map(|(name, value)| {
            // Attempt to convert the HeaderValue to a &str, returning an error if it fails.
            let value_str = value.to_str().map_err(|e| Error::RequestConversion(e.to_string()))?;
            Ok((name.as_str().to_string(), value_str.to_string()))
        })
        .collect()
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
        let headers = http_headers_to_vec(value)?;

        let body = value.body().clone().into();

        Ok(HttpMockRequest::new(
            request_scheme(value),
            value.uri().to_string(),
            value.method().to_string(),
            headers,
            version_name(value.version()),
            body,
        ))
    }
}

impl<B> From<http::Request<B>> for HttpMockRequest
where
    B: Into<HttpMockBytes>,
{
    fn from(req: http::Request<B>) -> Self {
        let scheme = request_scheme(&req);
        let headers = http_headers_to_vec(&req).expect("invalid headers in http::Request");
        let (parts, body) = req.into_parts();

        HttpMockRequest::new(
            scheme,
            parts.uri.to_string(),
            parts.method.to_string(),
            headers,
            version_name(parts.version),
            body.into(),
        )
    }
}

impl From<&HttpMockRequest> for http::Request<Bytes> {
    fn from(req: &HttpMockRequest) -> Self {
        let mut builder = http::Request::builder()
            .method(req.method())
            .uri(req.uri())
            .version(req.version());

        for (k, v) in req.headers() {
            builder = builder.header(k.map_or(String::new(), |v| v.to_string()), v)
        }

        builder
            .body(req.body().to_bytes())
            .expect("failed to convert HttpMockRequest into http::Request<Bytes>")
    }
}

impl From<&HttpMockRequest> for http::Request<String> {
    fn from(req: &HttpMockRequest) -> Self {
        let mut builder = http::Request::builder()
            .method(req.method())
            .uri(req.uri())
            .version(req.version());

        for (k, v) in req.headers() {
            builder = builder.header(k.map_or(String::new(), |v| v.to_string()), v)
        }

        let body = String::from_utf8(req.body_vec()).expect("request body is not valid UTF-8");
        builder
            .body(body)
            .expect("failed to convert HttpMockRequest into http::Request<String>")
    }
}

impl From<&HttpMockRequest> for http::Request<()> {
    fn from(req: &HttpMockRequest) -> Self {
        let mut builder = http::Request::builder()
            .method(req.method())
            .uri(req.uri())
            .version(req.version());

        for (k, v) in req.headers() {
            builder = builder.header(k.map_or(String::new(), |v| v.to_string()), v)
        }

        builder
            .body(())
            .expect("failed to convert HttpMockRequest into http::Request<()>")
    }
}

/// A complete response returned by a dynamic responder.
#[derive(Debug, Clone)]
pub struct HttpMockResponse(http::Response<HttpMockBytes>);

impl HttpMockResponse {
    /// Creates a response builder with status 200, no headers, and an empty body.
    pub fn builder() -> HttpMockResponseBuilder {
        HttpMockResponseBuilder::default()
    }

    /// Returns the response status.
    pub fn status(&self) -> http::StatusCode {
        self.0.status()
    }

    /// Returns the response headers.
    pub fn headers(&self) -> &http::HeaderMap {
        self.0.headers()
    }

    /// Returns the response body.
    pub fn body(&self) -> &[u8] {
        self.0.body().as_ref()
    }

    /// Converts this response to an HTTP response with a byte body.
    ///
    /// # Example
    /// ```
    /// use httpmock::HttpMockResponse;
    ///
    /// let response = HttpMockResponse::builder().status(200).body("hello").build();
    /// let http_response = response.to_http_response();
    /// assert_eq!(http_response.status(), 200);
    /// assert_eq!(http_response.body().as_ref(), b"hello");
    /// ```
    pub fn to_http_response(&self) -> http::Response<Bytes> {
        self.clone().into()
    }
}

impl From<HttpMockResponse> for http::Response<Bytes> {
    fn from(response: HttpMockResponse) -> Self {
        response.0.map(Into::into)
    }
}

impl<B> From<http::Response<B>> for HttpMockResponse
where
    B: Into<HttpMockBytes>,
{
    fn from(response: http::Response<B>) -> Self {
        Self(response.map(Into::into))
    }
}

impl From<&HttpMockResponse> for http::Response<Bytes> {
    fn from(response: &HttpMockResponse) -> Self {
        response.clone().into()
    }
}

impl<B> From<&http::Response<B>> for HttpMockResponse
where
    B: Clone + Into<HttpMockBytes>,
{
    fn from(response: &http::Response<B>) -> Self {
        let mut copy = http::Response::new(response.body().clone().into());
        *copy.status_mut() = response.status();
        *copy.version_mut() = response.version();
        *copy.headers_mut() = response.headers().clone();
        Self(copy)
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
        assert_eq!(response.body(), b"response");
    }

    #[test]
    fn borrowed_message_conversions_still_accept_clone_bodies() {
        let mut request = http::Request::new(Vec::from(b"request"));
        request.extensions_mut().insert(RequestMetadata::new("http"));
        let request = HttpMockRequest::try_from(&request).unwrap();

        let response = http::Response::new(Vec::from(b"response"));
        let response = HttpMockResponse::from(&response);

        assert_eq!(request.body().as_ref(), b"request");
        assert_eq!(response.body(), b"response");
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
    fn response_conversions_keep_non_ascii_header_values() {
        let response = http::Response::builder()
            .header("x-name", http::HeaderValue::from_bytes("Jürgen".as_bytes()).unwrap())
            .body(())
            .unwrap();

        for mock_response in [HttpMockResponse::from(&response), response.into()] {
            let response = http::Response::<Bytes>::from(mock_response);
            assert_eq!(response.headers()["x-name"].as_bytes(), "Jürgen".as_bytes());
        }
    }

    #[test]
    fn unit_is_an_empty_http_body() {
        let response: HttpMockResponse = http::Response::new(()).into();

        assert!(response.body().is_empty());
    }
}

#[cfg(test)]
mod host_tests {
    use super::*;

    fn request_to(host: &str) -> HttpMockRequest {
        HttpMockRequest::new(
            "http".to_string(),
            format!("http://{host}/"),
            "GET".to_string(),
            vec![("host".to_string(), host.to_string())],
            "HTTP/1.1".to_string(),
            HttpMockBytes::from(""),
        )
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

#[cfg(test)]
mod http_response_tests {
    use super::*;

    #[test]
    fn builder_produces_a_complete_response_by_default() {
        let response = HttpMockResponse::builder().build();

        assert_eq!(response.status(), http::StatusCode::OK);
        assert!(response.headers().is_empty());
        assert!(response.body().is_empty());
    }

    #[test]
    fn builder_appends_and_replaces_typed_headers() {
        let response = HttpMockResponse::builder()
            .header(
                http::HeaderName::from_static("x-repeated"),
                http::HeaderValue::from_static("one"),
            )
            .header(
                http::HeaderName::from_static("x-repeated"),
                http::HeaderValue::from_static("two"),
            )
            .build();
        assert_eq!(response.headers().get_all("x-repeated").iter().count(), 2);

        let mut headers = http::HeaderMap::new();
        headers.insert("x-replacement", http::HeaderValue::from_static("value"));
        let response = HttpMockResponse::builder().headers(&headers).build();
        assert_eq!(response.headers(), &headers);
    }

    #[test]
    fn builder_accepts_08_arguments() {
        let response = HttpMockResponse::builder()
            .status(201)
            .header("x-single", "one")
            .body("ignored")
            .no_body()
            .build();
        assert_eq!(response.status(), http::StatusCode::CREATED);
        assert_eq!(response.headers()["x-single"], "one");
        assert!(response.body().is_empty());

        let response = HttpMockResponseBuilder::new()
            .headers(vec![
                ("x-a".to_string(), "1".to_string()),
                ("x-b".to_string(), "2".to_string()),
            ])
            .build();
        assert_eq!(response.headers().len(), 2);

        let borrowed: http::Response<Bytes> = (&response).into();
        assert_eq!(borrowed.headers()["x-b"], "2");
        assert_eq!(response.to_http_response().headers()["x-a"], "1");
        let source = http::Response::new(Bytes::from_static(b"body"));
        assert_eq!(HttpMockResponse::from(&source).body(), b"body");
    }

    #[test]
    fn builder_accepts_non_ascii_header_values() {
        let response = HttpMockResponse::builder()
            .header("x-name", "Jürgen")
            .header("x-binary", [0x80])
            .build();
        assert_eq!(response.headers()["x-name"].as_bytes(), "Jürgen".as_bytes());
        assert_eq!(response.headers()["x-binary"].as_bytes(), [0x80]);
    }

    #[test]
    #[should_panic(expected = "invalid response header value")]
    fn builder_panics_on_invalid_header_value() {
        drop(HttpMockResponse::builder().header("x-name", "a\nb"));
    }

    #[test]
    #[should_panic(expected = "invalid response status")]
    fn builder_panics_on_invalid_status() {
        drop(HttpMockResponse::builder().status(1000));
    }

    #[test]
    #[should_panic(expected = "invalid response header name")]
    fn builder_panics_on_invalid_header_name() {
        drop(HttpMockResponse::builder().header("bad header", "value"));
    }

    #[test]
    fn unit_body_produces_an_empty_response() {
        let response: HttpMockResponse = http::Response::new(()).into();

        assert!(response.body().is_empty());
    }

    #[test]
    fn typed_response_conversion_preserves_parts() {
        #[derive(Clone, Debug, PartialEq)]
        struct Extension(&'static str);

        let mut response = http::Response::builder()
            .status(http::StatusCode::CREATED)
            .version(http::Version::HTTP_2)
            .body(Bytes::from_static(b"response"))
            .unwrap();
        response
            .headers_mut()
            .insert("x-binary", http::HeaderValue::from_bytes(&[0x80]).unwrap());
        response.extensions_mut().insert(Extension("preserved"));

        let response: HttpMockResponse = response.into();
        let response: http::Response<Bytes> = response.into();

        assert_eq!(response.status(), http::StatusCode::CREATED);
        assert_eq!(response.version(), http::Version::HTTP_2);
        assert_eq!(response.headers()["x-binary"].as_bytes(), &[0x80]);
        assert_eq!(response.body(), &Bytes::from_static(b"response"));
        assert_eq!(response.extensions().get::<Extension>(), Some(&Extension("preserved")));
    }
}

#[derive(Debug, Clone)]
pub struct HttpMockResponseBuilder(http::Response<HttpMockBytes>);

impl Default for HttpMockResponseBuilder {
    fn default() -> Self {
        Self(http::Response::new(Bytes::new().into()))
    }
}

impl HttpMockResponseBuilder {
    /// Creates a builder with status 200, no headers, and an empty body.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the HTTP status from a `StatusCode` or a `u16` such as 200 or 404.
    ///
    /// # Panics
    /// Panics if `status` is not a valid status code.
    #[track_caller]
    pub fn status<S>(mut self, status: S) -> Self
    where
        S: TryInto<http::StatusCode>,
        S::Error: Debug,
    {
        *self.0.status_mut() = status.try_into().expect("invalid response status");
        self
    }

    /// Appends a header. Existing values with the same name are preserved.
    ///
    /// # Panics
    /// Panics if `name` or `value` is not a valid header name or value.
    #[track_caller]
    pub fn header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<http::HeaderName>,
        K::Error: Debug,
        V: AsRef<[u8]>,
    {
        let (name, value) = response_header(name, value);
        self.0.headers_mut().append(name, value);
        self
    }

    /// Replaces all response headers.
    ///
    /// # Panics
    /// Panics if a name or value is not a valid header name or value.
    #[track_caller]
    pub fn headers<I, K, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: TryInto<http::HeaderName>,
        K::Error: Debug,
        V: AsRef<[u8]>,
    {
        let mut header_map = http::HeaderMap::new();
        for (name, value) in headers {
            let (name, value) = response_header(name, value);
            header_map.append(name, value);
        }
        *self.0.headers_mut() = header_map;
        self
    }

    /// Sets the response body.
    pub fn body<B>(mut self, body: B) -> Self
    where
        B: Into<HttpMockBytes>,
    {
        *self.0.body_mut() = body.into();
        self
    }

    /// Clears the body.
    pub fn no_body(mut self) -> Self {
        *self.0.body_mut() = Bytes::new().into();
        self
    }

    /// Builds the response.
    pub fn build(self) -> HttpMockResponse {
        HttpMockResponse(self.0)
    }
}

#[track_caller]
fn response_header<K, V>(name: K, value: V) -> (http::HeaderName, http::HeaderValue)
where
    K: TryInto<http::HeaderName>,
    K::Error: Debug,
    V: AsRef<[u8]>,
{
    (
        name.try_into().expect("invalid response header name"),
        http::HeaderValue::from_bytes(value.as_ref()).expect("invalid response header value"),
    )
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
