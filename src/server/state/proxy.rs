//! Server-side state for forwarding and proxy rules.

use std::collections::BTreeMap;

use http::{
    HeaderName, HeaderValue, Uri,
    uri::{Authority, Scheme},
};

use crate::{
    common::data::{ActiveForwardingRule, ActiveProxyRule, ForwardingRuleConfig, ProxyRuleConfig},
    prelude::HttpMockRequest,
    server::state::{Error, HttpMockStateManager, request_matches},
};

#[derive(Default)]
pub(super) struct State {
    next_forwarding_rule_id: usize,
    next_proxy_rule_id: usize,
    forwarding_rules: BTreeMap<usize, ForwardingRule>,
    proxy_rules: BTreeMap<usize, ProxyRule>,
}

/// A forwarding rule with its target and headers already parsed.
#[derive(Clone)]
pub(crate) struct ForwardingRule {
    active: ActiveForwardingRule,
    pub scheme: Scheme,
    pub authority: Authority,
    pub headers: Vec<(HeaderName, HeaderValue)>,
}

/// A proxy rule with its headers already parsed.
#[derive(Clone)]
pub(crate) struct ProxyRule {
    active: ActiveProxyRule,
    pub headers: Vec<(HeaderName, HeaderValue)>,
}

/// Parses the target of a forwarding rule. A target without a scheme, like `localhost:8080`, uses `http`.
fn parse_target(target: &str) -> Result<(Scheme, Authority), Error> {
    let invalid = |reason: &str| Error::ValidationError(format!("invalid forwarding target '{target}': {reason}"));

    let uri: Uri = target
        .parse()
        .map_err(|err: http::uri::InvalidUri| invalid(&err.to_string()))?;
    let parts = uri.into_parts();

    let scheme = parts.scheme.unwrap_or(Scheme::HTTP);
    if scheme != Scheme::HTTP && scheme != Scheme::HTTPS {
        return Err(invalid("the scheme must be http or https"));
    }
    let authority = parts.authority.ok_or_else(|| invalid("it has no host"))?;

    Ok((scheme, authority))
}

/// Parses the headers a forwarding or proxy rule adds to requests.
fn parse_headers(headers: &[(String, String)]) -> Result<Vec<(HeaderName, HeaderValue)>, Error> {
    headers
        .iter()
        .map(|(name, value)| {
            let header_name = name
                .parse()
                .map_err(|err| Error::ValidationError(format!("invalid header name '{name}': {err}")))?;
            let header_value = HeaderValue::from_bytes(value.as_bytes())
                .map_err(|err| Error::ValidationError(format!("invalid value for header '{name}': {err}")))?;
            Ok((header_name, header_value))
        })
        .collect()
}

impl HttpMockStateManager {
    pub(crate) fn create_forwarding_rule(&self, config: ForwardingRuleConfig) -> Result<ActiveForwardingRule, Error> {
        let (scheme, authority) = parse_target(&config.target_base_url)?;
        let headers = parse_headers(&config.request_header)?;

        let mut state = self.state.lock().unwrap();

        let active = ActiveForwardingRule {
            id: state.proxy.next_forwarding_rule_id,
            config,
        };

        state.proxy.forwarding_rules.insert(
            active.id,
            ForwardingRule {
                active: active.clone(),
                scheme,
                authority,
                headers,
            },
        );

        state.proxy.next_forwarding_rule_id += 1;

        Ok(active)
    }

    pub(crate) fn delete_forwarding_rule(&self, id: usize) -> Option<ActiveForwardingRule> {
        let mut state = self.state.lock().unwrap();

        let result = state.proxy.forwarding_rules.remove(&id).map(|rule| rule.active);

        if result.is_some() {
            tracing::debug!("Deleting forwarding rule with id={}", id);
        } else {
            tracing::warn!(
                "Could not delete forwarding rule with id={} (no forwarding rule with that id found)",
                id
            );
        }

        result
    }

    pub(crate) fn delete_all_forwarding_rules(&self) {
        let mut state = self.state.lock().unwrap();
        state.proxy.forwarding_rules.clear();

        tracing::debug!("Deleted all forwarding rules");
    }

    pub(crate) fn create_proxy_rule(&self, config: ProxyRuleConfig) -> Result<ActiveProxyRule, Error> {
        let headers = parse_headers(&config.request_header)?;

        let mut state = self.state.lock().unwrap();

        let active = ActiveProxyRule {
            id: state.proxy.next_proxy_rule_id,
            config,
        };

        state.proxy.proxy_rules.insert(
            active.id,
            ProxyRule {
                active: active.clone(),
                headers,
            },
        );

        state.proxy.next_proxy_rule_id += 1;

        Ok(active)
    }

    pub(crate) fn delete_proxy_rule(&self, id: usize) -> Option<ActiveProxyRule> {
        let mut state = self.state.lock().unwrap();

        let result = state.proxy.proxy_rules.remove(&id).map(|rule| rule.active);

        if result.is_some() {
            tracing::debug!("Deleting proxy rule with id={}", id);
        } else {
            tracing::warn!(
                "Could not delete proxy rule with id={} (no proxy rule with that id found)",
                id
            );
        }

        result
    }

    pub(crate) fn delete_all_proxy_rules(&self) {
        let mut state = self.state.lock().unwrap();
        state.proxy.proxy_rules.clear();

        tracing::debug!("Deleted all proxy rules");
    }

    pub(crate) fn find_forward_rule(&self, req: &HttpMockRequest) -> Option<ForwardingRule> {
        let state = self.state.lock().unwrap();

        state
            .proxy
            .forwarding_rules
            .values()
            .find(|&rule| request_matches(req, &rule.active.config.request_requirements))
            .cloned()
    }

    pub(crate) fn find_proxy_rule(&self, req: &HttpMockRequest) -> Option<ProxyRule> {
        let state = self.state.lock().unwrap();

        state
            .proxy
            .proxy_rules
            .values()
            .find(|&rule| request_matches(req, &rule.active.config.request_requirements))
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_headers_accept_non_ascii_values() {
        let headers = parse_headers(&[("x-name".into(), "Jürgen".into())]).unwrap();

        assert_eq!(headers[0].1.as_bytes(), "Jürgen".as_bytes());
    }

    #[test]
    fn rule_headers_reject_control_characters() {
        parse_headers(&[("x-name".into(), "a\nb".into())]).unwrap_err();
    }
}
