//! The programs that count inside the kernel.
//!
//! The compiler of a kernel may copy a function into its callers. A program at that function then
//! never runs. The functions here were chosen because they stay whole in all kernels tried (5.10
//! to 7.3, with GCC and with Clang and link-time optimisation). `tcp_sendmsg`,
//! `tcp_cleanup_rbuf` and `skb_consume_udp` do not. `Meter::start` checks that all of them run.

use pocketop_bpf::asm::{
    Assembler, Helper, If, Instruction, Label, Math,
    Register::{self, *},
    Size,
};
use pocketop_bpf::btf::{Btf, Function};
use pocketop_bpf::sys::Plain;
use std::net::Ipv4Addr;
use std::os::fd::BorrowedFd;

/// What is counted together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Key {
    /// IPv4 as `::ffff:a.b.c.d`, zero when unknown.
    pub address: [u8; 16],
    pub pid: u32,
    /// The kernel compares whole keys, so nothing may be left undefined.
    pub zero: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Bytes {
    pub down: u64,
    pub up: u64,
}

// SAFETY: both are only numbers, without gaps between them.
unsafe impl Plain for Key {}
unsafe impl Plain for Bytes {}

/// The tables, in the order in which they are tried. The second one takes what did not fit into
/// the first, without the address.
pub const TABLES: u32 = 2;

/// Sizes of keys and values of the other maps.
pub const SOCKET: (u32, u32) = (8, 16);
pub const INNER_CALL: (u32, u32) = (8, 8);

pub struct Maps<'a> {
    /// `TABLES` maps from `Key` to `Bytes`.
    pub tables: BorrowedFd<'a>,
    /// How far each TCP socket was read and written, by the address of the socket: `skc_hash`,
    /// `copied_seq`, `write_seq` and zero.
    pub sockets: BorrowedFd<'a>,
    /// Threads for which `udp_sendmsg` has counted what `udpv6_sendmsg` is about to return.
    pub inner_calls: BorrowedFd<'a>,
}

/// Where the running kernel keeps the fields that the programs read.
pub struct Layout {
    socket_family: i32,
    socket_v4: i32,
    socket_v6: i32,
    socket_hash: i32,
    tcp_copied: i32,
    tcp_written: i32,
    tcp_next: i32,
    tcp_received: i32,
    message_name: i32,
}

impl Layout {
    pub fn new(btf: &Btf) -> Result<Self, String> {
        let field = |structure: &str, name: &str| {
            btf.field(structure, name)
                .ok_or_else(|| format!("{structure}.{name}"))
        };
        Ok(Self {
            socket_family: field("sock_common", "skc_family")?,
            socket_v4: field("sock_common", "skc_daddr")?,
            socket_v6: field("sock_common", "skc_v6_daddr")?,
            socket_hash: field("sock_common", "skc_hash")?,
            tcp_copied: field("tcp_sock", "copied_seq")?,
            tcp_written: field("tcp_sock", "write_seq")?,
            tcp_next: field("tcp_sock", "rcv_nxt")?,
            tcp_received: field("tcp_sock", "bytes_received")?,
            message_name: field("msghdr", "msg_name")?,
        })
    }
}

/// Places on the stack.
const KEY: i16 = -24;
const KEY_V4_MARK: i16 = KEY + 8;
const KEY_V4: i16 = KEY + 12;
const KEY_PID: i16 = KEY + 16;
const VALUE: i16 = KEY - 16;
const ID: i16 = VALUE - 8;
const STATE: i16 = ID - 16;
const SCRATCH: i16 = STATE - 8;

/// In an entry of `Maps::sockets`.
const HASH: i16 = 0;
const COPIED: i16 = 4;
const WRITTEN: i16 = 8;

/// The two halves of `Bytes`.
#[derive(Debug, Clone, Copy)]
#[repr(i16)]
enum Direction {
    Down = 0,
    Up = 8,
}

const AF_INET: i32 = 2;
const AF_INET6: i32 = 10;
const MSG_PEEK: i32 = 0x2;
const MSG_ERRQUEUE: i32 = 0x2000;

/// How much a connection may have received when it is seen for the first time, to count all of it.
/// With more it was open before the meter started.
const NEW_CONNECTION: i32 = 1 << 20;

/// A function that returns how many bytes it sent or received, or a negative error. Its first
/// parameter is the socket. Those for UDP have a `struct msghdr` as the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    TcpSend,
    UdpSend,
    UdpSendV6,
    UdpReceive,
}

