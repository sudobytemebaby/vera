#![no_std]

/// Fixed layout shared by the kernel program and the observer.
/// Explicit padding ensures every byte written to the ring buffer is initialized.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ConnectEvent {
    pub cgroup_id: u64,
    pub pid: u32,
    pub address: [u8; 4],
    pub port: u16,
    pub padding: [u8; 6],
    pub command: [u8; 16],
}

const _: () = assert!(core::mem::size_of::<ConnectEvent>() == 40);

impl ConnectEvent {
    /// Decode a kernel event without requiring the byte slice to be aligned.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != core::mem::size_of::<Self>() {
            return None;
        }
        // SAFETY: the length was checked and every field accepts any bit pattern.
        // The returned value owns a copy, independent of the ring buffer memory.
        Some(unsafe { bytes.as_ptr().cast::<Self>().read_unaligned() })
    }
}

#[cfg(test)]
mod tests {
    use super::ConnectEvent;

    fn event_bytes() -> [u8; 40] {
        let mut bytes = [0; 40];
        bytes[0..8].copy_from_slice(&42_u64.to_ne_bytes());
        bytes[8..12].copy_from_slice(&1234_u32.to_ne_bytes());
        bytes[12..16].copy_from_slice(&[10, 0, 0, 9]);
        bytes[16..18].copy_from_slice(&50051_u16.to_ne_bytes());
        bytes[24..28].copy_from_slice(b"curl");
        bytes
    }

    #[test]
    fn decodes_the_kernel_event_layout() {
        let event = ConnectEvent::from_bytes(&event_bytes()).unwrap();
        assert_eq!(event.cgroup_id, 42);
        assert_eq!(event.pid, 1234);
        assert_eq!(event.address, [10, 0, 0, 9]);
        assert_eq!(event.port, 50051);
        assert_eq!(&event.command[..4], b"curl");
    }

    #[test]
    fn rejects_truncated_and_oversized_events() {
        assert!(ConnectEvent::from_bytes(&[]).is_none());
        assert!(ConnectEvent::from_bytes(&[0; 39]).is_none());
        assert!(ConnectEvent::from_bytes(&[0; 41]).is_none());
    }

    #[test]
    fn accepts_unaligned_event_bytes() {
        #[repr(align(8))]
        struct Buffer([u8; 41]);
        let mut buffer = Buffer([0; 41]);
        buffer.0[1..].copy_from_slice(&event_bytes());
        let event = ConnectEvent::from_bytes(&buffer.0[1..]).unwrap();
        assert_eq!(event.pid, 1234);
        assert_eq!(event.port, 50051);
    }
}
