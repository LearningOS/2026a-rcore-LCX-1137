//! Process management syscalls
use crate::config::{MAX_SYSCALL_NUM, PAGE_SIZE, TRAP_CONTEXT_BASE};
use crate::mm::{
    translated_byte_buffer, MapPermission, PageTable, PTEFlags, VirtAddr, VirtPageNum,
};
use crate::task::{
    change_program_brk, current_user_token, exit_current_and_run_next, get_syscall_count, mmap,
    munmap, suspend_current_and_run_next,
};
use crate::timer::get_time_us;

#[repr(C)]
#[derive(Debug)]
pub struct TimeVal {
    pub sec: usize,
    pub usec: usize,
}

/// task exits and submit an exit code
pub fn sys_exit(_exit_code: i32) -> ! {
    trace!("kernel: sys_exit");
    exit_current_and_run_next();
    panic!("Unreachable in sys_exit!");
}

/// current task gives up resources for other tasks
pub fn sys_yield() -> isize {
    trace!("kernel: sys_yield");
    suspend_current_and_run_next();
    0
}

/// Check that `[addr, addr + len)` is mapped and writable in the current user
/// address space, returning the translated byte slices.
fn check_user_buf(addr: usize, len: usize, write: bool) -> Option<alloc::vec::Vec<&'static mut [u8]>> {
    if len == 0 {
        return Some(alloc::vec::Vec::new());
    }
    let end = addr.checked_add(len)?;
    let token = current_user_token();
    let page_table = PageTable::from_token(token);
    let mut page = addr & !(PAGE_SIZE - 1);
    while page < end {
        let pte = page_table.translate(VirtAddr(page).floor())?;
        let flags = pte.flags();
        if !pte.is_valid() {
            return None;
        }
        if write {
            if (flags & PTEFlags::W) == PTEFlags::empty() {
                return None;
            }
        } else if (flags & PTEFlags::R) == PTEFlags::empty() {
            return None;
        }
        page += PAGE_SIZE;
    }
    Some(translated_byte_buffer(token, addr as *const u8, len))
}

/// Translate a single user byte, checking its mapping and access permission.
fn user_byte(addr: usize, write: bool) -> Option<(crate::mm::PhysPageNum, usize)> {
    let token = current_user_token();
    let page_table = PageTable::from_token(token);
    let va = VirtAddr(addr);
    let pte = page_table.translate(va.floor())?;
    let flags = pte.flags();
    if !pte.is_valid() || (flags & PTEFlags::U) == PTEFlags::empty() {
        return None;
    }
    if write {
        if (flags & PTEFlags::W) == PTEFlags::empty() {
            return None;
        }
    } else if (flags & PTEFlags::R) == PTEFlags::empty() {
        return None;
    }
    Some((pte.ppn(), va.page_offset()))
}

/// get time with second and microsecond
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    trace!("kernel: sys_get_time");
    let us = get_time_us();
    let time_val = TimeVal {
        sec: us / 1_000_000,
        usec: us % 1_000_000,
    };
    let size = core::mem::size_of::<TimeVal>();
    let mut buffers = match check_user_buf(ts as usize, size, true) {
        Some(b) => b,
        None => return -1,
    };
    let bytes = unsafe {
        core::slice::from_raw_parts(&time_val as *const TimeVal as *const u8, size)
    };
    let mut offset = 0usize;
    for buf in buffers.iter_mut() {
        let n = buf.len();
        buf.copy_from_slice(&bytes[offset..offset + n]);
        offset += n;
    }
    0
}

/// trace user memory and query syscall counters
pub fn sys_trace(trace_request: usize, id: usize, data: usize) -> isize {
    trace!("kernel: sys_trace");
    match trace_request {
        0 => match user_byte(id, false) {
            Some((ppn, offset)) => ppn.get_bytes_array()[offset] as isize,
            None => -1,
        },
        1 => match user_byte(id, true) {
            Some((ppn, offset)) => {
                ppn.get_bytes_array()[offset] = data as u8;
                0
            }
            None => -1,
        },
        2 => {
            if id < MAX_SYSCALL_NUM {
                get_syscall_count(id) as isize
            } else {
                -1
            }
        }
        _ => -1,
    }
}

/// map user memory area `[start, start + len)`
pub fn sys_mmap(start: usize, len: usize, port: usize) -> isize {
    trace!("kernel: sys_mmap");
    if start % PAGE_SIZE != 0 || len == 0 || port == 0 || (port & !0b111) != 0 {
        return -1;
    }
    if start < PAGE_SIZE {
        return -1;
    }
    let end = match start.checked_add(len) {
        Some(e) => e,
        None => return -1,
    };
    if end > TRAP_CONTEXT_BASE {
        return -1;
    }
    let token = current_user_token();
    let page_table = PageTable::from_token(token);
    let mut vpn = VirtAddr(start).floor();
    let end_vpn = VirtAddr(end).ceil();
    while vpn.0 < end_vpn.0 {
        if let Some(pte) = page_table.translate(vpn) {
            if pte.is_valid() {
                return -1;
            }
        }
        vpn = VirtPageNum(vpn.0 + 1);
    }
    let mut perm = MapPermission::U;
    if port & 1 != 0 {
        perm |= MapPermission::R;
    }
    if port & 2 != 0 {
        perm |= MapPermission::W;
    }
    if port & 4 != 0 {
        perm |= MapPermission::X;
    }
    mmap(VirtAddr(start), VirtAddr(end), perm);
    0
}

/// unmap user memory area `[start, start + len)`
pub fn sys_munmap(start: usize, len: usize) -> isize {
    trace!("kernel: sys_munmap");
    if start % PAGE_SIZE != 0 || len == 0 || len % PAGE_SIZE != 0 {
        return -1;
    }
    let end = match start.checked_add(len) {
        Some(e) => e,
        None => return -1,
    };
    if munmap(VirtAddr(start), VirtAddr(end)) {
        0
    } else {
        -1
    }
}
/// change data segment size
pub fn sys_sbrk(size: i32) -> isize {
    trace!("kernel: sys_sbrk");
    if let Some(old_brk) = change_program_brk(size) {
        old_brk as isize
    } else {
        -1
    }
}
