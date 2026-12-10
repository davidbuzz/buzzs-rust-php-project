// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause

//! The tape's instructions as functions that jump to one another: the
//! kernel's execution model (`php-core2`'s `vm/hot.rs`) inside php-vm.
//!
//! [`run_core`](super) is one `match` of every instruction with the machine
//! state as locals of one function; a call or a return has to leave it,
//! because the state it would change is carried round the loop. Here each
//! instruction is a function of the instruction pointer and the two slot
//! bases that ends in a jump to the next instruction's function, so a call
//! and a return are instructions like any other: they change the slot bases
//! they pass on.
//!
//! A handler does the common case or *declines* with nothing changed: the
//! loop then runs the instruction. First step (the test of the design,
//! `perf/REDESIGN-FRAMES.md`, "The execution-model question"): the planned
//! call of a leaf on a light frame (`calls::light_call`), its return, and
//! the instructions round them. Off unless `BUZZS_CHAIN=1`.
//!
//! The jump from handler to handler is a sibling call the optimizer makes
//! (stable Rust has no guaranteed tail call): a handler keeps no local
//! whose address escapes, and everything that calls out is in a helper
//! that is not inlined. A build without optimization returns to the
//! trampoline ([`run`]) after every handler, so the native stack never
//! grows with the program's length.

// The handlers end in macros that leave the function (`go!`, `decline!`).
#![allow(
    clippy::semicolon_if_nothing_returned,
    clippy::cast_possible_wrap,
    clippy::cast_ptr_alignment,
    clippy::cast_sign_loss
)]

use std::sync::atomic::AtomicBool;

use php_runtime::Value;

use super::{calls, is_scalar, owns_nothing, Inst, TOp};
use crate::opcode::{Code, Op};
use crate::vm::Vm;

/// Why the chain stopped: the loop runs the instruction at [`Hs::ip`].
pub(super) const DECLINED: u8 = 0;
/// Why the chain stopped: the jump at [`Hs::at`] was taken (to
/// [`Hs::ip`]) and a safe point is due.
pub(super) const POLL: u8 = 1;
/// Why the chain stopped: the frame on top is to be taken up from its
/// resume point (a light frame became a real one, or a safe point is due
/// after a call made here).
pub(super) const FRAME: u8 = 2;
/// (Builds without optimization.) Not stopped: the trampoline goes on.
const GO: u8 = 3;

/// What the handlers need besides their three arguments, and where they
/// leave the machine's state when the chain stops.
pub(super) struct Hs {
    pub ip: *const Inst,
    pub at: *const Inst,
    pub why: u8,
    cvs: *mut u8,
    tmps: *mut u8,
    pub vm: *mut Vm,
    /// The frame the chain was entered for (the VM's newest).
    pub f: *mut crate::vm::Frame,
    /// The code of that frame.
    pub code: *const Code,
    /// Its tape.
    pub tbase: *const Inst,
    pub poll: *const AtomicBool,
    /// The light call being run (`calls::light_call`), or null.
    plan: *const calls::Plan,
    /// The caller's slot bases while a light call runs.
    caller_cvs: *mut u8,
    caller_tmps: *mut u8,
}

impl Hs {
    pub(super) fn new(
        vm: *mut Vm,
        f: *mut crate::vm::Frame,
        code: *const Code,
        tbase: *const Inst,
        poll: *const AtomicBool,
    ) -> Hs {
        Hs {
            ip: std::ptr::null(),
            at: std::ptr::null(),
            why: DECLINED,
            cvs: std::ptr::null_mut(),
            tmps: std::ptr::null_mut(),
            vm,
            f,
            code,
            tbase,
            poll,
            plan: std::ptr::null(),
            caller_cvs: std::ptr::null_mut(),
            caller_tmps: std::ptr::null_mut(),
        }
    }
}

type Handler = unsafe fn(*const Inst, *mut u8, *mut u8, *mut Hs);

/// Room for every [`TOp`] (a `u16` enum of a few hundred instructions).
const SLOTS: usize = 4096;

