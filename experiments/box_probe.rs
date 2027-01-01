//! Synthetic isolation checks. Only contact the local test listener.
use std::{
    env,
    fs::{File, OpenOptions},
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 1 {
        std::process::exit(2);
    }
    if args[0] == "pipe" {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::io::stdin()
            .take(524289)
            .read_to_end(&mut bytes)
            .unwrap();
        if bytes != vec![0x5a; 524288] {
            std::process::exit(3);
        }
        println!("received");
        return;
    }
    if args[0] == "timeout" {
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let loopback = SocketAddr::from((Ipv4Addr::LOCALHOST, args[0].parse::<u16>().unwrap()));
    let denied = |result: std::io::Result<File>| {
        result.is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
    };
    println!(
        "{} {} {} {} {}",
        File::open("control.bin").is_ok(),
        denied(OpenOptions::new().write(true).open("control.bin")),
        denied(File::open("../private.bin")),
        env::var_os("PETR_MAIL_SYNTHETIC_MARKER").is_none(),
        match TcpStream::connect_timeout(&loopback, Duration::from_secs(3)) {
            Ok(_) => "connected",
            Err(e) if e.kind() == ErrorKind::PermissionDenied => "denied",
            Err(e) if e.kind() == ErrorKind::TimedOut => "timed_out",
            Err(_) => "other_error",
        }
    );
}
