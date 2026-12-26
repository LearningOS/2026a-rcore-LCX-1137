//! Process management syscalls
use crate::{
    config::MAX_SYSCALL_NUM,
    loader::{get_app_mem_range, get_user_stack_range},
    task::{
        current_task_id, exit_current_and_run_next, get_syscall_count,
        suspend_current_and_run_next,
    },
    timer::get_time_us,
};

#[repr(C)]
#[derive(Debug)]
pub struct TimeVal {
    pub sec: usize,
    pub usec: usize,
}

/// task exits and submit an exit code
pub fn sys_exit(exit_code: i32) -> ! {
    trace!("[kernel] Application exited with code {}", exit_code);
    exit_current_and_run_next();
    panic!("Unreachable in sys_exit!");
}

/// current task gives up resources for other tasks
pub fn sys_yield() -> isize {
    trace!("kernel: sys_yield");
    suspend_current_and_run_next();
    0
}

/// get time with second and microsecond
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    trace!("kernel: sys_get_time");
    let us = get_time_us();
    unsafe {
        *ts = TimeVal {
            sec: us / 1_000_000,
            usec: us % 1_000_000,
        };
    }
    0
}

/// trace request of reading a byte from user memory
const TRACE_READ: usize = 0;
/// trace request of writing a byte to user memory
const TRACE_WRITE: usize = 1;
/// trace request of querying syscall count
const TRACE_SYSCALL: usize = 2;

/// Check whether the address is valid in the current task's memory.
fn is_valid_addr(addr: usize) -> bool {
    let task_id = current_task_id();
    let (app_start, app_end) = get_app_mem_range(task_id);
    let (stack_start, stack_end) = get_user_stack_range(task_id);
    (app_start..app_end).contains(&addr) || (stack_start..stack_end).contains(&addr)
}

/// trace user memory and syscall count
pub fn sys_trace(trace_request: usize, id: usize, data: usize) -> isize {
    trace!("kernel: sys_trace");
    match trace_request {
        TRACE_READ => {
            if is_valid_addr(id) {
                (unsafe { (id as *const u8).read_volatile() }) as isize
            } else {
                -1
            }
        }
        TRACE_WRITE => {
            if is_valid_addr(id) {
                unsafe { (id as *mut u8).write_volatile(data as u8) };
                0
            } else {
                -1
            }
        }
        TRACE_SYSCALL => {
            if id < MAX_SYSCALL_NUM {
                get_syscall_count(id) as isize
            } else {
                0
            }
        }
        _ => -1,
    }
}
