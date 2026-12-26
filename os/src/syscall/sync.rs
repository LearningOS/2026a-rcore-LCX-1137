use crate::sync::{Condvar, Mutex, MutexBlocking, MutexSpin, Semaphore};
use crate::task::{
    block_current_and_run_next, current_process, current_task, WaitResource,
};
use crate::timer::{add_timer, get_time_ms};
use alloc::collections::VecDeque;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// get tid of current task
fn current_tid() -> usize {
    current_task()
        .unwrap()
        .inner_exclusive_access()
        .res
        .as_ref()
        .unwrap()
        .tid
}
/// sleep syscall
pub fn sys_sleep(ms: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_sleep",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let expire_ms = get_time_ms() + ms;
    let task = current_task().unwrap();
    add_timer(expire_ms, task);
    block_current_and_run_next();
    0
}
/// mutex create syscall
pub fn sys_mutex_create(blocking: bool) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_create",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let mutex: Option<Arc<dyn Mutex>> = if !blocking {
        Some(Arc::new(MutexSpin::new()))
    } else {
        Some(Arc::new(MutexBlocking::new()))
    };
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .mutex_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.mutex_list[id] = mutex;
        id
    } else {
        process_inner.mutex_list.push(mutex);
        process_inner.mutex_list.len() - 1
    };
    let len = process_inner.mutex_list.len();
    while process_inner.mutex_owners.len() < len {
        process_inner.mutex_owners.push(None);
        process_inner.mutex_is_blocking.push(false);
        process_inner.mutex_waiters.push(VecDeque::new());
    }
    process_inner.mutex_owners[id] = None;
    process_inner.mutex_is_blocking[id] = blocking;
    process_inner.mutex_waiters[id].clear();
    id as isize
}
/// mutex lock syscall
pub fn sys_mutex_lock(mutex_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_lock",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let tid = current_tid();
    let process = current_process();
    let mutex = {
        let process_inner = process.inner_exclusive_access();
        Arc::clone(process_inner.mutex_list[mutex_id].as_ref().unwrap())
    };
    let (would_block, blocking) = {
        let process_inner = process.inner_exclusive_access();
        (
            process_inner
                .mutex_owners
                .get(mutex_id)
                .map(|owner| owner.is_some())
                .unwrap_or(false),
            process_inner
                .mutex_is_blocking
                .get(mutex_id)
                .copied()
                .unwrap_or(false),
        )
    };
    if would_block {
        let mut deadlock = false;
        {
            let mut process_inner = process.inner_exclusive_access();
            process_inner
                .wait_edges
                .insert(tid, WaitResource::Mutex(mutex_id));
            if process_inner.deadlock_detection_enabled {
                deadlock = process_inner.deadlock_detected(tid);
            }
            if deadlock {
                process_inner.wait_edges.remove(&tid);
            } else if blocking {
                process_inner.mutex_waiters[mutex_id].push_back(tid);
            }
        }
        if deadlock {
            return -0xdead;
        }
        mutex.lock();
        let mut process_inner = process.inner_exclusive_access();
        process_inner.wait_edges.remove(&tid);
        process_inner.mutex_owners[mutex_id] = Some(tid);
    } else {
        mutex.lock();
        let mut process_inner = process.inner_exclusive_access();
        process_inner.mutex_owners[mutex_id] = Some(tid);
    }
    0
}
/// mutex unlock syscall
pub fn sys_mutex_unlock(mutex_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_unlock",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let (mutex, blocking) = {
        let process_inner = process.inner_exclusive_access();
        (
            Arc::clone(process_inner.mutex_list[mutex_id].as_ref().unwrap()),
            process_inner
                .mutex_is_blocking
                .get(mutex_id)
                .copied()
                .unwrap_or(false),
        )
    };
    mutex.unlock();
    let mut process_inner = process.inner_exclusive_access();
    if blocking {
        let woken = process_inner
            .mutex_waiters
            .get_mut(mutex_id)
            .and_then(|queue| queue.pop_front());
        process_inner.mutex_owners[mutex_id] = woken;
    } else {
        process_inner.mutex_owners[mutex_id] = None;
    }
    0
}
/// semaphore create syscall
pub fn sys_semaphore_create(res_count: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_semaphore_create",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .semaphore_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.semaphore_list[id] = Some(Arc::new(Semaphore::new(res_count)));
        id
    } else {
        process_inner
            .semaphore_list
            .push(Some(Arc::new(Semaphore::new(res_count))));
        process_inner.semaphore_list.len() - 1
    };
    let len = process_inner.semaphore_list.len();
    while process_inner.semaphore_holders.len() < len {
        process_inner.semaphore_holders.push(Vec::new());
    }
    process_inner.semaphore_holders[id].clear();
    id as isize
}
/// semaphore up syscall
pub fn sys_semaphore_up(sem_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_semaphore_up",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let tid = current_tid();
    let process = current_process();
    let sem = {
        let process_inner = process.inner_exclusive_access();
        Arc::clone(process_inner.semaphore_list[sem_id].as_ref().unwrap())
    };
    sem.up();
    let mut process_inner = process.inner_exclusive_access();
    if let Some(holders) = process_inner.semaphore_holders.get_mut(sem_id) {
        if let Some(pos) = holders.iter().rposition(|&h| h == tid) {
            holders.remove(pos);
        } else {
            holders.pop();
        }
    }
    0
}
/// semaphore down syscall
pub fn sys_semaphore_down(sem_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_semaphore_down",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let tid = current_tid();
    let process = current_process();
    let sem = {
        let process_inner = process.inner_exclusive_access();
        Arc::clone(process_inner.semaphore_list[sem_id].as_ref().unwrap())
    };
    let would_block = sem.inner.exclusive_access().count <= 0;
    if would_block {
        let mut deadlock = false;
        {
            let mut process_inner = process.inner_exclusive_access();
            process_inner
                .wait_edges
                .insert(tid, WaitResource::Semaphore(sem_id));
            if process_inner.deadlock_detection_enabled {
                deadlock = process_inner.deadlock_detected(tid);
            }
            if deadlock {
                process_inner.wait_edges.remove(&tid);
            }
        }
        if deadlock {
            return -0xdead;
        }
        sem.down();
        let mut process_inner = process.inner_exclusive_access();
        process_inner.wait_edges.remove(&tid);
        while process_inner.semaphore_holders.len() <= sem_id {
            process_inner.semaphore_holders.push(Vec::new());
        }
        process_inner.semaphore_holders[sem_id].push(tid);
    } else {
        sem.down();
        let mut process_inner = process.inner_exclusive_access();
        while process_inner.semaphore_holders.len() <= sem_id {
            process_inner.semaphore_holders.push(Vec::new());
        }
        process_inner.semaphore_holders[sem_id].push(tid);
    }
    0
}
/// condvar create syscall
pub fn sys_condvar_create() -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_condvar_create",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .condvar_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.condvar_list[id] = Some(Arc::new(Condvar::new()));
        id
    } else {
        process_inner
            .condvar_list
            .push(Some(Arc::new(Condvar::new())));
        process_inner.condvar_list.len() - 1
    };
    id as isize
}
/// condvar signal syscall
pub fn sys_condvar_signal(condvar_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_condvar_signal",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let process_inner = process.inner_exclusive_access();
    let condvar = Arc::clone(process_inner.condvar_list[condvar_id].as_ref().unwrap());
    drop(process_inner);
    condvar.signal();
    0
}
/// condvar wait syscall
pub fn sys_condvar_wait(condvar_id: usize, mutex_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_condvar_wait",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let tid = current_tid();
    let process_inner = process.inner_exclusive_access();
    let condvar = Arc::clone(process_inner.condvar_list[condvar_id].as_ref().unwrap());
    let mutex = Arc::clone(process_inner.mutex_list[mutex_id].as_ref().unwrap());
    drop(process_inner);
    {
        let mut process_inner = process.inner_exclusive_access();
        if let Some(owner) = process_inner.mutex_owners.get_mut(mutex_id) {
            *owner = None;
        }
    }
    condvar.wait(mutex);
    {
        let mut process_inner = process.inner_exclusive_access();
        if let Some(owner) = process_inner.mutex_owners.get_mut(mutex_id) {
            *owner = Some(tid);
        }
    }
    0
}
/// enable deadlock detection syscall
///
/// YOUR JOB: Implement deadlock detection, but might not all in this syscall
pub fn sys_enable_deadlock_detect(enabled: usize) -> isize {
    trace!(
        "kernel: sys_enable_deadlock_detect enabled={}",
        enabled != 0
    );
    let process = current_process();
    let mut process_inner = process.inner_exclusive_access();
    process_inner.deadlock_detection_enabled = enabled != 0;
    0
}
