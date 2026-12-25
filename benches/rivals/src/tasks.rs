//! Tokio, on one thread.

use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::{JoinSet, LocalSet};

pub fn races() -> Vec<crate::Race> {
    vec![("channels", "tokio", channels), ("echo", "tokio", echo), ("echo_cores", "tokio", echo_cores), ("tasks", "tokio", tasks)]
}

fn run(main: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    LocalSet::new().block_on(&runtime, main);
}

fn channels() {
    async fn send_all(numbers: mpsc::Sender<u64>, start: u64) {
        for n in 0..100000 {
            numbers.send(start + n).await.unwrap();
        }
    }
    run(async {
        let (to_small, mut small) = mpsc::channel(64);
        let (to_large, mut large) = mpsc::channel(64);
        for i in 0..4 {
            tokio::task::spawn_local(send_all(to_small.clone(), i));
            tokio::task::spawn_local(send_all(to_large.clone(), i * 1000000));
        }
        let mut sum = 0;
        for _ in 0..800000 {
            tokio::select! {
                biased;
                Some(n) = small.recv() => sum += n,
                Some(n) = large.recv() => sum += n,
            }
        }
        println!("{sum}");
    });
}

async fn send_back(mut socket: TcpStream) {
    let mut buffer = vec![0; 8192];
    loop {
        let count = socket.read(&mut buffer).await.unwrap();
        if count == 0 {
            return;
        }
        socket.write_all(&buffer[..count]).await.unwrap();
    }
}
async fn ask(address: std::net::SocketAddr, rounds: usize) -> usize {
    let mut socket = TcpStream::connect(address).await.unwrap();
    socket.set_nodelay(true).unwrap();
    let (message, mut buffer, mut total) = ([7; 64], vec![0; 8192], 0);
    for _ in 0..rounds {
        socket.write_all(&message).await.unwrap();
        let mut left = message.len();
        while left > 0 {
            let count = socket.read(&mut buffer).await.unwrap();
            left -= count;
            total += count;
        }
    }
    total
}
fn echo_cores() {
    tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let count = 7 * std::thread::available_parallelism().unwrap().get();
        let mut clients = JoinSet::new();
        let mut servers = JoinSet::new();
        for _ in 0..count {
            clients.spawn(ask(address, 2000));
        }
        for _ in 0..count {
            let (socket, _) = listener.accept().await.unwrap();
            socket.set_nodelay(true).unwrap();
            servers.spawn(send_back(socket));
        }
        println!("{}", clients.join_all().await.iter().sum::<usize>());
        servers.join_all().await;
    });
}

fn echo() {
    run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut clients = JoinSet::new();
        let mut servers = JoinSet::new();
        for _ in 0..50 {
            clients.spawn_local(ask(address, 400));
        }
        for _ in 0..50 {
            let (socket, _) = listener.accept().await.unwrap();
            socket.set_nodelay(true).unwrap();
            servers.spawn_local(send_back(socket));
        }
        println!("{}", clients.join_all().await.iter().sum::<usize>());
        servers.join_all().await;
    });
}

fn tasks() {
    async fn work(n: u64) -> u64 {
        tokio::time::sleep(Duration::from_millis(n % 5)).await;
        let (a, b) = tokio::join!(double(n), double(n + 1));
        a + b
    }
    async fn double(n: u64) -> u64 { n * 2 }
    run(async {
        let mut sum = 0;
        for round in 0..10 {
            let works: Vec<_> = (0..20000).map(|n| tokio::task::spawn_local(work(n + round))).collect();
            for work in works {
                sum += work.await.unwrap();
            }
        }
        println!("{sum}");
    });
}
