#![no_std]
#![no_main]

use aya_ebpf::{
    helpers::bpf_get_current_cgroup_id,
    macros::{cgroup_sock_addr, map},
    maps::RingBuf,
    programs::SockAddrContext,
    EbpfContext,
};
use vera_common::ConnectEvent;

#[map]
static EVENTS: RingBuf = RingBuf::with_byte_size(256 * 1024, 0);

#[cgroup_sock_addr(connect4)]
pub fn observe_connect(ctx: SockAddrContext) -> i32 {
    // SAFETY: the kernel supplies a valid bpf_sock_addr for this hook.
    let address = unsafe { &*ctx.sock_addr };
    if address.protocol != 6 {
        return 1;
    }
    if let Some(mut slot) = EVENTS.reserve::<ConnectEvent>(0) {
        slot.write(ConnectEvent {
            // SAFETY: this helper takes no pointers and is supported by this hook.
            cgroup_id: unsafe { bpf_get_current_cgroup_id() },
            pid: ctx.tgid(),
            address: address.user_ip4.to_ne_bytes(),
            port: u16::from_be(address.user_port as u16),
            padding: [0; 6],
            command: ctx.command().unwrap_or([0; 16]),
        });
        slot.submit(0);
    }
    1 // Observe only: allow every connection attempt, including when the ring is full.
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[link_section = "license"]
#[no_mangle]
static LICENSE: [u8; 4] = *b"GPL\0";
