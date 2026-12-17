//! Iroh Minimal enables authenticated QUIC and NAT traversal without a
//! directory lookup. Only signed relay codes resolve to a relay URL.
use super::{
    CONNECT, DEADLINE, Dial, Event, MAX_LINKS, Sink, check_size, links::Outbound, random_id,
};
use crate::policy::{RelaySet, Route};
use anyhow::{Context, Result, ensure};
use iroh::{
    Endpoint, EndpointAddr, SecretKey,
    endpoint::{Connection, QuicTransportConfig, RecvStream, SendStream, presets},
};
use std::time::Duration;
use tokio::{
    sync::mpsc,
    task::JoinSet,
    time::{interval, timeout},
};

const ALPN: &[u8] = b"p2p-room/1";
type Stream = (SendStream, RecvStream);
type Open = (Connection, Stream, Stream);

#[derive(Debug)]
pub(super) struct Denied;
impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Relay denied access")
    }
}
impl std::error::Error for Denied {}

fn builder(key: SecretKey, relay_only: bool, relays: &RelaySet) -> iroh::endpoint::Builder {
    let mut transport = QuicTransportConfig::builder();
    if !relay_only {
        // Retire a silent direct path before a blocked stream write hits its
        // five-second deadline. QUIC extends this on high-RTT paths. Iroh
        // keeps a longer timeout on the relay so it can reconnect in place.
        transport = transport
            .default_path_max_idle_timeout(Duration::from_millis(950))
            .default_path_keep_alive_interval(Duration::from_millis(350));
    }
    let config = transport
        .max_concurrent_bidi_streams(2u32.into())
        .max_concurrent_uni_streams(0u32.into())
        .stream_receive_window(2_100_000u32.into())
        .receive_window(3_145_728u32.into())
        .send_window(1_048_576)
        // Frames arrive in bursts. With a variable uplink delay, three
        // later packet numbers can arrive well before an earlier one.
        // Keep a 1 MiB flight window for high-bitrate, long-RTT paths.
        .packet_threshold(12)
        .time_threshold(1.35)
        .datagram_receive_buffer_size(Some(32768))
        .datagram_send_buffer_size(8192)
        .build();
    Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(relays.mode())
        .transport_config(config)
}
async fn start(key: SecretKey, relay_only: bool, relays: &RelaySet) -> Result<Endpoint> {
    let mut endpoint = builder(key, relay_only, relays);
    #[cfg(feature = "custom-relays")]
    if let Some(trust) = relays.custom.as_ref().and_then(|p| p.trust.clone()) {
        endpoint = endpoint.ca_tls_config(trust);
    }
    if relay_only {
        endpoint = endpoint.clear_ip_transports();
    }
    let endpoint = endpoint.bind().await?;
    if relay_only {
        ensure!(endpoint.bound_sockets().is_empty(), "Unexpected IP socket");
    }
    #[cfg(feature = "custom-relays")]
    if relays.custom.as_ref().is_some_and(|p| p.token.is_some()) {
        use iroh::Watcher;
        let mut status = endpoint.home_relay_status();
        loop {
            if status
                .get()
                .iter()
                .any(|r| r.auth_denied_reason().is_some())
            {
                return Err(Denied.into());
            }
            tokio::select! {
                _=endpoint.online()=>break,
                next=status.updated()=>{ next.context("Relay status closed")?; }
            }
        }
        return Ok(endpoint);
    }
    endpoint.online().await;
    Ok(endpoint)
}

fn route(ep: &Endpoint, relays: &RelaySet) -> Result<Route> {
    let addr = ep.addr();
    Route::internet(addr.relay_urls().next().context("No home relay")?, relays)
}

