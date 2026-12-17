#![no_std]
#![no_main]

use aya_ebpf::{
    helpers::bpf_get_current_cgroup_id,
    macros::{cgroup_sock_addr, map},
    maps::{HashMap, RingBuf},
    programs::SockAddrContext,
    EbpfContext,
};
use vera_common::{connection_key, ConnectEvent, ConnectionKey, MAX_DENIED_CONNECTIONS};

#[map]
static EVENTS: RingBuf = RingBuf::with_byte_size(256 * 1024, 0);

#[map]
static DENY: HashMap<ConnectionKey, u8> =
    HashMap::with_max_entries(MAX_DENIED_CONNECTIONS as u32, 0);

#[cgroup_sock_addr(connect4)]
pub fn connect4(ctx: SockAddrContext) -> i32 {
    // SAFETY: the kernel supplies a valid bpf_sock_addr for this hook.
    let address = unsafe { &*ctx.sock_addr };
    // connect4 also handles other protocols; this policy covers only TCP.
    if address.protocol != 6 {
        return 1;
    }
    // SAFETY: this helper takes no pointers and is supported by this hook.
    let cgroup_id = unsafe { bpf_get_current_cgroup_id() };
    // Preserve the address octets from the network-order sockaddr field.
    let key = connection_key(cgroup_id, address.user_ip4.to_ne_bytes());
    // Only check key presence; never dereference a potentially changing map value.
    let denied = DENY.get_ptr(&key).is_some();
    if let Some(mut slot) = EVENTS.reserve::<ConnectEvent>(0) {
        slot.write(ConnectEvent {
            cgroup_id,
            pid: ctx.tgid(),
            address: address.user_ip4.to_ne_bytes(),
            port: u16::from_be(address.user_port as u16),
            denied: denied as u8,
            padding: [0; 5],
            command: ctx.command().unwrap_or([0; 16]),
        });
        slot.submit(0);
    }
    // Enforcement must not depend on space in the event ring buffer.
    // Returning 0 rejects connect with EPERM; 1 lets kernel processing continue.
    if denied {
        0
    } else {
        1
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[link_section = "license"]
#[no_mangle]
static LICENSE: [u8; 4] = *b"GPL\0";
