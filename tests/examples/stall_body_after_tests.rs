use std::time::Duration;

use httpmock::MockServer;
use reqwest::{Client, Response};
use tokio::time::timeout;

const DEADLINE: Duration = Duration::from_secs(5);
const READ_TIMEOUT: Duration = Duration::from_millis(100);

fn clients() -> impl Iterator<Item = Client> {
    [
        Client::builder().http1_only(),
        #[cfg(feature = "http2")]
        Client::builder().http2_prior_knowledge(),
    ]
    .into_iter()
    .map(|builder| builder.no_proxy().timeout(DEADLINE).build().unwrap())
}

async fn get(server: &MockServer, path: &str) -> Response {
    clients()
        .next()
        .unwrap()
        .get(format!("http://{}{path}", server.address()))
        .send()
        .await
        .unwrap()
}

async fn assert_stalled(response: &mut Response, expected: &[u8]) {
    let mut remaining = expected;
    while !remaining.is_empty() {
        let chunk = response.chunk().await.unwrap().expect("early EOF");
        remaining = remaining.strip_prefix(chunk.as_ref()).expect("unexpected body bytes");
    }
    timeout(READ_TIMEOUT, response.chunk())
        .await
        .expect_err("expected a pending body, not more bytes, EOF or a connection error");
}

#[tokio::test]
async fn stall_body_after_http1() {
    let server = MockServer::start_async().await;
    let mock = server
        .mock_async(|when, then| {
            when.path("/partial");
            then.status(201)
                .header("x-test", "partial")
                .body("a€b")
                .stall_body_after(2)
                .up_to_n_times(1);
        })
        .await;
    server
        .mock_async(|when, then| {
            when.path("/other");
            then.body("ok");
        })
        .await;

    let mut response = get(&server, "/partial").await;
    assert_eq!(response.status(), 201);
    assert_eq!(response.headers()["x-test"], "partial");
    assert_eq!(response.headers()["content-length"], "5");
    assert_stalled(&mut response, b"a\xe2").await;
    assert_eq!(get(&server, "/other").await.text().await.unwrap(), "ok");
    drop(response);
    mock.assert_async().await;
    assert_eq!(get(&server, "/partial").await.status(), 404);
}

#[tokio::test]
async fn stall_body_after_zero_uses_full_length_without_chunked_encoding() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.path("/zero");
            then.stall_body_after(0)
                .header("Content-Length", "0")
                .header("Transfer-Encoding", "chunked")
                .body("xyz");
        })
        .await;

    for client in clients() {
        let mut response = client
            .get(format!("http://{}/zero", server.address()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.headers()["content-length"], "3");
        assert!(!response.headers().contains_key("transfer-encoding"));
        assert_stalled(&mut response, b"").await;
    }
}

#[tokio::test]
async fn stall_body_after_at_or_past_end_sends_complete_body() {
    let server = MockServer::start_async().await;
    for (path, body, limit) in [("/equal", "abc", 3), ("/longer", "abc", 4), ("/empty", "", 0)] {
        server
            .mock_async(|when, then| {
                when.path(path);
                then.body(body).stall_body_after(limit);
            })
            .await;
        for client in clients() {
            let response = client
                .get(format!("http://{}{path}", server.address()))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            assert_eq!(response.text().await.unwrap(), body);
        }
    }
}

#[tokio::test]
async fn stall_body_after_skips_bodyless_responses() {
    let server = MockServer::start_async().await;
    for (path, status, limit) in [
        ("/head", 200, 1),
        ("/head-equal", 200, 3),
        ("/head-longer", 200, 4),
        ("/no-content", 204, 1),
        ("/reset", 205, 1),
        ("/cached", 304, 1),
        ("/reset-equal", 205, 3),
        ("/reset-longer", 205, 4),
    ] {
        server
            .mock_async(|when, then| {
                when.path(path);
                then.status(status).body("abc").stall_body_after(limit);
            })
            .await;
        for client in clients() {
            let url = format!("http://{}{path}", server.address());
            let request = if status == 200 {
                client.head(url)
            } else {
                client.get(url)
            };
            let response = request.send().await.unwrap();
            assert_eq!(response.status(), status);
            if status == 200 {
                assert_eq!(response.headers()["content-length"], "3");
            }
            assert!(response.bytes().await.unwrap().is_empty());
        }
    }
}