pub(super) async fn run(
    key: SecretKey,
    relays: RelaySet,
    relay_only: bool,
    mut requests: mpsc::Receiver<Dial>,
    sink: Sink,
) -> Result<()> {
    let ep = tokio::select! {
        result=timeout(CONNECT,start(key,relay_only,&relays))=>result??,
        _=requests.recv()=>return Ok(()),
    };
    let mut current = route(&ep, &relays)?;
    sink.emit(Event::Ready(current.clone()))?;
    let mut jobs = JoinSet::new();
    let mut tokens = 16;
    let mut refill = interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            biased;
            _=refill.tick()=>{
                tokens=16;
                if let Ok(r)=route(&ep,&relays) && r!=current {
                    current=r;
                    sink.emit(Event::Ready(current.clone()))?;
                }
            }
            _=jobs.join_next(),if !jobs.is_empty()=>{},
            request=requests.recv()=>{
                let Some(Dial{peer,route:Route::Quic(code)})=request else{break};
                if jobs.len()>=MAX_LINKS{
                    let _=sink.emit(Event::DialFailed(peer));
                    continue;
                }
                let ep=ep.clone();
                let sink=sink.clone();
                let url=relays.relay(&code);
                jobs.spawn(async move{
                    let result=timeout(CONNECT,async{
                        let addr=EndpointAddr::new(peer).with_relay_url(url?);
                        let conn=ep.connect(addr,ALPN).await?;
                        ensure!(peer==conn.remote_id(),"Unexpected endpoint");
                        negotiate(conn,true).await
                    }).await;
                    if let Ok(Ok(open))=result{exchange(sink,open,true).await;}
                    else{let _=sink.emit(Event::DialFailed(peer));}
                });
            }
            client=ep.accept()=>{
                let Some(request)=client else{break};
                if jobs.len()>=MAX_LINKS || tokens==0 {request.refuse(); continue;}
                tokens-=1;
                let sink=sink.clone();
                jobs.spawn(async move{
                    if let Ok(Ok(open))=timeout(Duration::from_secs(10),async{
                        negotiate(request.await?,false).await
                    }).await{exchange(sink,open,false).await;}
                });
            }
        }
    }
    jobs.shutdown().await;
    ep.close().await;
    Ok(())
}

async fn lane(conn: &Connection, outgoing: bool, tag: u8) -> Result<Stream> {
    let pair = if outgoing {
        let mut pair = conn.open_bi().await?;
        pair.0.write_all(&[tag]).await?;
        pair
    } else {
        let mut pair = conn.accept_bi().await?;
        let mut value = [0];
        pair.1.read_exact(&mut value).await?;
        ensure!(value == [tag], "Unexpected QUIC stream");
        pair
    };
    pair.0.set_priority(if tag == 0 { 8 } else { 0 })?;
    Ok(pair)
}

async fn negotiate(conn: Connection, outgoing: bool) -> Result<Open> {
    let ctrl = lane(&conn, outgoing, 0).await?;
    let video = lane(&conn, outgoing, 2).await?;
    Ok((conn, ctrl, video))
}

async fn read(sink: &Sink, id: u64, mut rx: RecvStream, tag: u8) -> Result<()> {
    loop {
        let mut header = [0; 4];
        rx.read_exact(&mut header).await?;
        let n = u32::from_be_bytes(header) as usize;
        check_size(n, Some(tag))?;
        let mut frame = vec![0; n];
        timeout(DEADLINE, rx.read_exact(&mut frame)).await??;
        ensure!(frame[0] == tag, "Bad data lane");
        sink.packet(id, frame)?;
    }
}

async fn write(mut rx: mpsc::Receiver<Outbound>, mut tx: SendStream) -> Result<()> {
    while let Some(frame) = rx.recv().await {
        timeout(DEADLINE, async {
            tx.write_all(&(frame.bytes.len() as u32).to_be_bytes())
                .await?;
            tx.write_all(&frame.bytes).await
        })
        .await??;
    }
    let _ = tx.finish();
    Ok(())
}

async fn sound(
    conn: &Connection,
    mut rx: mpsc::Receiver<Outbound>,
    sink: &Sink,
    id: u64,
) -> Result<()> {
    loop {
        tokio::select! {
            frame=rx.recv()=>{
                let Some(frame)=frame else{break};
                conn.send_datagram(frame.bytes.to_vec().into())?;
            }
            data=conn.read_datagram()=>{
                let packet=data?;
                check_size(packet.len(),Some(1))?;
                ensure!(packet[0]==1,"Bad datagram");
                sink.packet(id,packet.to_vec())?;
            }
        }
    }
    Ok(())
}