#[inline(always)] // an index computation
#[allow(clippy::inline_always)]
fn slot(op: TOp) -> usize {
    op as usize & (SLOTS - 1)
}

const fn table() -> [Handler; SLOTS] {
    let mut t = [h_decline as Handler; SLOTS];
    t[TOp::CallInit as usize & (SLOTS - 1)] = h_call;
    t[TOp::Exit as usize & (SLOTS - 1)] = h_exit;
    t[TOp::AssignT as usize & (SLOTS - 1)] = h_assign_t;
    t[TOp::IncLtI as usize & (SLOTS - 1)] = h_inc_lt_i;
    t[TOp::AddCI as usize & (SLOTS - 1)] = h_add_ci;
    t
}

static HANDLERS: [Handler; SLOTS] = table();

/// Whether the chain is on (`BUZZS_CHAIN=1`).
pub(super) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("BUZZS_CHAIN").is_some_and(|v| v == "1"))
}

/// Whether the chain starts at an instruction `op`: one whose handler
/// makes a call. (The other handlers are reached from there.)
#[inline(always)]
#[allow(clippy::inline_always)] // one comparison in `run_tape`'s loop
pub(super) fn starts_at(inst: &Inst) -> bool {
    inst.op == TOp::CallInit && inst.k == calls::CALL_PLAN
}

/// Runs handlers from `ip` on the slot bases `cvs` and `tmps` until one
/// stops the chain; returns why ([`Hs::why`]).
///
/// # Safety
/// As `run_core`: `ip` points into the tape `hs.tbase` of `hs.code`, the
/// code of the VM's newest frame, whose slots `cvs` and `tmps` are and
/// which is `usable`; no call is being prepared and no light frame runs.
pub(super) unsafe fn run(hs: &mut Hs, ip: *const Inst, cvs: *mut u8, tmps: *mut u8) -> u8 {
    let (mut ip, mut cvs, mut tmps) = (ip, cvs, tmps);
    loop {
        // SAFETY: the caller's contract; a handler keeps it for the next.
        unsafe { (HANDLERS[slot((*ip).op)])(ip, cvs, tmps, hs) };
        if hs.why != GO {
            return hs.why;
        }
        ip = hs.ip;
        cvs = hs.cvs;
        tmps = hs.tmps;
    }
}

/// Goes on with the instruction at `$ip`.
macro_rules! go {
    ($ip:expr, $cvs:expr, $tmps:expr, $hs:ident) => {{
        let ip = $ip;
        if cfg!(debug_assertions) {
            (*$hs).ip = ip;
            (*$hs).cvs = $cvs;
            (*$hs).tmps = $tmps;
            (*$hs).why = GO;
            return;
        }
        return (HANDLERS[slot((*ip).op)])(ip, $cvs, $tmps, $hs);
    }};
}

/// Nothing changed: the loop runs the instruction at `$ip`.
macro_rules! decline {
    ($ip:expr, $cvs:expr, $tmps:expr, $hs:ident) => {
        return h_decline($ip, $cvs, $tmps, $hs)
    };
}

/// The instruction at `ip` is not the chain's, or not in the form its
/// handler runs: the loop runs it. From a light frame, the frame is made
/// real first (the loop runs frames).
unsafe fn h_decline(ip: *const Inst, _cvs: *mut u8, _tmps: *mut u8, hs: *mut Hs) {
    // SAFETY: `hs` is the trampoline's.
    unsafe {
        if !(*hs).plan.is_null() {
            return light_bail(ip, hs);
        }
        (*hs).ip = ip;
        (*hs).why = DECLINED;
    }
}

/// [`h_decline`] from a light frame: its real frame is made, resuming at
/// `ip` (`calls::light_materialize`).
#[cold]
#[inline(never)]
unsafe fn light_bail(ip: *const Inst, hs: *mut Hs) {
    // SAFETY: a light call runs (`hs.plan`), `ip` is in its callee's tape.
    unsafe {
        let hs = &mut *hs;
        let plan = &*hs.plan;
        let vm = &mut *hs.vm;
        let (_, ltape, _, _, _) = plan.leaf_parts();
        let slots: *mut Value = vm.light_slots.as_mut_ptr().cast();
        calls::light_materialize(vm, plan, slots, ip.offset_from(ltape) as usize);
        hs.plan = std::ptr::null();
        hs.why = FRAME;
    }
}