#[cfg(feature = "remote")]
#[tokio::test]
async fn stall_body_after_standalone() {
    crate::with_standalone_server();
    let server = MockServer::connect_async("localhost:5050").await;
    let mock = server
        .mock_async(|when, then| {
            when.path("/binary");
            then.body([0, 255, 1, 2]).stall_body_after(2);
        })
        .await;

    let mut response = get(&server, "/binary").await;
    assert_eq!(response.headers()["content-length"], "4");
    assert_stalled(&mut response, &[0, 255]).await;
    drop(response);
    mock.assert_async().await;
}

#[cfg(feature = "record")]
#[tokio::test]
async fn stall_body_after_yaml() {
    let server = MockServer::start_async().await;
    server
        .playback_from_yaml_async("when:\n  path: /yaml\nthen:\n  body: abcdef\n  stall_body_after: 2\n")
        .await;

    let recording = server
        .record_async(|rule| {
            rule.filter(|when| {
                when.path("/yaml");
            });
        })
        .await;
    let mut response = get(&server, "/yaml").await;
    assert_eq!(response.headers()["content-length"], "6");
    assert_stalled(&mut response, b"ab").await;
    drop(response);

    let yaml = recording.export_async().await.unwrap().unwrap();
    server.reset_async().await;
    server
        .playback_from_yaml_async(std::str::from_utf8(&yaml).unwrap())
        .await;
    assert_stalled(&mut get(&server, "/yaml").await, b"ab").await;
}

#[cfg(feature = "http2")]
#[tokio::test]
async fn stall_body_after_http2_keeps_other_streams_on_the_same_connection_running() {
    use bytes::Bytes;
    use http::Request;
    use http_body_util::{BodyExt, Empty};
    use hyper::client::conn::http2;
    use hyper_util::rt::{TokioExecutor, TokioIo};
    use tokio::net::TcpStream;

    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.path("/partial");
            then.body("abcdef").stall_body_after(2);
        })
        .await;
    server
        .mock_async(|when, then| {
            when.path("/other");
            then.body("ok");
        })
        .await;

    timeout(DEADLINE, async {
        let io = TokioIo::new(TcpStream::connect(server.address()).await.unwrap());
        let (mut sender, connection) = http2::handshake(TokioExecutor::new(), io).await.unwrap();
        let driver = tokio::spawn(connection);
        let request = |path: &str| {
            Request::get(format!("http://{}{path}", server.address()))
                .body(Empty::<Bytes>::new())
                .unwrap()
        };

        let response = sender.send_request(request("/partial")).await.unwrap();
        assert_eq!(response.headers()["content-length"], "6");
        let mut body = response.into_body();
        let mut prefix = Vec::new();
        while prefix.len() < 2 {
            let data = body.frame().await.unwrap().unwrap().into_data().unwrap();
            prefix.extend_from_slice(&data);
        }
        assert_eq!(prefix, b"ab");

        let other = sender.send_request(request("/other")).await.unwrap();
        assert_eq!(other.collect().await.unwrap().to_bytes(), "ok");
        timeout(READ_TIMEOUT, body.frame())
            .await
            .expect_err("the stalled stream must stay open while the other stream completes");
        drop(body);

        let other = sender.send_request(request("/other")).await.unwrap();
        assert_eq!(other.collect().await.unwrap().to_bytes(), "ok");
        drop(sender);
        driver.await.unwrap().unwrap();
    })
    .await
    .expect("HTTP/2 connection stopped making progress");
}
