use httpmock::MockServer;
use reqwest::{Method, blocking::Client, header::CONTENT_LENGTH};

#[test]
fn http2_leaves_out_the_same_bodies_as_http1() {
    let server = MockServer::start();
    for status in [200, 204, 304] {
        server.mock(|when, then| {
            when.path(format!("/{status}"));
            then.status(status).body("test");
        });
    }
    server.mock(|when, then| {
        when.path("/304-with-length");
        then.status(304).header("content-length", "4").body("test");
    });

    let http1 = Client::builder().http1_only().build().unwrap();
    let http2 = Client::builder().http2_prior_knowledge().build().unwrap();

    for (method, path) in [
        (Method::HEAD, "/200"),
        (Method::HEAD, "/204"),
        (Method::HEAD, "/unknown"),
        (Method::GET, "/204"),
        (Method::GET, "/304"),
        (Method::GET, "/304-with-length"),
    ] {
        let [http1, http2] = [&http1, &http2].map(|client| {
            let response = client
                .request(method.clone(), format!("http://{}{path}", server.address()))
                .send()
                .unwrap();
            let content_length = response.headers().get(CONTENT_LENGTH).cloned();
            (response.status(), content_length, response.text().unwrap())
        });

        assert_eq!(http2, http1, "{method} {path}");
        assert_eq!(http2.2, "", "{method} {path}");
    }
}