async fn path_stats(conn: &Connection, sink: &Sink, id: u64) {
    let mut tick = interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        let stats = conn.stats();
        if let Some(path) = conn.paths().iter().find(|p| p.is_selected()) {
            let _ = sink.emit(Event::Path {
                id,
                relay: path.is_relay(),
                sent: stats.sent_packets,
                lost: stats.lost_packets,
            });
        }
    }
}

async fn exchange(sink: Sink, (conn, ctrl, video): Open, outgoing: bool) {
    let id = random_id();
    let Ok(lanes) = sink.open(id, conn.remote_id(), outgoing, None) else {
        return;
    };
    tokio::select! {
        _=write(lanes.control,ctrl.0)=>{},
        _=read(&sink,id,ctrl.1,0)=>{},
        _=write(lanes.video,video.0)=>{},
        _=read(&sink,id,video.1,2)=>{},
        _=sound(&conn,lanes.audio,&sink,id)=>{},
        _=path_stats(&conn,&sink,id)=>{},
    }
    conn.close(0u32.into(), b"");
    let _ = sink.emit(Event::Gone { id });
}

#[cfg(test)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires public relays, synthetic bytes only"]
async fn all_three_lanes_work_when_direct_transport_is_disabled() -> Result<()> {
    use crate::{identity::decode, wire::Op};
    use crossbeam_channel::bounded;
    use std::sync::Arc;
    let relays = RelaySet::default();
    // No local or public UDP paths. Both test endpoints must use a relay.
    let (a, b) = timeout(CONNECT, async {
        tokio::try_join!(
            start(SecretKey::generate(), true, &relays),
            start(SecretKey::generate(), true, &relays)
        )
    })
    .await??;
    for endpoint in [&a, &b] {
        assert!(endpoint.addr().ip_addrs().next().is_none());
        assert!(endpoint.bound_sockets().is_empty());
    }
    let (outgoing, incoming) = timeout(Duration::from_secs(28), async {
        let Route::Quic(id) = route(&a, &relays)? else {
            anyhow::bail!("Missing relay")
        };
        let addr = EndpointAddr::new(a.id()).with_relay_url(relays.relay(&id)?);
        tokio::try_join!(
            async { negotiate(b.connect(addr, ALPN).await?, true).await },
            async { negotiate(a.accept().await.context("No incoming peer")?.await?, false).await },
        )
    })
    .await??;
    let (tx, rx) = bounded(24);
    let (sx, sy) = bounded(24);
    let sender = tokio::spawn(exchange(Sink::new(tx), outgoing, true));
    let receiver = tokio::spawn(exchange(Sink::new(sx), incoming, false));
    let checked = tokio::task::spawn_blocking(move || -> Result<()> {
        let Event::Opened(link) = rx.recv_timeout(DEADLINE)? else {
            anyhow::bail!("Missing sender")
        };
        let Event::Opened(_link) = sy.recv_timeout(DEADLINE)? else {
            anyhow::bail!("Missing receiver")
        };
        let v: serde_json::Value = serde_json::from_str(include_str!("../../tests/vectors.json"))?;
        let frames: [Arc<[u8]>; 3] = [
            Op::Ping { nonce: 7 }.pack()?,
            decode(v["voice"].as_str().unwrap())?.into(),
            decode(v["video"].as_str().unwrap())?.into(),
        ];
        for frame in &frames {
            ensure!(link.offer(frame.clone()));
        }
        let (mut lanes, mut relayed) = ([false; 3], false);
        let until = std::time::Instant::now() + Duration::from_secs(8);
        while !relayed || !lanes.into_iter().all(|delivered| delivered) {
            match sy.recv_deadline(until)? {
                Event::Packet { bytes, .. } => {
                    let tag = bytes[0] as usize;
                    assert_eq!(frames[tag].as_ref(), bytes);
                    lanes[tag] = true;
                }
                Event::Path { relay, .. } => {
                    ensure!(relay);
                    relayed = true;
                }
                _ => anyhow::bail!("Relay interrupted"),
            }
        }
        Ok(())
    })
    .await?;
    sender.abort();
    receiver.abort();
    tokio::join!(a.close(), b.close());
    checked
}
