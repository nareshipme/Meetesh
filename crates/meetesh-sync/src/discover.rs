//! Finding the laptop again after its address changed (a new Wi-Fi lease, another network).
//!
//! The phone knows the laptop's certificate fingerprint, so it can try the likely addresses and keep only the one that
//! answers with that exact certificate. Nothing is trusted by address: a stranger's machine on the same network fails
//! the fingerprint check and is skipped.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use tokio::task::JoinSet;

use crate::connect;

/// How long one address gets to answer.
const PROBE: Duration = Duration::from_millis(600);
/// How many addresses are tried at once.
const AT_ONCE: usize = 64;

/// The first of `candidates` that answers with the certificate `fingerprint`.
pub async fn find_among(candidates: Vec<SocketAddr>, fingerprint: &str) -> Option<SocketAddr> {
    let mut todo = candidates.into_iter();
    let mut running = JoinSet::new();
    let fp = fingerprint.to_string();
    loop {
        while running.len() < AT_ONCE {
            let Some(addr) = todo.next() else { break };
            let fp = fp.clone();
            running.spawn(async move {
                match tokio::time::timeout(PROBE, connect(&addr.to_string(), &fp)).await {
                    Ok(Ok(_)) => Some(addr),
                    _ => None,
                }
            });
        }
        match running.join_next().await {
            None => return None,
            Some(Ok(Some(addr))) => return Some(addr), // dropping the set cancels the rest
            Some(_) => {}
        }
    }
}

/// Every other address in the /24 network of `own`, on `port`.
pub fn neighbours(own: Ipv4Addr, port: u16) -> Vec<SocketAddr> {
    let [a, b, c, d] = own.octets();
    (1..=254u8).filter(|h| *h != d).map(|h| SocketAddr::from(([a, b, c, h], port))).collect()
}

/// Look for the laptop on the phone's own network. `None` when the phone has no address or nothing answered.
pub async fn find_laptop(port: u16, fingerprint: &str) -> Option<SocketAddr> {
    let own = crate::lan_address()?;
    find_among(neighbours(own, port), fingerprint).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neighbours_are_the_other_253_addresses_of_the_network() {
        let n = neighbours(Ipv4Addr::new(192, 168, 1, 20), 47890);
        assert_eq!(n.len(), 253);
        assert!(!n.contains(&"192.168.1.20:47890".parse().unwrap()));
        assert!(n.contains(&"192.168.1.1:47890".parse().unwrap()) && n.contains(&"192.168.1.254:47890".parse().unwrap()));
    }
}
