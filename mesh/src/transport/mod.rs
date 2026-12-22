//! An authenticated transport carries bounded messages. Membership is verified
//! separately by the application layer, even after a successful handshake.
mod internet;
mod lan;
mod protected;
use anyhow::{Context, Result, ensure};
pub const MAX_CONTROL: usize = 128 * 1024;
pub const MAX_FRAME: usize = crate::flv::MAX_PACKET + 192;
const MAX_AUDIO: usize = 448;
pub(crate) fn check_size(len: usize, tag: Option<u8>) -> Result<()> {
    let cap = match tag {
        Some(0) => MAX_CONTROL,
        Some(1) => MAX_AUDIO,
        Some(2) => MAX_FRAME,
        _ => 0,
    };
    ensure!((2..=cap).contains(&len), "Invalid record type or size");
    Ok(())
}

mod links;
use crate::{LocalAddress, Policy, identity::random_id, policy::Route};
use anyhow::anyhow;
use crossbeam_channel::{Receiver, bounded};
use iroh::{PublicKey, SecretKey};
use links::Sink;
pub(crate) use links::{Event, Pipe};
use room_model::MAX_PEOPLE;
use std::{
    net::{IpAddr, SocketAddrV4},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    net::TcpListener,
    runtime::{Builder, Runtime},
    sync::mpsc,
    task::JoinSet,
    time::{interval, timeout},
};

const DEADLINE: Duration = Duration::from_secs(5);
const CONNECT: Duration = Duration::from_secs(18);
const MAX_LINKS: usize = MAX_PEOPLE * 2 + 4;
struct Dial {
    peer: PublicKey,
    route: Route,
}

pub(crate) struct Network {
    pub relays: crate::RelaySet,
    pub rx: Receiver<Event>,
    dropped: Arc<AtomicU64>,
    dial: mpsc::Sender<Dial>,
    policy: Policy,
    local: LocalAddress,
    me: PublicKey,
}

fn runtime() -> Result<&'static Runtime> {
    static RT: OnceLock<std::io::Result<Runtime>> = OnceLock::new();
    RT.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(3)
            .thread_name("peer-rooms-io")
            .enable_all()
            .build()
    })
    .as_ref()
    .map_err(|_| anyhow!("Falha ao iniciar a rede."))
}

impl Network {
    pub fn start(
        key: SecretKey,
        server: PublicKey,
        policy: Policy,
        local: LocalAddress,
        choices: crate::Choices,
        relays: crate::RelaySet,
    ) -> Result<Self> {
        let (dial, requests) = mpsc::channel(MAX_LINKS);
        let (tx, rx) = bounded(links::INBOX_EVENTS);
        let sink = Sink::new(tx);
        let dropped = sink.dropped.clone();
        let me = key.public();
        let identity = protected::Identity::new(key, server);
        ensure!(
            !(policy == Policy::Isolated && choices.relay_only),
            "Somente relay não permite conexões diretas da rede local."
        );
        match policy {
            Policy::Isolated => {
                local.check()?;
                runtime()?.spawn(async move {
                    if tcp(identity,local,requests,sink.clone()).await.is_err(){
                        let _=sink.emit(Event::Unavailable("Não foi possível abrir a porta nesta rede. Confira o adaptador e tente novamente."));
                    }
                });
            }
            _ => {
                ensure!(
                    choices.internet,
                    "A conexão à internet está desativada neste dispositivo."
                );
                let selected = relays.clone();
                runtime()?.spawn(async move {
                    if let Err(error) = internet::run(identity, selected, choices.relay_only, requests, sink.clone()).await {
                        let message = if error.is::<internet::Denied>() {
                            "O relay recusou a conexão. Confira o código da rede e o limite de participantes com o operador."
                        } else {
                            "Sem resposta da rede de internet. Confira a conexão ou crie um servidor isolado."
                        };
                        let _=sink.emit(Event::Unavailable(message));
                    }
                });
            }
        }
        Ok(Self {
            relays,
            rx,
            dropped,
            dial,
            policy,
            local,
            me,
        })
    }

