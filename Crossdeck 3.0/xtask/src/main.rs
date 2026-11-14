use quinn::{ClientConfig, Endpoint, ServerConfig};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use serde::Serialize;
use std::{
    error::Error,
    net::SocketAddr,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy)]
struct Impairment {
    loss_percent: u64,
    jitter_ms: u64,
}

impl Impairment {
    fn new(loss_percent: u64, jitter_ms: u64) -> Result<Self> {
        if loss_percent > 100 || jitter_ms > 1000 {
            return Err("loss must be 0..=100 percent; jitter 0..=1000 ms".into());
        }
        Ok(Self {
            loss_percent,
            jitter_ms,
        })
    }
    fn drops(self, sequence: u64) -> bool {
        sequence % 100 < self.loss_percent
    }
    fn delay(self, sequence: u64) -> Duration {
        Duration::from_millis(sequence.wrapping_mul(17) % (self.jitter_ms + 1))
    }
}

async fn relay(
    socket: tokio::net::UdpSocket,
    server: SocketAddr,
    policy: Impairment,
) -> Result<()> {
    let mut client = None;
    let mut sequence = 0u64;
    let mut bytes = [0; 65536];
    loop {
        let (length, source) = socket.recv_from(&mut bytes).await?;
        let destination = if source == server {
            client.ok_or("server sent before client")?
        } else {
            if client.is_some_and(|known| known != source) {
                continue;
            }
            client = Some(source);
            server
        };
        sequence = sequence.wrapping_add(1);
        if policy.drops(sequence) {
            continue;
        }
        tokio::time::sleep(policy.delay(sequence)).await;
        socket.send_to(&bytes[..length], destination).await?;
    }
}

async fn benchmark(count: usize, policy: Impairment) -> Result<Summary> {
    let (endpoint, cert) = server("127.0.0.1:0".parse()?, None)?;
    let address = endpoint.local_addr()?;
    let echo_task = tokio::spawn(echo(endpoint));
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
    let proxy = socket.local_addr()?;
    let relay_task = tokio::spawn(relay(socket, address, policy));
    let result = measure(proxy, cert, count).await;
    relay_task.abort();
    if result.is_err() {
        echo_task.abort();
    } else {
        echo_task.await??;
    }
    result
}

#[derive(Debug, Serialize)]
struct Summary {
    samples: usize,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
}

fn summarize(mut values: Vec<f64>) -> Result<Summary> {
    if values.is_empty() || values.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err("samples must be finite, nonnegative and nonempty".into());
    }
    values.sort_by(f64::total_cmp);
    let percentile = |p: usize| values[(values.len() * p).div_ceil(100) - 1];
    Ok(Summary {
        samples: values.len(),
        p50_ms: percentile(50),
        p95_ms: percentile(95),
        p99_ms: percentile(99),
        max_ms: values[values.len() - 1],
    })
}

fn server(
    address: SocketAddr,
    cert_path: Option<&Path>,
) -> Result<(Endpoint, CertificateDer<'static>)> {
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()])?;
    let der = CertificateDer::from(cert.cert);
    let key = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
    let config = ServerConfig::with_single_cert(vec![der.clone()], key.into())?;
    let endpoint = Endpoint::server(config, address)?;
    if let Some(path) = cert_path {
        // Do not overwrite an existing trust anchor silently.
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?
            .write_all(der.as_ref())?;
    }
    Ok((endpoint, der))
}

async fn echo(endpoint: Endpoint) -> Result<()> {
    let incoming = tokio::time::timeout(TIMEOUT, endpoint.accept())
        .await?
        .ok_or("endpoint closed")?;
    let connection = tokio::time::timeout(TIMEOUT, incoming).await??;
    loop {
        let streams = tokio::time::timeout(TIMEOUT, connection.accept_bi()).await?;
        let (mut send, mut recv) = match streams {
            Ok(streams) => streams,
            Err(quinn::ConnectionError::ApplicationClosed(_)) => break,
            Err(error) => return Err(error.into()),
        };
        let frame = tokio::time::timeout(TIMEOUT, recv.read_to_end(protocol::FRAME_LEN)).await??;
        protocol::decode_probe(&frame)?;
        send.write_all(&frame).await?;
        send.finish()?;
    }
    endpoint.wait_idle().await;
    Ok(())
}

