//! Migration canary for `runtime = "tokio-current-thread"` consumers.
//!
//! The legacy `runtime = "tokio-current-thread"` argument resolves to
//! `TokioHarness`. A consumer that used it before the harness existed had
//! steps awaited to completion, and typically those steps performed real I/O.
//! This suite keeps that contract visible: one feature whose steps exchange
//! bytes over a local socket is bound through the legacy alias and through the
//! explicit harness, and must pass both ways. The socket steps suspend on the
//! runtime's I/O driver, so the harness must resume them to complete the
//! scenario.
//!
//! The Unix lanes use a filesystem-domain socket rather than a TCP handshake.
//! The Linux coverage lanes run under the `offline-proof` Nextest profile,
//! whose private network namespace has no route even for loopback, so a TCP
//! canary would fail there before it exercised the harness. A Unix socket
//! registers with the same I/O driver and is reachable from that namespace;
//! the Windows lanes keep the loopback TCP shape.

use std::io;

use rstest::fixture;
use rstest_bdd_macros::{given, then, when};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    task::JoinHandle,
};

/// The bytes the client sends to open the exchange.
const HANDSHAKE: [u8; 4] = *b"TRTP";
/// The bytes the server sends once it has read the handshake.
const ANSWER: [u8; 4] = *b"OKAY";

/// The client's end of the local connection.
#[cfg(unix)]
type ClientSocket = tokio::net::UnixStream;
/// The client's end of the loopback TCP connection.
#[cfg(not(unix))]
type ClientSocket = tokio::net::TcpStream;

/// The server task, which resolves to the handshake it read.
type ServerTask = JoinHandle<io::Result<[u8; 4]>>;

/// Where the client connects: a Unix socket path or a loopback address.
#[cfg(unix)]
type Endpoint = std::path::PathBuf;
/// Where the client connects: a loopback address.
#[cfg(not(unix))]
type Endpoint = std::net::SocketAddr;

/// One bound local server: where it listens and the task that serves it.
type BoundServer = (Endpoint, ServerTask);

/// State shared by the steps of one exchange.
#[derive(Default)]
struct Exchange {
    /// Where the client should connect, taken by the `When` step.
    endpoint: Option<Endpoint>,
    /// The server task, which resolves to the handshake it read.
    server: Option<ServerTask>,
    /// The answer the client read.
    answer: Option<[u8; 4]>,
}

/// Reads the handshake from *peer* and answers it.
async fn serve<S>(mut peer: S) -> io::Result<[u8; 4]>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut handshake = [0u8; 4];
    peer.read_exact(&mut handshake).await?;
    peer.write_all(&ANSWER).await?;
    Ok(handshake)
}

/// Binds a local Unix socket and spawns the task that serves it.
#[cfg(unix)]
async fn bind_server() -> io::Result<BoundServer> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("exchange.sock");
    let listener = tokio::net::UnixListener::bind(&path)?;
    let task = tokio::spawn(async move {
        // The task owns the directory so the socket path survives until the
        // client has connected and been served.
        let _dir = dir;
        let (peer, _) = listener.accept().await?;
        serve(peer).await
    });
    // Let the accept task reach `accept` before the client connects, so the
    // scenario exercises a listening server rather than only the backlog.
    tokio::task::yield_now().await;
    Ok((path, task))
}

/// Binds a loopback listener and spawns the task that serves it.
#[cfg(not(unix))]
async fn bind_server() -> io::Result<BoundServer> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let (peer, _) = listener.accept().await?;
        serve(peer).await
    });
    Ok((address, task))
}

/// Connects the client to a bound server.
#[cfg(unix)]
async fn connect_client(endpoint: &Endpoint) -> io::Result<ClientSocket> {
    tokio::net::UnixStream::connect(endpoint).await
}

/// Connects the client to a bound server.
#[cfg(not(unix))]
async fn connect_client(endpoint: &Endpoint) -> io::Result<ClientSocket> {
    tokio::net::TcpStream::connect(*endpoint).await
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn exchange() -> Exchange { Exchange::default() }

#[given("a local server that answers a handshake")]
async fn a_local_server_that_answers_a_handshake(exchange: &mut Exchange) -> io::Result<()> {
    let (endpoint, server) = bind_server().await?;
    exchange.endpoint = Some(endpoint);
    exchange.server = Some(server);
    Ok(())
}

#[when("the client completes the handshake")]
async fn the_client_completes_the_handshake(exchange: &mut Exchange) -> io::Result<()> {
    let Some(endpoint) = exchange.endpoint.take() else {
        panic!("an earlier step should have started the server");
    };
    let mut client = connect_client(&endpoint).await?;
    client.write_all(&HANDSHAKE).await?;
    let mut answer = [0u8; 4];
    client.read_exact(&mut answer).await?;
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

#[allow(
    deprecated,
    reason = "the migration canary deliberately binds the deprecated alias"
)]
#[expect(
    clippy::allow_attributes,
    reason = "the canary needs a scoped deprecated allowance for the alias"
)]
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
