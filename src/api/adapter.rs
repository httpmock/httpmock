use std::net::SocketAddr;

#[cfg(feature = "record")]
use bytes::Bytes;
use thiserror::Error;

#[cfg(feature = "proxy")]
use crate::common::data::{ActiveForwardingRule, ActiveProxyRule, ForwardingRuleConfig, ProxyRuleConfig};
use crate::common::data::{ActiveMock, ClosestMatch, MockDefinition, RequestRequirements};
#[cfg(feature = "record")]
use crate::common::data::{ActiveRecording, RecordingRuleConfig};

pub(super) mod local;

#[derive(Error, Debug)]
pub(super) enum ServerAdapterError {
    #[error("mock with ID {0} not found")]
    MockNotFound(usize),
    #[cfg(feature = "remote")]
    #[error("invalid mock definition: {0}")]
    InvalidMockDefinitionError(String),
    #[cfg(feature = "remote")]
    #[error("cannot serialize JSON: {0}")]
    JsonSerializationError(serde_json::error::Error),
    #[cfg(feature = "remote")]
    #[error("cannot deserialize JSON: {0}")]
    JsonDeserializationError(serde_json::error::Error),
    #[error("adapter error: {0}")]
    UpstreamError(String),
}

#[cfg(feature = "remote")]
pub(super) mod remote;

/// Where a `MockServer` keeps its mocks: in this process or on a standalone server.
pub(super) enum ServerAdapter {
    Local(local::LocalMockServerAdapter),
    #[cfg(feature = "remote")]
    Remote(remote::RemoteMockServerAdapter),
}

macro_rules! dispatch {
    ($self:ident.$method:ident($($arg:expr),*)) => {
        match $self {
            ServerAdapter::Local(adapter) => adapter.$method($($arg),*),
            #[cfg(feature = "remote")]
            ServerAdapter::Remote(adapter) => adapter.$method($($arg),*).await,
        }
    };
}

#[cfg_attr(
    not(feature = "remote"),
    expect(clippy::unused_async, reason = "only the remote adapter awaits")
)]
impl ServerAdapter {
    pub(super) fn host(&self) -> String {
        self.address().ip().to_string()
    }

    pub(super) fn port(&self) -> u16 {
        self.address().port()
    }

    pub(super) fn address(&self) -> &SocketAddr {
        match self {
            ServerAdapter::Local(adapter) => &adapter.addr,
            #[cfg(feature = "remote")]
            ServerAdapter::Remote(adapter) => &adapter.addr,
        }
    }

    pub(super) async fn reset(&self) -> Result<(), ServerAdapterError> {
        dispatch!(self.reset())
    }

    pub(super) async fn create_mock(&self, mock: &MockDefinition) -> Result<ActiveMock, ServerAdapterError> {
        dispatch!(self.create_mock(mock))
    }

    pub(super) async fn fetch_mock(&self, mock_id: usize) -> Result<ActiveMock, ServerAdapterError> {
        dispatch!(self.fetch_mock(mock_id))
    }

    pub(super) async fn delete_mock(&self, mock_id: usize) -> Result<(), ServerAdapterError> {
        dispatch!(self.delete_mock(mock_id))
    }

    pub(super) async fn set_up_to_n_times(&self, mock_id: usize, count: usize) -> Result<(), ServerAdapterError> {
        dispatch!(self.set_up_to_n_times(mock_id, count))
    }

    pub(super) async fn verify(&self, rr: &RequestRequirements) -> Result<Option<ClosestMatch>, ServerAdapterError> {
        dispatch!(self.verify(rr))
    }

    #[cfg(feature = "proxy")]
    pub(super) async fn create_forwarding_rule(
        &self,
        config: ForwardingRuleConfig,
    ) -> Result<ActiveForwardingRule, ServerAdapterError> {
        dispatch!(self.create_forwarding_rule(config))
    }

    #[cfg(feature = "proxy")]
    pub(super) async fn delete_forwarding_rule(&self, mock_id: usize) -> Result<(), ServerAdapterError> {
        dispatch!(self.delete_forwarding_rule(mock_id))
    }

    #[cfg(feature = "proxy")]
    pub(super) async fn create_proxy_rule(
        &self,
        config: ProxyRuleConfig,
    ) -> Result<ActiveProxyRule, ServerAdapterError> {
        dispatch!(self.create_proxy_rule(config))
    }

    #[cfg(feature = "proxy")]
    pub(super) async fn delete_proxy_rule(&self, mock_id: usize) -> Result<(), ServerAdapterError> {
        dispatch!(self.delete_proxy_rule(mock_id))
    }

    #[cfg(feature = "record")]
    pub(super) async fn create_recording(
        &self,
        mock: RecordingRuleConfig,
    ) -> Result<ActiveRecording, ServerAdapterError> {
        dispatch!(self.create_recording(mock))
    }

    #[cfg(feature = "record")]
    pub(super) async fn delete_recording(&self, id: usize) -> Result<(), ServerAdapterError> {
        dispatch!(self.delete_recording(id))
    }

    #[cfg(feature = "record")]
    pub(super) async fn export_recording(&self, id: usize) -> Result<Option<Bytes>, ServerAdapterError> {
        dispatch!(self.export_recording(id))
    }

    #[cfg(feature = "record")]
    pub(super) async fn create_mocks_from_recording(
        &self,
        recording_file_content: &str,
    ) -> Result<Vec<usize>, ServerAdapterError> {
        dispatch!(self.create_mocks_from_recording(recording_file_content))
    }
}