async fn measure(
    address: SocketAddr,
    cert: CertificateDer<'static>,
    count: usize,
) -> Result<Summary> {
    if !(1..=100_000).contains(&count) {
        return Err("samples must be 1..=100000".into());
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.add(cert)?;
    let bind = if address.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let mut endpoint = Endpoint::client(bind.parse()?)?;
    endpoint.set_default_client_config(ClientConfig::with_root_certificates(Arc::new(roots))?);
    let connection =
        tokio::time::timeout(TIMEOUT, endpoint.connect(address, "localhost")?).await??;
    let mut samples = Vec::with_capacity(count);
    for sequence in 0..count + 10 {
        let start = Instant::now();
        let exchange = async {
            let (mut send, mut recv) = connection.open_bi().await?;
            send.write_all(&protocol::encode_probe(sequence as u64))
                .await?;
            send.finish()?;
            let frame = recv.read_to_end(protocol::FRAME_LEN).await?;
            if protocol::decode_probe(&frame)? != sequence as u64 {
                return Err("probe mismatch".into());
            }
            Ok::<_, Box<dyn Error + Send + Sync>>(())
        };
        tokio::time::timeout(TIMEOUT, exchange).await??;
        if sequence >= 10 {
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    connection.close(0u32.into(), b"probe complete");
    endpoint.wait_idle().await;
    summarize(samples)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("bench") => {
            let count = args.get(1).map(|v| v.parse()).transpose()?.unwrap_or(1000);
            let (endpoint, cert) = server("127.0.0.1:0".parse()?, None)?;
            let address = endpoint.local_addr()?;
            let task = tokio::spawn(echo(endpoint));
            let summary = measure(address, cert, count).await?;
            task.await??;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        Some("bench-impaired") if args.len() == 4 => {
            let policy = Impairment::new(args[2].parse()?, args[3].parse()?)?;
            let summary = benchmark(args[1].parse()?, policy).await?;
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "mode": "loopback UDP relay; deterministic per-packet loss and serial jitter",
                "loss_percent": policy.loss_percent, "jitter_ms": policy.jitter_ms, "rtt": summary
            }))?);
        }
        Some("quic-server") if args.len() == 3 => {
            let (endpoint, _) = server(args[1].parse()?, Some(Path::new(&args[2])))?;
            eprintln!("M0 echo only; one client; 10s inactivity timeout; no production identity. Listening {}", endpoint.local_addr()?);
            echo(endpoint).await?;
        }
        Some("quic-client") if args.len() == 4 => {
            let cert = CertificateDer::from(std::fs::read(&args[2])?);
            println!("{}", serde_json::to_string_pretty(&measure(args[1].parse()?, cert, args[3].parse()?).await?)?);
        }
        _ => return Err("usage: cargo xtask bench [samples] | bench-impaired <samples> <loss-percent> <jitter-ms> | quic-server <bind:port> <new-cert.der> | quic-client <host:port> <cert.der> <samples>".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impairment_rejects_unbounded_settings() {
        assert!(Impairment::new(101, 0).is_err());
        assert!(Impairment::new(0, 1001).is_err());
        let policy = Impairment::new(10, 7).unwrap();
        assert_eq!((1..=100).filter(|n| policy.drops(*n)).count(), 10);
        assert!((1..=100).all(|n| policy.delay(n) <= Duration::from_millis(7)));
    }

    #[tokio::test]
    async fn quic_recovers_through_real_udp_loss_and_jitter() {
        assert_eq!(
            benchmark(10, Impairment::new(1, 2).unwrap())
                .await
                .unwrap()
                .samples,
            10
        );
    }

    #[test]
    fn nearest_rank_percentiles_and_input_validation() {
        let summary = summarize((1..=100).rev().map(f64::from).collect()).unwrap();
        assert_eq!(
            (summary.p50_ms, summary.p95_ms, summary.p99_ms),
            (50.0, 95.0, 99.0)
        );
        assert_eq!(summarize(vec![7.0]).unwrap().p95_ms, 7.0);
        for values in [vec![], vec![f64::NAN], vec![f64::INFINITY], vec![-1.0]] {
            assert!(summarize(values).is_err());
        }
    }

    #[tokio::test]
    async fn authenticated_quic_echo() {
        let (endpoint, cert) = server("127.0.0.1:0".parse().unwrap(), None).unwrap();
        let address = endpoint.local_addr().unwrap();
        let task = tokio::spawn(echo(endpoint));
        assert_eq!(measure(address, cert, 5).await.unwrap().samples, 5);
        task.await.unwrap().unwrap();
    }
}
