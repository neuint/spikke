use super::*;

use std::time::Instant;

use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

/// A hub on a free port whose clients send numbers, one a message; "no" is refused.
fn hub() -> Hub<u32> {
    let greeting: Greeting = Box::new(|| "hello".to_string());
    let parse: Parse<u32> = Box::new(|text: &str| match text.parse::<u32>() {
        Ok(number) => Ok(vec![number]),
        Err(_) => Err(format!("not a number: {text}")),
    });
    Hub::listen("127.0.0.1:0".parse().expect("an address"), greeting, parse).expect("a hub")
}

fn connect(hub: &Hub<u32>, origin: Option<&str>) -> Result<WebSocket<TcpStream>, String> {
    let address = hub.address();
    let mut request = format!("ws://{address}/")
        .into_client_request()
        .expect("a request");
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("origin", origin.parse().expect("a header"));
    }
    let stream = TcpStream::connect(address).expect("a connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a timeout");
    tungstenite::client(request, stream)
        .map(|(socket, _)| socket)
        .map_err(|e| e.to_string())
}

fn text(socket: &mut WebSocket<TcpStream>) -> String {
    match socket.read().expect("a message") {
        Message::Text(text) => text.to_string(),
        other => panic!("not text: {other:?}"),
    }
}

/// Waits until `hub` has kept `count` items, and takes them.
fn taken(hub: &Hub<u32>, count: usize) -> Vec<u32> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut items: Vec<u32> = Vec::new();
    while items.len() < count && Instant::now() < deadline {
        items.extend(hub.take());
        thread::sleep(Duration::from_millis(2));
    }
    items
}

#[test]
fn a_client_is_greeted_and_its_messages_are_kept_or_refused() {
    let hub = hub();
    let mut client = connect(&hub, None).expect("a client");
    assert_eq!(text(&mut client), "hello");
    for message in ["4", "no", "7"] {
        client.send(Message::text(message)).expect("sent");
    }
    assert_eq!(text(&mut client), "not a number: no");
    assert_eq!(taken(&hub, 2), vec![4, 7]);
    assert!(hub.take().is_empty());
}

#[test]
fn every_client_gets_the_newest_message() {
    let hub = hub();
    let mut first = connect(&hub, Some("http://localhost:3000")).expect("a client");
    let mut second = connect(&hub, None).expect("a client");
    assert_eq!(text(&mut first), "hello");
    assert_eq!(text(&mut second), "hello");
    hub.send("one".to_string());
    assert_eq!(text(&mut first), "one");
    assert_eq!(text(&mut second), "one");
    // Messages the client wasn't given in time are replaced by the newest.
    for number in 0..100 {
        hub.send(format!("frame {number}"));
    }
    thread::sleep(Duration::from_millis(50));
    let mut last = String::new();
    while last != "frame 99" {
        last = text(&mut first);
    }
}

#[test]
fn a_client_that_never_reads_holds_up_nothing() {
    let hub = hub();
    let _idle = connect(&hub, None).expect("a client");
    let started = Instant::now();
    let big = "x".repeat(1 << 20);
    for _ in 0..200 {
        hub.send(big.clone());
        thread::sleep(Duration::from_millis(1));
    }
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    // The hub still serves others.
    let mut other = connect(&hub, None).expect("a client");
    assert_eq!(text(&mut other), "hello");
    drop(hub);
}

#[test]
fn a_page_of_another_site_is_refused() {
    let hub = hub();
    let refused = connect(&hub, Some("https://example.com")).expect_err("refused");
    assert!(refused.contains("403"), "{refused}");
}

#[test]
fn a_port_in_use_is_an_error() {
    let hub = hub();
    let greeting: Greeting = Box::new(String::new);
    let parse: Parse<u32> = Box::new(|_: &str| Ok(Vec::new()));
    let Err(error) = Hub::listen(hub.address(), greeting, parse) else {
        panic!("two hubs on one port");
    };
    let error = error.to_string();
    assert!(
        error.contains(&format!("ws://{}", hub.address())),
        "{error}"
    );
}

#[test]
fn dropping_the_hub_closes_its_clients() {
    let hub = hub();
    let mut client = connect(&hub, None).expect("a client");
    assert_eq!(text(&mut client), "hello");
    drop(hub);
    let ended = loop {
        match client.read() {
            Ok(Message::Close(_)) | Err(_) => break true,
            Ok(_) => {}
        }
    };
    assert!(ended);
}