/// `CallInit` of a site with a plan: the whole call of a leaf, on a light
/// frame. Returns the callee's first instruction with its slot bases in
/// `hs.cvs`/`hs.tmps`, or null with nothing changed.
#[inline(never)]
unsafe fn light_enter(ip: *const Inst, hs: *mut Hs) -> *const Inst {
    // SAFETY: `ip` is an instruction of `hs.code`'s tape; no light frame
    // runs when `hs.plan` is null.
    unsafe {
        let hs = &mut *hs;
        if !hs.plan.is_null()
            || (*ip).k != calls::CALL_PLAN
            || crate::interrupt::safe_point_due_at(hs.poll)
        {
            return std::ptr::null();
        }
        let vm = &mut *hs.vm;
        let code = &*hs.code;
        let plan: *const calls::Plan = match calls::planned(code, (*ip).p) {
            Some(p) => std::ptr::from_ref::<calls::Plan>(&p),
            None => return std::ptr::null(),
        };
        let slots: *mut Value = vm.light_slots.as_mut_ptr().cast();
        // The common case from the caller's slot bases (the handler left
        // them in `hs`), else the call as the loop makes it.
        if !calls::chain_call(
            vm,
            hs.f,
            &*plan,
            hs.caller_cvs.cast(),
            hs.caller_tmps.cast(),
            code.literals.as_ptr(),
            slots,
        ) && !calls::light_call(vm, code, &*plan, slots)
        {
            return std::ptr::null();
        }
        let (_, ltape, _, ncv, _) = (*plan).leaf_parts();
        hs.plan = plan;
        hs.cvs = slots.cast();
        hs.tmps = slots.add(ncv as usize).cast();
        ltape.add((*plan).first_op())
    }
}

/// The return of a light frame: the caller's instruction after the call,
/// or null when the frame had to be made real (`hs.why` is set).
#[inline(never)]
unsafe fn light_leave(ip: *const Inst, hs: *mut Hs) -> *const Inst {
    // SAFETY: a light call runs (`hs.plan`), `ip` is in its callee's tape.
    unsafe {
        let hs = &mut *hs;
        let plan = &*hs.plan;
        let vm = &mut *hs.vm;
        let (lcode, ltape, _, _, _) = plan.leaf_parts();
        let at = ip.offset_from(ltape) as usize;
        let slots: *mut Value = vm.light_slots.as_mut_ptr().cast();
        hs.plan = std::ptr::null();
        // SAFETY: the callee's op array, held by its function.
        let lcode: &crate::opcode::OpArray = &*lcode;
        if let Some(&Op::Return { val }) = lcode.ops.get(at) {
            if calls::chain_return(plan, slots, hs.caller_tmps.cast(), val)
                || calls::light_return(vm, plan, slots, val)
            {
                // The safe point after a call, as `run_tape` has it.
                if crate::interrupt::safe_point_due_at(hs.poll) {
                    hs.why = FRAME;
                    return std::ptr::null();
                }
                return hs.tbase.add(plan.done());
            }
        }
        calls::light_materialize(vm, plan, slots, at);
        hs.why = FRAME;
        std::ptr::null()
    }
}

unsafe fn h_call(ip: *const Inst, cvs: *mut u8, tmps: *mut u8, hs: *mut Hs) {
    // SAFETY: the chain's contract ([`run`]).
    unsafe {
        // (A leaf makes no call: none from a light frame.)
        if !(*hs).plan.is_null() {
            decline!(ip, cvs, tmps, hs);
        }
        (*hs).caller_cvs = cvs;
        (*hs).caller_tmps = tmps;
        let first = light_enter(ip, hs);
        if first.is_null() {
            decline!(ip, cvs, tmps, hs);
        }
        go!(first, (*hs).cvs, (*hs).tmps, hs)
    }
}

