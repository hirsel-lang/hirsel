use std::io;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub mod tls;
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) async fn open(
    host: &str,
    pin: [u8; 32],
    identity: &tls::Identity,
    alpn: &[u8],
) -> io::Result<(
    quinn::Endpoint,
    quinn::Connection,
    quinn::SendStream,
    quinn::RecvStream,
    hirsel_tls::PeerEvidence,
)> {
    let addresses = tokio::net::lookup_host(host).await?;
    let profile = hirsel_tls::OwnedKex::provisioned()?;
    let config = tls::client(pin, identity, profile, alpn)?;
    let mut last = io::ErrorKind::AddrNotAvailable.into();
    for addr in addresses {
        let bind = if addr.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let endpoint = quinn::Endpoint::client(bind.parse().unwrap())?;
        match tokio::time::timeout(CONNECT_TIMEOUT, async {
            let conn = endpoint
                .connect_with(config.clone(), addr, "operator.hirsel")
                .map_err(io::Error::other)?
                .await
                .map_err(io::Error::other)?;
            let evidence = tls::peer(&conn, profile)?;
            if evidence.alpn.as_deref() != Some(alpn) {
                return Err(io::Error::other("unexpected operator protocol"));
            }
            let (send, recv) = conn.open_bi().await.map_err(io::Error::other)?;
            Ok::<_, io::Error>((conn, send, recv, evidence))
        })
        .await
        {
            Ok(Ok((conn, send, recv, evidence))) => {
                return Ok((endpoint, conn, send, recv, evidence));
            }
            Ok(Err(err)) => last = err,
            Err(_) => last = io::ErrorKind::TimedOut.into(),
        }
    }
    Err(last)
}

pub async fn relay(
    local: tokio::net::UnixStream,
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
) {
    let (mut from_local, mut to_local) = local.into_split();
    let upload = async {
        tokio::io::copy(&mut from_local, &mut send).await?;
        send.finish().map_err(io::Error::other)?;
        Ok::<_, io::Error>(())
    };
    let download = async {
        tokio::io::copy(&mut recv, &mut to_local).await?;
        to_local.shutdown().await
    };
    let _ = tokio::try_join!(upload, download);
}