    pub fn take_dropped(&self) -> u64 {
        self.dropped.swap(0, Ordering::Relaxed)
    }

    pub fn dial(&self, peer: PublicKey, route: Route) -> Result<()> {
        ensure!(peer != self.me, "Self connection");
        route.validate(self.policy, Some(self.local), &self.relays)?;
        self.dial
            .try_send(Dial { peer, route })
            .map_err(|_| anyhow!("Aguardando vaga para conectar."))
    }
}

async fn tcp(
    key: protected::Identity,
    local: LocalAddress,
    mut requests: mpsc::Receiver<Dial>,
    sink: Sink,
) -> Result<()> {
    let bind = |port| TcpListener::bind(SocketAddrV4::new(local.ip, port));
    let listener = match bind(local.port).await {
        Err(e) if local.port != 0 && e.kind() == std::io::ErrorKind::AddrInUse => bind(0).await?,
        other => other?,
    };
    let bound = SocketAddrV4::new(local.ip, listener.local_addr()?.port());
    sink.emit(Event::Ready(Route::Lan(bound)))?;
    let mut jobs = JoinSet::new();
    let mut tokens = 16;
    let mut refill = interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            biased;
            _=refill.tick()=>tokens=16,
            _=jobs.join_next(),if !jobs.is_empty()=>{},
            request=requests.recv()=>{
                let Some(Dial{peer,route:Route::Lan(addr)})=request else{break};
                if jobs.len()>=MAX_LINKS || addr==bound {
                    let _=sink.emit(Event::DialFailed(peer));
                    continue;
                }
                let (sink,key)=(sink.clone(),key.clone());
                jobs.spawn(async move{
                    let result=timeout(DEADLINE,async{
                        let stream=lan::dial(local.ip,addr).await?;
                        lan::establish(stream,&key,Some(peer)).await.context(protected::Rejected)
                    }).await;
                    if let Ok(Ok((peer,rx,tx)))=result{
                        tcp_peer(sink,peer,true,*addr.ip(),rx,tx).await;
                    }else if matches!(result,Ok(Err(ref e)) if protected::Rejected::is_failure(e)) {
                        let _=sink.emit(Event::ProtectionFailed(peer));
                    }else{let _=sink.emit(Event::DialFailed(peer));}
                });
            }
            client=listener.accept()=>{
                let (stream,addr)=client?;
                let IpAddr::V4(ip)=addr.ip() else{continue};
                if (!ip.is_private() && !ip.is_loopback()) || tokens==0 || jobs.len()>=MAX_LINKS {continue;}
                tokens-=1;
                let (sink,key)=(sink.clone(),key.clone());
                jobs.spawn(async move {
                    if let Ok(Ok((peer,rx,tx)))=timeout(DEADLINE,lan::establish(stream,&key,None)).await{
                        tcp_peer(sink,peer,false,ip,rx,tx).await;
                    }
                });
            }
        }
    }
    jobs.shutdown().await;
    Ok(())
}

async fn tcp_peer(
    sink: Sink,
    peer: PublicKey,
    outgoing: bool,
    ip: std::net::Ipv4Addr,
    mut rx: lan::Reader,
    mut tx: lan::Writer,
) {
    let id = random_id();
    let Ok(mut lanes) = sink.open(id, peer, outgoing, Some(ip)) else {
        return;
    };
    let send = async {
        loop {
            let packet = lanes.next().await?;
            if !packet.allowed() {
                continue;
            }
            timeout(DEADLINE, tx.packet(&packet.bytes)).await??;
        }
        #[allow(unreachable_code)]
        anyhow::Ok(())
    };
    let receive = async {
        loop {
            sink.packet(id, rx.packet().await?)?;
        }
        #[allow(unreachable_code)]
        anyhow::Ok(())
    };
    let result = tokio::select! {r=send=>r,r=receive=>r};
    let _ = sink.emit(Event::Gone { id });
    if matches!(result,Err(ref e) if e.is::<snow::Error>()) {
        let _ = sink.emit(Event::ProtectionFailed(peer));
    }
}
#[cfg(test)]
mod tests;