unsafe fn h_exit(ip: *const Inst, cvs: *mut u8, tmps: *mut u8, hs: *mut Hs) {
    // SAFETY: the chain's contract ([`run`]).
    unsafe {
        if (*hs).plan.is_null() {
            decline!(ip, cvs, tmps, hs);
        }
        let next = light_leave(ip, hs);
        if next.is_null() {
            return;
        }
        go!(next, (*hs).caller_cvs, (*hs).caller_tmps, hs)
    }
}

/// `$cv = TMP`: any value but a reference moved over a variable whose old
/// value owns nothing (`run_core`'s straight path).
unsafe fn h_assign_t(ip: *const Inst, cvs: *mut u8, tmps: *mut u8, hs: *mut Hs) {
    // SAFETY: the chain's contract; the offsets are `lower`'s.
    unsafe {
        let inst = &*ip;
        let s = tmps.add(inst.b as usize).cast::<Value>();
        let d = cvs.add(inst.a as usize).cast::<Option<Value>>();
        if matches!(&*s, Value::Reference(_)) || !(*d).as_ref().is_none_or(owns_nothing) {
            decline!(ip, cvs, tmps, hs);
        }
        std::ptr::write(d, Some(std::ptr::read(s)));
        std::ptr::write(s, Value::Null);
        go!(ip.add(1), cvs, tmps, hs)
    }
}

/// `$i++` and `$i < n` with the jump back, on an int variable and an
/// immediate (`run_core`'s fused loop step).
unsafe fn h_inc_lt_i(ip: *const Inst, cvs: *mut u8, tmps: *mut u8, hs: *mut Hs) {
    // SAFETY: the chain's contract; the offsets are `lower`'s.
    unsafe {
        let inst = &*ip;
        let y = i64::from(inst.b as i32);
        let Some(Value::Int(i)) = &mut *cvs.add(inst.a as usize).cast::<Option<Value>>() else {
            decline!(ip, cvs, tmps, hs);
        };
        let Some(n) = i.checked_add(1) else {
            decline!(ip, cvs, tmps, hs);
        };
        *i = n;
        if n < y {
            let to = ip.byte_offset(inst.c as i32 as isize);
            if crate::interrupt::safe_point_due_at((*hs).poll) {
                return poll_out(ip, to, hs);
            }
            go!(to, cvs, tmps, hs)
        }
        // Past the smart branch and its jump op.
        go!(ip.add(3), cvs, tmps, hs)
    }
}

/// A jump from `at` to `to` was taken and a safe point is due.
#[cold]
#[inline(never)]
unsafe fn poll_out(at: *const Inst, to: *const Inst, hs: *mut Hs) {
    // SAFETY: `hs` is the trampoline's.
    unsafe {
        if !(*hs).plan.is_null() {
            return light_bail(to, hs);
        }
        (*hs).ip = to;
        (*hs).at = at;
        (*hs).why = POLL;
    }
}

/// `TMP = $cv + n` of a number and an immediate.
// An int with a float is widened, as php-src's `(double)`.
#[allow(clippy::cast_precision_loss, clippy::float_arithmetic)]
unsafe fn h_add_ci(ip: *const Inst, cvs: *mut u8, tmps: *mut u8, hs: *mut Hs) {
    // SAFETY: the chain's contract; the offsets are `lower`'s.
    unsafe {
        let inst = &*ip;
        let d = tmps.add(inst.c as usize).cast::<Value>();
        if !is_scalar(&*d) {
            decline!(ip, cvs, tmps, hs);
        }
        let y = i64::from(inst.b as i32);
        match &*cvs.add(inst.a as usize).cast::<Option<Value>>() {
            Some(Value::Int(x)) => {
                let Some(r) = x.checked_add(y) else {
                    decline!(ip, cvs, tmps, hs);
                };
                std::ptr::write(d, Value::Int(r));
            }
            Some(Value::Float(x)) => std::ptr::write(d, Value::Float(x + y as f64)),
            _ => decline!(ip, cvs, tmps, hs),
        }
        go!(ip.add(1), cvs, tmps, hs)
    }
}
