#![cfg(windows)]

use std::io::{Read, Write};
use std::net::TcpListener;

use tking_app::update;

fn serve_once(status: &str, body: &str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let status = status.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    port
}

#[test]
fn a_newer_release_is_reported() {
    let port = serve_once("200 OK", r#"{"tag_name": "v9.9.9", "name": "9.9.9"}"#);
    let found = update::check(&format!("http://127.0.0.1:{port}/latest"))
        .unwrap()
        .expect("a newer release");
    assert_eq!(found.latest.to_string(), "9.9.9");
}

#[test]
fn the_running_release_is_up_to_date() {
    let current = tking_core::Version::current();
    let body = format!(r#"{{"tag_name": "v{current}"}}"#);
    let port = serve_once("200 OK", &body);
    assert_eq!(
        update::check(&format!("http://127.0.0.1:{port}/latest")).unwrap(),
        None
    );
}

#[test]
fn a_missing_release_is_not_an_error() {
    let port = serve_once("404 Not Found", r#"{"message": "Not Found"}"#);
    assert_eq!(
        update::check(&format!("http://127.0.0.1:{port}/latest")).unwrap(),
        None
    );
}

#[test]
fn a_server_error_is_reported() {
    let port = serve_once("500 Internal Server Error", "{}");
    let err = update::check(&format!("http://127.0.0.1:{port}/latest")).unwrap_err();
    assert!(err.contains("500"), "{err}");
}
