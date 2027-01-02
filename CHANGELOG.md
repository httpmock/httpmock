# Changelog

## Unreleased

### Breaking changes

- `MockServer::forward_to` and `MockServer::proxy`, and their async variants, now panic when the
  rule is invalid, instead of the matching requests failing later. This applies to forwarding
  targets that can't be parsed, have no host or use a scheme other than `http` or `https`, and to
  invalid header names and values. A target without a scheme, like `localhost:8080`, still uses
  `http` ([#260](https://github.com/httpmock/httpmock/pull/260)).

- `MockServer::mock` and its async variant now panic when the response has an invalid status, header
  name or header value, instead of the matching requests getting a 500. Mock files and recordings
  with such a response are rejected when they are loaded.

- `QUERY` requests can now be matched. `Method` has the new `QUERY` variant and is now
  `#[non_exhaustive]`, so a `match` on it needs a wildcard arm, and methods added later
  won't break matches again ([#358](https://github.com/httpmock/httpmock/pull/358)).

- The deprecated `remote-https` feature was removed. Use `proxy` instead, which is all it enabled
  since 0.9.1.

- An unquoted `~`, `null` or empty value in a mock file is now an error where text is expected, like
  a header value, as announced in 0.9.2. Quote it instead, for example `value: ""` for an empty
  header.

- `HttpMockResponse` now wraps an `http::Response`
  ([#274](https://github.com/httpmock/httpmock/pull/274)). The `status`, `headers` and `body` fields
  are now methods that return a `StatusCode`, a `&HeaderMap` and a `&[u8]`, and the type no longer
  implements `Serialize` and `Deserialize`. Its builder panics on an invalid status, header name or
  header value, instead of the request getting a 500 later. The status is 200 if none is set.

- Converting between `HttpMockResponse` and `http::Response` can no longer fail, so
  `to_http_response` returns the response directly. Calls to `try_from` still compile
  ([#274](https://github.com/httpmock/httpmock/pull/274)).

## Version 0.9.2

### Changes

- Mock files and recordings with more than 1024 YAML documents can be read again, which failed
  since 0.9.1 ([#368](https://github.com/httpmock/httpmock/issues/368)) (thanks
  [@bourumir-wyngs](https://github.com/bourumir-wyngs)).

- Unquoted values like `01234`, `1_000` or `0XFF` in a `json_body` mapping stay strings again, and
  a `!!binary` tag on `body_base64` works again, like in 0.9.0
  ([#369](https://github.com/httpmock/httpmock/issues/369)) (thanks
  [@bourumir-wyngs](https://github.com/bourumir-wyngs)).

- An unquoted `~`, `null` or empty value where text is expected, like a header value, is read as
  that text again. This is deprecated and will be an error in 0.10, so quote the value, for example
  `value: ""` for an empty header.

## Version 0.9.1

### Changes

- The `remote-https` feature is deprecated and will be removed in 0.10. It now just enables
  `proxy`, which brings the HTTPS client for upstream requests itself. The client for remote mock
  servers never used HTTPS, so nothing changes there. The `https` feature no longer pulls in
  hyper-rustls, which only the client needs.

- The `record` feature now reads and writes YAML with
  [serde-saphyr](https://github.com/bourumir-wyngs/serde-saphyr) instead of the deprecated
  `serde_yaml`, which raises the minimum supported Rust version to 1.89. Mock files and
  recordings are read as before, except that empty YAML documents are now skipped instead of
  failing, a `~` where text is expected (like a header value) is now an error instead of the
  string `~`, and an unquoted value with a leading zero in a `json_body` mapping, like
  `zip: 01234`, becomes a number, so quote it to keep it a string.

- TLS now uses aws-lc-rs instead of ring, which is also what rustls, hyper-rustls and reqwest
  use by default ([#293](https://github.com/httpmock/httpmock/issues/293)). A test build that
  already uses one of them no longer compiles both backends. A crypto provider the application
  installed is still used when there is one, and httpmock no longer installs a process-wide
  default itself, so `CryptoProvider::install_default` also works after a mock server started.
  If your own code relies on rustls picking ring from its crate features, install it as the
  default in your tests with `rustls::crypto::ring::default_provider().install_default()`.

- A CA certificate or key passed to `https_ca_key_pair` or `https_ca_key_pair_files` that can't
  be parsed now fails when the server is built, instead of panicking on the first HTTPS request.

- Recording rules can limit which response headers end up in recorded mocks with
  `record_response_header` and `record_response_headers`
  ([#207](https://github.com/httpmock/httpmock/pull/207)). Without them, all response headers
  are kept as before. A remote server older than this release ignores the setting and keeps
  all headers.

- The server's request handling is now sans-IO: the handler decides what to do with a request
  and returns it as an action, and only the transport sleeps, sends forwarded and proxied
  requests upstream and records the outcome. The one observable difference is that a
  `respond_with` closure now runs before the mock's configured delay instead of after it, and
  its own runtime no longer counts towards the delay a recording stores for the response.

### Bug fixes

- `cookie_prefix_not`, `cookie_suffix_not` and `form_urlencoded_tuple_prefix_not` compared names
  case-insensitively, unlike every other cookie and form matcher, so a cookie or form field whose
  name only differed in case could make the mock fail.

- `header_matches` lowercased the header name pattern before compiling it, which turned escapes
  like `\D` into `\d`. The pattern is now used as written and still ignores case.

- `HttpMockRequest::host()` and `port()` read IPv6 `Host` headers like `[::1]:5050` correctly.
  The host keeps its brackets.

- Converting an `http::Request` that didn't come from the mock server into an `HttpMockRequest`
  no longer panics. The scheme is taken from the URI, or is `http` when the URI has none.

- Subfolders of the static mock directory are skipped instead of keeping the server from starting,
  so files used by `body_from_file` can live in one.

- `httpmock --version` prints the crate version instead of `0.6`.

- Requests without a `Host` header are answered with 400 instead of 500.

- A host name no certificate can be generated for now ends the TLS handshake with an error
  instead of a panic in the server.

## Version 0.9.0

The crate was upgraded to the Rust 2024 edition. The minimum supported Rust version
remains 1.88.

### Breaking changes

- `server::matchers` is now crate-private
  ([#312](https://github.com/httpmock/httpmock/pull/312)). Its matcher, comparator and reader
  types are implementation details rather than a supported extension API; there is no
  replacement public path. Custom predicates remain possible with `When::is_true`.
- The body helpers `is_blank`, `contains_str`, `contains_slice` and `contains_vec`
  were removed ([#246](https://github.com/httpmock/httpmock/pull/246)). Use
  `request.body_string().contains("..")`, which also works inside `respond_with`, or
  `request.body_ref().windows(n).any(|w| w == b"..")` with a non-empty needle, and
  `When::body_includes` when matching.
- `HttpMockRequest::query_params_map()` was removed
  ([#246](https://github.com/httpmock/httpmock/pull/246)). Collect `query_params()` instead:
  `let params: HashMap<String, String> = request.query_params().into_iter().collect();`
  keeps the last value for duplicate keys, as the removed method did. `query_params()` has
  returned `Vec<(String, String)>` since 0.8.2.
- The `MockExt` trait was removed and `Mock`'s public `id` field is now private
  ([#285](https://github.com/httpmock/httpmock/pull/285)). Remove `MockExt` imports and
  replace direct `mock.id` field access with `mock.id()`. `Mock::new(id, &server)` is
  unchanged.
- The mock server only accepts cleartext HTTP/2 connections (prior knowledge, as gRPC clients
  send it) when the `http2` cargo feature is enabled
  ([#297](https://github.com/httpmock/httpmock/pull/297)). Previously this worked without the
  feature. It fails at runtime, not at compile time: the client sees the connection closed
  after the preface and the server logs "invalid HTTP version parsed (found HTTP2 preface)".
  Enable `http2` to keep serving such clients; `standalone` and the Docker image already
  include it. HTTPS via ALPN is unaffected, as `h2` was already only offered with the feature
  enabled. The crate also no longer enables `tokio/signal` or `hyper/http2` for other crates
  in the build, so a crate that relied on that has to enable them itself.
- `server::state::MockServerState` and `server::state::HttpMockStateManager` are now
  crate-private ([#289](https://github.com/httpmock/httpmock/pull/289),
  [#326](https://github.com/httpmock/httpmock/pull/326)). Neither could be used from outside
  the crate beyond constructing it; code using the `MockServer` API is unaffected.
- The empty `experimental` Cargo feature was removed
  ([#316](https://github.com/httpmock/httpmock/pull/316)). Remove it from your dependency's
  feature list; it did not enable any functionality.
- The Docker image now uses a slim Debian runtime without the Rust toolchain or source tree
  ([#202](https://github.com/httpmock/httpmock/issues/202),
  [1231c63](https://github.com/httpmock/httpmock/commit/1231c63)). `curl` and `wget` are no
  longer installed, so healthchecks that call them need another probe: an `httpGet` probe
  against `/__httpmock__/ping`, or from inside the container
  `bash -c 'exec 3<>/dev/tcp/127.0.0.1/5050'`. The CA files are no longer in the image either;
  use `certs/ca.pem` from the repository or `server::DEFAULT_CA_CERTIFICATE`. The executable
  is now at `/usr/local/bin/httpmock`, with a compatibility symlink at
  `/usr/local/cargo/bin/httpmock` so existing absolute paths continue to work.
- The `tls-detect` cargo feature was removed
  ([#333](https://github.com/httpmock/httpmock/pull/333)). It only enabled an internal
  dependency that `https` already pulled in; remove it from your feature list.
- Optional dependencies no longer double as cargo features: `clap`, `colored`, `headers`,
  `hyper-rustls`, `if-addrs`, `rcgen`, `rustls`, `rustls-pki-types`, `serde_yaml`,
  `tokio-rustls` and `tracing-subscriber` are enabled through the documented features only.
  Replace any of these names in your feature list with the feature that needs them, such as
  `https` or `standalone`.
- `RecordingRuleBuilder::config` is now private
  ([#322](https://github.com/httpmock/httpmock/pull/322)). Its type could only be used through
  type inference; configure recordings through the builder's methods.

#### Upgrading from 0.8

Most code needs no changes. Remove `MockExt` imports and use `mock.id()` to read a mock's
ID. Replace `body().is_blank()` with `body_string().trim().is_empty()` and
`body().contains_str("x")` with `body_string().contains("x")`. Replace `query_params_map()`
with `query_params().into_iter().collect::<HashMap<_, _>>()`.

Direct imports from `server::matchers` must be removed; use the `When` API to configure
matchers instead.

Tests whose clients speak cleartext HTTP/2 to the mock server additionally need the `http2`
feature.

The methods deprecated since 0.8.0 (`Mock::hits`, `hits_async`, `assert_hits`,
`assert_hits_async` and `When::matches`) are still available and will be removed in 1.0.

### Improvements

- [#326](https://github.com/httpmock/httpmock/pull/326): Add `HttpMockResponse::to_http_response()`
  for converting to an HTTP response with a byte body. The method borrows the response and
  returns any conversion error.
- [#108](https://github.com/httpmock/httpmock/pull/108): Mocks can be limited to a number of
  calls with `Then::up_to_n_times`, `Mock::up_to_n_times` or `Mock::up_to_n_times_async`,
  after which they stop matching requests. Static mock YAML files support the same limit as
  `up_to_n_times` under `then`. `MockServer::reset()`, which `start()` and `connect()` call,
  now also resets the call counters of static YAML mocks. (resolves
  [#96](https://github.com/httpmock/httpmock/issues/96))
  (thanks [@wfchandler](https://github.com/wfchandler))
- Async mock, forwarding, proxy and recording setup futures implement `Send` when their
  inputs do, allowing registration inside `tokio::spawn`
  ([#325](https://github.com/httpmock/httpmock/pull/325)).
- `When`, `Then` and the forwarding, proxy and recording rule builders are now `Send` and
  `Sync` ([#322](https://github.com/httpmock/httpmock/pull/322)).
- [#297](https://github.com/httpmock/httpmock/pull/297): httpmock's own dependency tree is about
  30% smaller (74 to 52 crates without default features, 86 to 64 with them), resolving
  [#46](https://github.com/httpmock/httpmock/issues/46)
- [#333](https://github.com/httpmock/httpmock/pull/333): `async-trait` and `tls-detect` are no
  longer dependencies. The server now tells TLS and plain HTTP connections apart by the first
  byte the client sends.
- [#275](https://github.com/httpmock/httpmock/pull/275): Owned HTTP request and response
  conversions avoid unnecessary body clones.
- [#299](https://github.com/httpmock/httpmock/pull/299): Static mock YAML files now support
  `json_body` and `body_from_file` (resolves issues
  [#118](https://github.com/httpmock/httpmock/issues/118) and
  [#185](https://github.com/httpmock/httpmock/issues/185))
- [#251](https://github.com/httpmock/httpmock/pull/251): The default CA certificate and key are
  exposed for testing as `server::DEFAULT_CA_CERTIFICATE` and `server::DEFAULT_CA_PRIVATE_KEY`
  (`https` feature) (thanks [@ErikMcClure](https://github.com/ErikMcClure))
- [#298](https://github.com/httpmock/httpmock/pull/298): The case-sensitive body matching
  introduced in v0.8.0 is now documented

### Bug fixes

- `HttpMockServerBuilder::build()` returns an error instead of panicking when the directory
  of static mock files cannot be listed, and the YAML and file error messages were reworded
  ([904fc03](https://github.com/httpmock/httpmock/commit/904fc03))
- Two error messages of the admin API changed: static mocks now report "cannot be modified or
  deleted" and failed state operations "state operation failed: ...". Only clients that match
  on the response body of a failed request can notice
- The `http2` feature now also enables HTTP/2 in the HTTPS client, so `remote`, `https` and
  `http2` compile together without `remote-https`
- [#229](https://github.com/httpmock/httpmock/pull/229): The `https` feature builds correctly
  again (hyper-rustls/ring is enabled) (thanks [@danieleades](https://github.com/danieleades))
- [#242](https://github.com/httpmock/httpmock/pull/242),
  [#326](https://github.com/httpmock/httpmock/pull/326): Server TLS falls back to ring when no
  rustls crypto provider is installed, instead of panicking when several providers are compiled
  in (thanks [@danieleades](https://github.com/danieleades))
- [#243](https://github.com/httpmock/httpmock/pull/243): `DELETE /recordings/:id` now deletes
  recordings instead of proxy rules (thanks [@danieleades](https://github.com/danieleades))
- [#245](https://github.com/httpmock/httpmock/pull/245): The configured `history_limit` is
  honored instead of a hardcoded cap (thanks [@danieleades](https://github.com/danieleades))
- The `*_prefix` and `*_suffix` matchers no longer panic with a char-boundary error when
  building a mismatch report for a request value containing multi-byte UTF-8 characters
- [#315](https://github.com/httpmock/httpmock/pull/315): Mismatch reports print request and mock
  values containing tab characters (e.g. TSV bodies) verbatim instead of re-aligning them into
  columns
- [#318](https://github.com/httpmock/httpmock/pull/318): `Recording::save` and `save_to` no longer
  overwrite a recording saved under the same scenario name in the same second; the second file
  gets a counter suffix
  (`<scenario>_<timestamp>_1.yaml`)

### Internal improvements and CI

- `[lints.rust]` in `Cargo.toml` denies warnings, replacing the old `#![allow(warnings)]`.
  Cargo caps lints for registry and git dependencies, but a path dependency on httpmock builds
  with them on; use `--cap-lints warn` there if a newer compiler adds a warning
- [#210](https://github.com/httpmock/httpmock/pull/210): "style: remove unused imports" (thanks [@danieleades](https://github.com/danieleades))
- [#216](https://github.com/httpmock/httpmock/pull/216): "address some more warnings" (thanks [@danieleades](https://github.com/danieleades))
- [#217](https://github.com/httpmock/httpmock/pull/217): "update deprecated methods" (thanks [@danieleades](https://github.com/danieleades))
- [#230](https://github.com/httpmock/httpmock/pull/230): "ci: restructure pipelines into fast, deep, and platform lanes" (thanks [@danieleades](https://github.com/danieleades))
- [#231](https://github.com/httpmock/httpmock/pull/231): "ci: add a dedicated MSRV job and drop rust-toolchain.toml" (thanks [@danieleades](https://github.com/danieleades))
- [#232](https://github.com/httpmock/httpmock/pull/232): "chore: extend deny.toml license policy for the all-features graph" (thanks [@danieleades](https://github.com/danieleades))
- [#233](https://github.com/httpmock/httpmock/pull/233): "ci: run clippy and rustfmt on a pinned nightly toolchain" (thanks [@danieleades](https://github.com/danieleades))
- [#238](https://github.com/httpmock/httpmock/pull/238): "style: re-enable clippy linting and gate clippy::all" (thanks [@danieleades](https://github.com/danieleades))
- [#241](https://github.com/httpmock/httpmock/pull/241): "style: enforce clippy::to_string_in_format_args" (thanks [@danieleades](https://github.com/danieleades))
- [#244](https://github.com/httpmock/httpmock/pull/244): "refactor: replace crossbeam-utils parker with std thread park/unpark" (thanks [@danieleades](https://github.com/danieleades))
- [#246](https://github.com/httpmock/httpmock/pull/246): "refactor: remove dead code and drop the url dependency" (thanks [@danieleades](https://github.com/danieleades))
- [#247](https://github.com/httpmock/httpmock/pull/247): "refactor: derive Default for RequestRequirements" (thanks [@danieleades](https://github.com/danieleades))
- [#248](https://github.com/httpmock/httpmock/pull/248): "refactor: deduplicate remote adapter request handling" (thanks [@danieleades](https://github.com/danieleades))
- [#249](https://github.com/httpmock/httpmock/pull/249): "refactor: deduplicate matcher comparison logic" (thanks [@danieleades](https://github.com/danieleades))
- [#250](https://github.com/httpmock/httpmock/pull/250): "refactor: deduplicate list-append builder boilerplate in spec.rs" (thanks [@danieleades](https://github.com/danieleades))
- [#258](https://github.com/httpmock/httpmock/pull/258): "Fix CI failures on master" (thanks [@danieleades](https://github.com/danieleades))
- [#261](https://github.com/httpmock/httpmock/pull/261): "refactor: remove redundant data constructors" (thanks [@danieleades](https://github.com/danieleades))
- [#263](https://github.com/httpmock/httpmock/pull/263): "style: enforce clippy::ptr_arg" (thanks [@danieleades](https://github.com/danieleades))
- [#266](https://github.com/httpmock/httpmock/pull/266): "style: enforce clippy::new_without_default" (thanks [@danieleades](https://github.com/danieleades))
- [#268](https://github.com/httpmock/httpmock/pull/268): "style: enforce clippy::doc_overindented_list_items" (thanks [@danieleades](https://github.com/danieleades))
- [#271](https://github.com/httpmock/httpmock/pull/271): "Fix for code scanning alert no. 22: Workflow does not contain permissions"
- [#282](https://github.com/httpmock/httpmock/pull/282): "style: enforce satisfied lints" (thanks [@danieleades](https://github.com/danieleades))
- [#283](https://github.com/httpmock/httpmock/pull/283): "style: enforce clippy::type_complexity" (thanks [@danieleades](https://github.com/danieleades))
- [#284](https://github.com/httpmock/httpmock/pull/284): "style: enforce clippy::module_inception" (thanks [@danieleades](https://github.com/danieleades))
- [#286](https://github.com/httpmock/httpmock/pull/286): "style: simplify internal error variants" (thanks [@danieleades](https://github.com/danieleades))
- [#287](https://github.com/httpmock/httpmock/pull/287): "style: enforce unused_variables" (thanks [@danieleades](https://github.com/danieleades))
- [#288](https://github.com/httpmock/httpmock/pull/288): "style: enforce unused_imports" (thanks [@danieleades](https://github.com/danieleades))
- [#289](https://github.com/httpmock/httpmock/pull/289): "breaking: remove the Handler and StateManager traits" (server internals; the `MockServerState` removal is listed under breaking changes) (thanks [@danieleades](https://github.com/danieleades))
- [#290](https://github.com/httpmock/httpmock/pull/290): "refactor: align matcher names and regex argument order" (thanks [@danieleades](https://github.com/danieleades))
- [#291](https://github.com/httpmock/httpmock/pull/291): "Remove unused code lint from allow list" (thanks [@danieleades](https://github.com/danieleades))
- [#300](https://github.com/httpmock/httpmock/pull/300): "ci: deploy docs website on release instead of every master push"
- [#301](https://github.com/httpmock/httpmock/pull/301): "chore: prepare 0.9.0 release"
- [#304](https://github.com/httpmock/httpmock/pull/304): "style: enable clippy::redundant_clone lint" (thanks [@danieleades](https://github.com/danieleades))
- [#305](https://github.com/httpmock/httpmock/pull/305): "ci: check for rustdoc warnings" (thanks [@danieleades](https://github.com/danieleades))
- [#311](https://github.com/httpmock/httpmock/pull/311): "refactor: use named module files in src" (thanks [@danieleades](https://github.com/danieleades))
- [#312](https://github.com/httpmock/httpmock/pull/312): "breaking: make matcher and backend internals private" (thanks [@danieleades](https://github.com/danieleades))
- [#315](https://github.com/httpmock/httpmock/pull/315): "refactor: drop the tab writer from mismatch output"
- [#316](https://github.com/httpmock/httpmock/pull/316): "chore: remove redundant imports, extern crates and the experimental feature"
- [#317](https://github.com/httpmock/httpmock/pull/317): "chore(tools): drop the unused httpmock dependency"
- [#328](https://github.com/httpmock/httpmock/pull/328): "Add Claude Code GitHub Workflow"
- [#329](https://github.com/httpmock/httpmock/pull/329): "Handle fork PRs in the Claude workflows"
- [#331](https://github.com/httpmock/httpmock/pull/331): "Fix error message of local verify"

### Dependency updates

- [#212](https://github.com/httpmock/httpmock/pull/212): "Bump the npm_and_yarn group across 1 directory with 16 updates"
- [#221](https://github.com/httpmock/httpmock/pull/221): "ci(deps): bump docker/build-push-action from 6 to 7"
- [#222](https://github.com/httpmock/httpmock/pull/222): "ci(deps): bump docker/login-action from 3 to 4"
- [#223](https://github.com/httpmock/httpmock/pull/223): "ci(deps): bump withastro/action from 5 to 6"
- [#225](https://github.com/httpmock/httpmock/pull/225): "ci(deps): bump actions/deploy-pages from 4 to 5"
- [#239](https://github.com/httpmock/httpmock/pull/239): "ci(deps): bump codecov/codecov-action from 5 to 7"
- [#240](https://github.com/httpmock/httpmock/pull/240): "ci(deps): bump actions/checkout from 6 to 7"
- [#253](https://github.com/httpmock/httpmock/pull/253): "ci(deps): bump the npm_and_yarn group across 1 directory with 2 updates"
- [#255](https://github.com/httpmock/httpmock/pull/255): "ci(deps): bump taiki-e/install-action from 2 to 2.85.5"
- [#256](https://github.com/httpmock/httpmock/pull/256): "ci(deps): bump the npm_and_yarn group across 1 directory with 3 updates"
- [#272](https://github.com/httpmock/httpmock/pull/272): "ci(deps): bump js-yaml from 4.3.0 to 4.3.1 in /docs/website"
- [#294](https://github.com/httpmock/httpmock/pull/294): "ci(deps): bump taiki-e/install-action from 2.85.5 to 2.86.5"
- [#295](https://github.com/httpmock/httpmock/pull/295): "ci(deps): bump taiki-e/install-action from 2.86.5 to 2.87.0"
- [#302](https://github.com/httpmock/httpmock/pull/302): "ci(deps): bump fast-uri from 3.1.5 to 3.1.7 in /docs/website"
- [#307](https://github.com/httpmock/httpmock/pull/307): "ci(deps): bump svgo from 4.0.2 to 4.1.0 in /docs/website"
- [#308](https://github.com/httpmock/httpmock/pull/308): "ci(deps): bump taiki-e/install-action from 2.87.0 to 2.87.11"
- [#309](https://github.com/httpmock/httpmock/pull/309): "ci(deps): bump actions-rust-lang/setup-rust-toolchain from 1 to 2"
- [#310](https://github.com/httpmock/httpmock/pull/310): "ci(deps): bump the npm_and_yarn group across 1 directory with 5 updates"
- [#313](https://github.com/httpmock/httpmock/pull/313): "ci(deps): bump actions-rust-lang/setup-rust-toolchain from 1 to 2"
- [#314](https://github.com/httpmock/httpmock/pull/314): "ci(deps): bump taiki-e/install-action from 2.87.11 to 2.87.15"
- [#319](https://github.com/httpmock/httpmock/pull/319): "ci(deps): bump taiki-e/install-action from 2.87.15 to 2.87.20"
- [#327](https://github.com/httpmock/httpmock/pull/327): "ci(deps): bump taiki-e/install-action from 2.87.20 to 2.87.22"
- [#330](https://github.com/httpmock/httpmock/pull/330): "ci(deps): bump the npm_and_yarn group across 1 directory with 2 updates"

## Version 0.8.3

Minimum supported Rust version has been raised to 1.88.

- [#186](https://github.com/httpmock/httpmock/pull/186): "Remove unused code and trait methods for cleanup" (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#191](https://github.com/httpmock/httpmock/pull/191): "upgrade Rust" (thanks [@sebdotv](https://github.com/sebdotv))
- [#201](https://github.com/httpmock/httpmock/pull/201): "Replace unmaintained rustls-pemfile with rustls-pki-types" (thanks [@aleics](https://github.com/aleics))
- [#205](https://github.com/httpmock/httpmock/pull/205): "Fix is_false custom matcher" (thanks [@dfaust](https://github.com/dfaust))
- [#206](https://github.com/httpmock/httpmock/pull/206): "fix: remove unneeded 'Deserialize' trait bound" (thanks [@danieleades](https://github.com/danieleades) and [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#211](https://github.com/httpmock/httpmock/pull/211): "style: remove unneeded 'mut'" (thanks [@danieleades](https://github.com/danieleades))

## Version 0.8.2

The following pull requests have been merged:
- [#178](https://github.com/httpmock/httpmock/pull/178): "Expose proxy method to obtain the recorded yaml without saving to a file" (thanks [@janeisklar](https://github.com/janeisklar))
- [#180](https://github.com/httpmock/httpmock/pull/180): "Add missing query parameters in recordings"
- [#181](https://github.com/httpmock/httpmock/pull/181): "Append Headers Instead of Inserting"
- [#182](https://github.com/httpmock/httpmock/pull/182): "Add Dynamic Responses"
- [#184](https://github.com/httpmock/httpmock/pull/184): "Use read_file in body_from_file"

## Version 0.8.1
This release includes bug fixes and documentation enhancements.

The following pull requests have been merged:
- [#179](https://github.com/httpmock/httpmock/pull/179): "Use scheme of target url for forwarding"

## Version 0.8.0
This release includes refactoring, dependency updates, and internal cleanups.

The minimum required Rust version has been increased to 1.82.

### BREAKING CHANGES
- [When::body](https://docs.rs/httpmock/latest/httpmock/struct.When.html#method.body) now compares the
  request body byte-by-byte and is therefore case-sensitive. Up to and including version 0.7, this matcher
  performed a case-insensitive string comparison (see [#224](https://github.com/httpmock/httpmock/issues/224)).

The following pull requests have been merged:
- [#172](https://github.com/httpmock/httpmock/pull/172): "Update Rust edition to 2021" (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#169](https://github.com/httpmock/httpmock/pull/169): "Proxy HTTPS fix"
- [#167](https://github.com/httpmock/httpmock/pull/167): "Replace log and env_logger with tracing and tracing-subscriber"  (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#166](https://github.com/httpmock/httpmock/pull/166): "Remove unused code" (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#163](https://github.com/httpmock/httpmock/pull/163): "fix: issue 162, non localhost hosts match" (thanks [@Thomblin](https://github.com/Thomblin))
- [#160](https://github.com/httpmock/httpmock/pull/160): "Replace custom read_file with std::fs::read_to_string" (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#158](https://github.com/httpmock/httpmock/pull/158): "Improve async executor support"
- [#156](https://github.com/httpmock/httpmock/pull/156): "Bump async-object-pool to replace async-std"
- [#153](https://github.com/httpmock/httpmock/pull/153): "ci(deps): bump actions/checkout from 4 to 5"
- [#152](https://github.com/httpmock/httpmock/pull/152): "Fix missing standalone routes"
- [#151](https://github.com/httpmock/httpmock/pull/151): "Cleanup unused test functions"
- [#147](https://github.com/httpmock/httpmock/pull/147): "ci(deps): bump codecov/codecov-action from 2 to 5"
- [#146](https://github.com/httpmock/httpmock/pull/146): "cargo(deps): update thiserror requirement from 1 to 2"
- [#145](https://github.com/httpmock/httpmock/pull/145): "ci(deps): bump actions/checkout from 2 to 4"
- [#144](https://github.com/httpmock/httpmock/pull/144): "ci(deps): bump docker/build-push-action from 4 to 6
- [#141](https://github.com/httpmock/httpmock/pull/141): "cargo(deps): update path-tree requirement from >=0.8.0, <0.8.1 to >=0.8.0, <0.8.4"
- [#140](https://github.com/httpmock/httpmock/pull/140): "ci(deps): bump docker/login-action from 1 to 3"
- [#139](https://github.com/httpmock/httpmock/pull/139): "ci(deps): bump withastro/action from 2 to 4"
- [#138](https://github.com/httpmock/httpmock/pull/138): "Create dependabot.yml" (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))
- [#136](https://github.com/httpmock/httpmock/pull/136): "Replace async_std with tokio" (thanks [@FalkWoldmann](https://github.com/FalkWoldmann))

## Version 0.8.0-beta.1
This release mainly contains internal improvements and bugfixes.
The minimum required Rust version has been increased to 1.81.
Apart from the updated MSRV, there are no breaking changes.

The following pull requests have been merged:
- [#112](https://github.com/httpmock/httpmock/pull/112): "Fix building without cookies feature" by [@jayvdb](https://github.com/jayvdb).
- [#117](https://github.com/httpmock/httpmock/pull/117): "fix rustls crypto provider features" by [@Taowyoo](https://github.com/Taowyoo).
- [#120](https://github.com/httpmock/httpmock/pull/120): "Refactoring and cleanup". THanks by [@FalkWoldmann](https://github.com/FalkWoldmann).

## Version 0.8.0-alpha.1

### BREAKING CHANGES
- A new [MockServer::reset](https://docs.rs/httpmock/latest/httpmock/struct.MockServer.html#method.reset) method was added that resets a mock server. Thanks for providing the [pull request](https://github.com/httpmock/httpmock/pull/100) for this feature, [@dax](https://github.com/dax).
- The default port for standalone server was changed from `5000` to `5050` due to conflicts with system services on macOS.
- [Custom matcher functions](https://docs.rs/httpmock/latest/httpmock/struct.When.html#method.matches) are now closures rather than functions.
- [When::json_body_partial](https://docs.rs/httpmock/0.7.0/httpmock/struct.When.html#method.json_body_partial) was renamed to `json_body_includes`.
- [When::x_www_form_urlencoded_tuple](https://docs.rs/httpmock/0.7.0/httpmock/struct.When.html#method.x_www_form_urlencoded) was renamed to `form_urlencoded_tuple`.
- [When::x_www_form_urlencoded_key_exists](https://docs.rs/httpmock/0.7.0/httpmock/struct.When.html#method.x_www_form_urlencoded) was renamed to `form_urlencoded_tuple_exists`.
- Error message output has been changed for better readability (e.g., when calling `Mock::assert`).
- Custom matcher function `When::matches` has been renamed to `When::is_true`.

#### Improvements
- Record and Playback mode was added
- Many new matchers functions have been added
- Proxy Mode was added
- Website docs have been created (see https://httpmock.rs)
- HTTPS support added
- Internal implementation was entirely rewritten

### Improvements
- The algorithm to find the most similar request in case of mock assertion failures has been improved.

## Version 0.7.0

- **BREAKING CHANGES**:
  - For connecting to **remote** `httpmock` servers during tests using any of the `connect` methods like
    [MockServer::connect](https://docs.rs/httpmock/latest/httpmock/struct.MockServer.html#method.connect),
    [MockServer::connect_async](https://docs.rs/httpmock/latest/httpmock/struct.MockServer.html#method.connect_async),
    [MockServer::connect_from_env](https://docs.rs/httpmock/latest/httpmock/struct.MockServer.html#method.connect_from_env), or
    [MockServer::connect_from_env_async](https://docs.rs/httpmock/latest/httpmock/struct.MockServer.html#method.connect_from_env_async), 
    you must now activate the `remote` feature. This feature is not enabled by default.

- Improvements:
  - The dependency tree has been significantly slimmed down when the `remote` feature is not enabled.
  - If the new `remote` feature is not enabled, `httpmock` no longer has a dependency on a real HTTP client. 
    As a result, certain [TLS issues previously reported by users](https://github.com/httpmock/httpmock/issues/82) 
    should no longer arise.

- This release also updates all dependencies to the most recent version.
- The minimum Rust version has been bumped to 1.70.

## Version 0.6.8

- This is a maintenance release that updates all dependencies to the most recent version.
- Fixes some dependency issues with the Docker image.

## Version 0.6.7

- This is a maintenance release that updates all dependencies to the most recent version.

## Version 0.6.6

- Extended some API methods to allow for more type flexibility (see <https://github.com/httpmock/httpmock/issues/58>). Thanks to [@95th](https://github.com/95th) for providing the PR!
- Fixed parsing query parameter values that contain `+` to represent space (see <https://github.com/httpmock/httpmock/issues/56>). Thanks to [@95th](https://github.com/95th) for providing the PR!
- Added a new Cargo feature `cookie` to shorten compile time (see <https://github.com/httpmock/httpmock/pull/63>). Thanks to [mythmon](https://github.com/mythmon) for providing this PR!

## Version 0.6.5

- Fixes a race condition that could occur when deleting mocks from the mock server (see <https://github.com/httpmock/httpmock/issues/53>).
- Replaced internal diff library (switched from `difference` to `similar`, see <https://github.com/httpmock/httpmock/pull/55>).

## Version 0.6.4

- Fixed minimum Rust version in README (raised from 1.47 to 1.54, see release 0.6.3 for more information).

## Version 0.6.3

- This is a maintenance release that updates all dependencies to the most recent version.
- Bumped minimum Rust version to 1.54 due to transitive dependency.

## Version 0.6.2

- A bug was fixed that has unexported the [When](https://docs.rs/httpmock/0.5.8/httpmock/struct.When.html) and
  [Then](https://docs.rs/httpmock/0.5.8/httpmock/struct.When.html) structures. Both types are now exported again.
  Please refer to <https://github.com/httpmock/httpmock/issues/47> for more info.

## Version 0.6.1

- This is a maintenance release that updates all dependencies to the most recent version.

## Version 0.6.0

### General

- Old [Mock](https://docs.rs/httpmock/0.4.5/httpmock/struct.Mock.html) structure based API was deprecated
  starting from version 0.5.0 and was removed with this version. Please switch to the new API based on the
  [When](https://docs.rs/httpmock/0.5.8/httpmock/struct.When.html) /
  [Then](https://docs.rs/httpmock/0.5.8/httpmock/struct.When.html) structures.
- The two methods `MockRef::times_called` and `MockRef::times_called_async` were deprecated since version 0.5.0 and
  have now been removed.
- A [prelude module](https://github.com/httpmock/httpmock#getting-started) was added to shorten imports
  that are usually required when using `httpmock` in tests.
- The struct `MockRef` has been renamed to `Mock`.
- Trait `MockRefExt` has been renamed to `MockExt`.
- Added support for x-www-form-urlencoded request bodies.

### Standalone Mock Server

- Standalone server now has a request history limit that can be adjusted.
- All standalone servers parameters now have an environment variable fallback.
- Standalone servers `exposed` and `disable_access_log` parameters were changed, so that they now require a value
  in addition to the flag itself (this is due to a limitation of `structopt`/`clap`):
  Before: `httpmock --expose`, Now: `httpmock --expose true`.

## Version 0.5.8

- A bug has been fixed that prevented to use the mock server for requests containing a `multipart/form-data`
  request body with binary data.

## Version 0.5.7

- Added static mock support based on YAML files for standalone mode.
- Dockerfile Rust version has been fixed.
- Documentation on query parameters has been enhanced.
- Bumped minimum Rust version to 1.46 due to transitive dependency.

## Version 0.5.6

- A bug has been fixed that caused false positive warnings in the log output.
- Updated all dependencies to the most recent versions.
- Assertion error messages (`MockRef::assert` and `MockRef::assert_hits`) now contain more details.

## Version 0.5.5

- A bug has been fixed that prevented to use a request body in DELETE requests.

## Version 0.5.4

- A new extension trait `MockRefExt` was added that extends the `MockRef` structure with additional but usually
not required functionality.

## Version 0.5.3

- This is a maintenance release that updates all dependencies to the most recent version.
- This release bumps the minimal Rust version from 1.43+ to 1.45+.

## Version 0.5.2

- Updated dependencies to newest version.
- Removed dependency version fixation from v0.5.1.
- `Mock::return_body_from_file` and `Then::body_from_file` now accept absolute and relative file paths.

## Version 0.5.1

- Updated dependency to futures-util to fix compile errors.
- Fixed all dependency version numbers to avoid future problems with new dependency version releases.

## Version 0.5.0

- ❌ _**Breaking Change**_: Function `Mock::expect_json_body` was renamed to `expect_json_body_obj`.
- ❌ _**Breaking Change**_: Function `Mock::return_json_body` was renamed to `return_json_body_obj`.
- 🚀 _**Attention**: A new API for mock definition was added. The old API is still available and functional,
but is deprecated from now on. Please consider switching to the new API._
- 🚀 **Attention**: The following new assertion functions have been added that will provide you smart and helpful
error output to support debugging:
  - `MockRef::assert`
  - `MockRef::assert_hits`
  - `MockRef::assert_async`
  - `MockRef::assert_hits_async`
- The two methods `MockRef::times_called` and `MockRef::times_called_async` are now deprecated. Consider using
`MockRef::hits` and `MockRef::hits_async`.
- The two methods `Mock::return_body` and `Then::body` now accept binary content.
- The following new methods accept a `serde_json::Value`:
  - `Mock::expect_json_body`
  - `Mock::return_json_body`
  - `When::json_body`
  - `Then::json_body`
- 🔥 Improved documentation (**a lot!**).
- 👏 Debug log output is now pretty printed!
- 🍪 Cookie matching support.
- Support for convenient temporary and permanent redirect.
- The log level of some log messages was changed from `debug` to `trace` to make debugging easier.

## Version 0.4.5

- Improved documentation.
- Added a new function `base_url` to the `MockServer` structure.