/// Runs when a function returns: counts its result.
///
/// shortcut: when more threads than processors send or receive over UDP without a pause, newer
/// kernels that can interrupt a program (see `count_tcp`) miss some of it: 5 % with twice, 15 %
/// with four times as many threads in a test. TCP is not affected. Change it when the kernel gets
/// a counter for each UDP socket.
/// Finds the parameters of the function in the
/// memory at `R1`, 8 bytes each, and the result behind them.
pub fn returned(
    call: Call,
    function: &Function,
    maps: &Maps,
    layout: &Layout,
) -> Option<Vec<Instruction>> {
    let mut a = Assembler::default();
    let (end, from_socket, count) = (a.label(), a.label(), a.label());
    let parameter = |index: usize| 8 * index as i16;
    a.load(Size::Double, R7, R1, parameter(function.parameters.len()));
    // The upper half of an `int` is undefined.
    a.math(Math::ShiftLeft, R7, 32);
    a.math(Math::ShiftRightSigned, R7, 32);
    a.jump_if(R7, If::SignedLessOrEqual, 0, end);
    if call == Call::UdpReceive {
        // These do not take a packet off the queue.
        let flags = function
            .parameters
            .iter()
            .position(|name| name == b"flags")?;
        a.load(Size::Double, R2, R1, parameter(flags));
        a.jump_if(R2, If::Has, MSG_PEEK | MSG_ERRQUEUE, end);
    }
    a.load(Size::Double, R8, R1, parameter(0));
    if call == Call::TcpSend {
        count_tcp(&mut a, maps, layout, Direction::Up, end);
        return Some(a.finish());
    }
    a.load(Size::Double, R9, R1, parameter(1));

    // An IPv6 socket can send to an IPv4 address. Then `udpv6_sendmsg` calls `udp_sendmsg`. Only
    // the inner one is counted, because the outer one can leave a wrong address behind.
    a.call(Helper::CurrentProcessAndThread);
    a.store(Size::Double, Stack, ID, R0);
    if call == Call::UdpSend {
        let not_inner = a.label();
        a.read_kernel(SCRATCH, 2, R8, layout.socket_family);
        a.load(Size::Half, R1, Stack, SCRATCH);
        a.jump_if(R1, If::NotEqual, AF_INET6, not_inner);
        // The key matters, the value does not.
        map_update(&mut a, maps.inner_calls, ID, ID);
        a.place(not_inner);
    }
    if call == Call::UdpSendV6 {
        a.load_map(R1, maps.inner_calls);
        a.stack_address(R2, ID);
        a.call(Helper::MapDelete);
        a.jump_if(R0, If::Equal, 0, end);
    }

    // UDP sockets need not be connected. The message then has the address, as `sockaddr_in` or
    // `sockaddr_in6`. When receiving only if the process asks for it: otherwise the address stays
    // unknown.
    clear_key(&mut a);
    a.read_kernel(SCRATCH, 8, R9, layout.message_name);
    a.load(Size::Double, R9, Stack, SCRATCH);
    a.jump_if(R9, If::Equal, 0, from_socket);
    a.read_kernel(SCRATCH, 2, R9, 0);
    a.load(Size::Half, R1, Stack, SCRATCH);
    copy_address(&mut a, R9, 4, 8);
    a.jump(count);

    a.place(from_socket);
    socket_address(&mut a, layout, R8);

    a.place(count);
    let direction = match call {
        Call::UdpReceive => Direction::Down,
        _ => Direction::Up,
    };
    add_to_table(&mut a, maps, direction, end);
    Some(a.finish())
}

/// At the tracepoint `tcp_rcv_space_adjust(sk)`: a process read from a TCP socket.
pub fn tcp_received(maps: &Maps, layout: &Layout) -> Vec<Instruction> {
    let mut a = Assembler::default();
    let end = a.label();
    a.load(Size::Double, R8, R1, 0);
    count_tcp(&mut a, maps, layout, Direction::Down, end);
    a.finish()
}

/// Counts for the TCP socket in `R8`, and ends the program. `R7` has what this call sent.
///
/// Compares how far the socket was read or written before. So data that was only looked at does not
/// count, and nothing is lost when the kernel skips a program: a kernel that can interrupt a
/// program does so while another thread uses it on the same processor. The socket is locked,
/// nobody else changes its entry.
fn count_tcp(a: &mut Assembler, maps: &Maps, layout: &Layout, direction: Direction, end: Label) {
    let (new, count) = (a.label(), a.label());
    let progress = match direction {
        Direction::Down => COPIED,
        Direction::Up => WRITTEN,
    };
    a.store(Size::Double, Stack, ID, R8);
    a.store_value(Size::Double, Stack, STATE + 8, 0);
    a.read_kernel(STATE + HASH, 4, R8, layout.socket_hash);
    a.read_kernel(STATE + COPIED, 4, R8, layout.tcp_copied);
    a.read_kernel(STATE + WRITTEN, 4, R8, layout.tcp_written);
    map_lookup(a, maps.sockets, ID);
    a.jump_if(R0, If::Equal, 0, new);
    // Another connection can get the memory of a closed one. Its addresses and ports, and so the
    // hash, differ.
    a.load(Size::Word, R1, R0, HASH);
    a.load(Size::Word, R2, Stack, STATE + HASH);
    a.jump_if_different(R1, R2, new);
    a.load(Size::Word, R1, R0, progress);
    a.load(Size::Word, R7, Stack, STATE + progress);
    a.store(Size::Word, R0, progress, R7);
    a.subtract_32(R7, R1);
    a.jump(count);

    a.place(new);
    map_update(a, maps.sockets, ID, STATE);
    if let Direction::Down = direction {
        // Everything so far is what arrived, less what still waits to be read.
        a.read_kernel(SCRATCH, 4, R8, layout.tcp_next);
        a.load(Size::Word, R9, Stack, SCRATCH);
        a.load(Size::Word, R1, Stack, STATE + COPIED);
        a.subtract_32(R9, R1);
        a.read_kernel(SCRATCH, 8, R8, layout.tcp_received);
        a.load(Size::Double, R7, Stack, SCRATCH);
        a.subtract(R7, R9);
        a.jump_if(R7, If::Greater, NEW_CONNECTION, end);
    }

    a.place(count);
    a.jump_if(R7, If::Equal, 0, end);
    clear_key(a);
    socket_address(a, layout, R8);
    add_to_table(a, maps, direction, end);
}

