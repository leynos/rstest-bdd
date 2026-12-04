//! Migration canary for `runtime = "tokio-current-thread"` consumers.
//!
//! The legacy `runtime = "tokio-current-thread"` argument resolves to
//! `TokioHarness`. A consumer that used it before the harness existed had
//! steps awaited to completion, and typically those steps performed real I/O.
//! This suite keeps that contract visible: one feature whose steps exchange
//! bytes over a loopback TCP socket is bound through the legacy alias and
//! through the explicit harness, and must pass both ways. Socket readiness
//! arrives from the runtime's I/O driver, so every step here suspends.

use std::{io, net::SocketAddr};

use rstest::fixture;
use rstest_bdd_macros::{given, then, when};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};

/// The bytes the client sends to open the exchange.
const HANDSHAKE: [u8; 4] = *b"TRTP";
/// The bytes the server sends once it has read the handshake.
const ANSWER: [u8; 4] = *b"OKAY";

/// State shared by the steps of one exchange.
#[derive(Default)]
struct Exchange {
    /// Where the local server is listening.
    address: Option<SocketAddr>,
    /// The server task, which resolves to the handshake it read.
    server: Option<JoinHandle<io::Result<[u8; 4]>>>,
    /// The answer the client read.
    answer: Option<[u8; 4]>,
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn exchange() -> Exchange { Exchange::default() }

#[given("a local server that answers a handshake")]
async fn a_local_server_that_answers_a_handshake(exchange: &mut Exchange) -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    exchange.address = Some(listener.local_addr()?);
    exchange.server = Some(tokio::spawn(async move {
        let (mut peer, _) = listener.accept().await?;
        let mut handshake = [0u8; 4];
        peer.read_exact(&mut handshake).await?;
        peer.write_all(&ANSWER).await?;
        Ok(handshake)
    }));
    Ok(())
}

#[when("the client completes the handshake")]
async fn the_client_completes_the_handshake(exchange: &mut Exchange) -> io::Result<()> {
    let Some(address) = exchange.address else {
        panic!("an earlier step should have started the server");
    };
    let mut stream = TcpStream::connect(address).await?;
    stream.write_all(&HANDSHAKE).await?;
    let mut answer = [0u8; 4];
    stream.read_exact(&mut answer).await?;
    exchange.answer = Some(answer);
    Ok(())
}

#[then("the client received the server's answer")]
fn the_client_received_the_servers_answer(exchange: &Exchange) {
    assert_eq!(
        exchange.answer,
        Some(ANSWER),
        "the client should have been resumed once the server's answer arrived"
    );
}

#[then("the server received the client's handshake")]
async fn the_server_received_the_clients_handshake(exchange: &mut Exchange) -> io::Result<()> {
    let Some(server) = exchange.server.take() else {
        panic!("an earlier step should have started the server");
    };
    let handshake = server.await.map_err(io::Error::other)??;
    assert_eq!(
        handshake, HANDSHAKE,
        "the server task should have read the client's handshake"
    );
    Ok(())
}

mod legacy_alias {
    //! The suite as a consumer wrote it before migrating.

    use rstest_bdd_macros::scenarios;

    use super::{Exchange, exchange};

    scenarios!(
        "tests/features/runtime_alias_multi_poll.feature",
        runtime = "tokio-current-thread",
        fixtures = [exchange: Exchange],
    );
}

mod explicit_harness {
    //! The same suite after the mechanical migration to the explicit harness.

    use rstest_bdd_macros::scenarios;

    use super::{Exchange, exchange};

    scenarios!(
        "tests/features/runtime_alias_multi_poll.feature",
        harness = rstest_bdd_harness_tokio::TokioHarness,
        fixtures = [exchange: Exchange],
    );
}
