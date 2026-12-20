use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use anyhow::Result;

/// Default local loopback port used for Slufy `/O` single-instance IPC handoff.
pub const DEFAULT_INSTANCE_IPC_PORT: u16 = 47_831;

/// Maximum accepted byte length for a single local IPC handoff payload.
pub const MAX_HANDOFF_BYTES: u64 = 4096;

#[derive(Debug)]
pub enum InstanceAcquireResult {
    Primary(SingleInstanceGuard),
    HandedOffToPrimary,
}

#[derive(Debug)]
pub struct SingleInstanceGuard {
    listener: TcpListener,
    pub port: u16,
}

impl SingleInstanceGuard {
    /// Non-blocking poll for any incoming `/O` directory handoff message from a secondary launch.
    pub fn poll_handoff_message(&self) -> Option<String> {
        let _ = self.listener.set_nonblocking(true);
        if let Ok((stream, _)) = self.listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut msg = String::new();
            if stream
                .take(MAX_HANDOFF_BYTES)
                .read_to_string(&mut msg)
                .is_ok()
            {
                let trimmed = msg.trim().to_string();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
        None
    }
}

/// Acquires a single-instance loopback socket lock or hands off `payload` to the running instance.
pub fn try_acquire_or_handoff(port: u16, payload: &str) -> Result<InstanceAcquireResult> {
    let addr = format!("127.0.0.1:{port}");
    match TcpListener::bind(&addr) {
        Ok(listener) => {
            let actual_port = listener.local_addr()?.port();
            let _ = listener.set_nonblocking(true);
            Ok(InstanceAcquireResult::Primary(SingleInstanceGuard {
                listener,
                port: actual_port,
            }))
        }
        Err(_) => {
            if let Ok(mut stream) = TcpStream::connect(&addr) {
                let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
                let _ = stream.write_all(payload.as_bytes());
                let _ = stream.flush();
                return Ok(InstanceAcquireResult::HandedOffToPrimary);
            }
            // Fallback: ephemeral bind if port was transiently busy
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let actual_port = listener.local_addr()?.port();
            let _ = listener.set_nonblocking(true);
            Ok(InstanceAcquireResult::Primary(SingleInstanceGuard {
                listener,
                port: actual_port,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_primary_receives_secondary_handoff() {
        // Bind an ephemeral port first to get a guaranteed free port, then test lock + handoff.
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let guard = match try_acquire_or_handoff(port, "init").unwrap() {
            InstanceAcquireResult::Primary(g) => g,
            InstanceAcquireResult::HandedOffToPrimary => panic!("expected primary"),
        };

        let second = try_acquire_or_handoff(port, "/L=C:\\Workspace\\SampleProject").unwrap();
        assert!(matches!(second, InstanceAcquireResult::HandedOffToPrimary));

        let received = guard.poll_handoff_message();
        assert_eq!(received.as_deref(), Some("/L=C:\\Workspace\\SampleProject"));

        let oversized = "A".repeat((MAX_HANDOFF_BYTES as usize) + 512);
        let third = try_acquire_or_handoff(port, &oversized).unwrap();
        assert!(matches!(third, InstanceAcquireResult::HandedOffToPrimary));
        let capped = guard.poll_handoff_message().unwrap();
        assert_eq!(capped.len(), MAX_HANDOFF_BYTES as usize);
    }
}