fn clear_key(a: &mut Assembler) {
    for offset in [0, 8, 16] {
        a.store_value(Size::Double, Stack, KEY + offset, 0);
    }
}

fn socket_address(a: &mut Assembler, layout: &Layout, socket: Register) {
    a.read_kernel(SCRATCH, 2, socket, layout.socket_family);
    a.load(Size::Half, R1, Stack, SCRATCH);
    copy_address(a, socket, layout.socket_v4, layout.socket_v6);
}

/// Copies an address into the key. `R1` has the address family, and there are two places, counted
/// from `base`, where the address can be.
fn copy_address(a: &mut Assembler, base: Register, v4: i32, v6: i32) {
    let (is_v4, done) = (a.label(), a.label());
    a.jump_if(R1, If::Equal, AF_INET, is_v4);
    a.jump_if(R1, If::NotEqual, AF_INET6, done);
    a.read_kernel(KEY, 16, base, v6);
    a.jump(done);
    a.place(is_v4);
    let mark = Ipv4Addr::UNSPECIFIED.to_ipv6_mapped().octets();
    let mark = i32::from_ne_bytes([mark[8], mark[9], mark[10], mark[11]]);
    a.store_value(Size::Word, Stack, KEY_V4_MARK, mark);
    a.read_kernel(KEY_V4, 4, base, v4);
    a.place(done);
}

/// Adds the bytes in `R7` for the current process and the address in the key, and ends the
/// program.
fn add_to_table(a: &mut Assembler, maps: &Maps, direction: Direction, end: Label) {
    let add = a.label();
    a.call(Helper::CurrentProcessAndThread);
    a.math(Math::ShiftRight, R0, 32);
    a.store(Size::Word, Stack, KEY_PID, R0);
    a.store_value(Size::Double, Stack, VALUE, 0);
    a.store_value(Size::Double, Stack, VALUE + 8, 0);
    a.store(Size::Double, Stack, VALUE + direction as i16, R7);
    for table in 0..TABLES {
        if table > 0 {
            a.store_value(Size::Double, Stack, KEY, 0);
            a.store_value(Size::Double, Stack, KEY + 8, 0);
        }
        a.store_value(Size::Word, Stack, SCRATCH, table as i32);
        map_lookup(a, maps.tables, SCRATCH);
        a.jump_if(R0, If::Equal, 0, end);
        a.copy(R9, R0);
        for try_insert in [true, false] {
            a.copy(R1, R9);
            a.stack_address(R2, KEY);
            a.call(Helper::MapLookup);
            a.jump_if(R0, If::NotEqual, 0, add);
            // Fails when the table is full, or when another processor was faster. Then the second
            // lookup finds it.
            if try_insert {
                a.copy(R1, R9);
                a.stack_address(R2, KEY);
                a.stack_address(R3, VALUE);
                a.set(R4, BPF_NOEXIST);
                a.call(Helper::MapUpdate);
                a.jump_if(R0, If::Equal, 0, end);
            }
        }
    }
    a.jump(end);
    a.place(add);
    a.add_atomic(R0, direction as i16, R7);
    a.place(end);
    a.exit();
}

const BPF_ANY: i32 = 0;
const BPF_NOEXIST: i32 = 1;

fn map_lookup(a: &mut Assembler, map: BorrowedFd, key: i16) {
    a.load_map(R1, map);
    a.stack_address(R2, key);
    a.call(Helper::MapLookup);
}

fn map_update(a: &mut Assembler, map: BorrowedFd, key: i16, value: i16) {
    a.load_map(R1, map);
    a.stack_address(R2, key);
    a.stack_address(R3, value);
    a.set(R4, BPF_ANY);
    a.call(Helper::MapUpdate);
}
