# 实验五：死锁检测（ch8）

## 一、实验目标

在第八章（线程、互斥锁、信号量、条件变量）的基础上完成内核级死锁检测：

1. 实现 `sys_enable_deadlock_detect`，按需开启死锁检测；
2. 互斥锁（含阻塞互斥锁）与信号量的申请可能形成循环等待时，检测到死锁并返回 `-0xdead`；
3. 保留前序章节的全部功能，通过 `ch8_deadlock_mutex1`、`ch8_deadlock_sem1`、`ch8_deadlock_sem2` 等全部测试。

## 二、实现思路

1. **进程内记录等待关系**：在 `ProcessControlBlockInner` 中增加：
   - `deadlock_detection_enabled: bool`；
   - `wait_edges: BTreeMap<usize, WaitResource>`，记录因资源进入阻塞的线程 `tid` 正在等待哪个资源（`WaitResource::Mutex(id)` 或 `WaitResource::Semaphore(id)`）；
   - `mutex_owners: Vec<Option<usize>>`、`mutex_is_blocking: Vec<bool>`、`mutex_waiters: Vec<VecDeque<usize>>`，记录阻塞互斥锁的持有者与等待队列；
   - `semaphore_holders: Vec<Vec<usize>>`，记录信号量当前的持有线程。

2. **在可能阻塞的系统调用处检测**：
   - `sys_mutex_lock`：阻塞互斥锁已被占用时，先记录等待边，再调用 `deadlock_detected(tid)`；判定死锁则撤销等待边并返回 `-0xdead`，否则正常阻塞等待；
   - `sys_semaphore_down`：信号量计数 `<= 0` 时会阻塞，同样记录等待边并检测；获得信号量后把 `tid` 加入 `semaphore_holders`；
   - `sys_mutex_unlock`：阻塞互斥锁把所有权直接移交给等待队列弹出的线程；非阻塞自旋锁释放持有者标记；`sys_semaphore_up` 从持有者列表中移除当前线程。

3. **死锁检测算法（固定点）**：
   - 先收集所有 `task_status == Blocked` 且出现在 `wait_edges` 中的线程；
   - 迭代判断“可推进”线程：等待互斥锁的线程，若没有任何持有者、或持有者不在阻塞集合中、或持有者已被判定可推进，则该线程可以推进；等待信号量的线程类似——若持有者列表为空，或任一持有者不在阻塞集合中、或已可推进，则该线程可以推进；
   - 反复迭代到不再变化，剩余无法推进的线程构成循环等待；若当前候选线程不能推进，则判定为死锁。

4. **补齐 `sys_get_time`**：ch8 模板中 `sys_get_time` 是返回 `-1` 的桩，而用户态 `sleep()` 通过忙等 `get_time()` 实现；实现 `sys_get_time`，用 `timer::get_time_us()` 拆分秒/微秒，通过 `check_user_buf`/`translated_byte_buffer` 逐页安全写回用户态 `TimeVal`，保证 sem1/sem2 主线程能正常结束睡眠、释放信号量。

## 三、遇到的问题与解决

1. **sem1/sem2 最初一直挂起**：原因是 ch8 模板的 `sys_get_time` 未实现，用户态 `sleep()` 的忙等 `get_time()` 永远拿不到时间，主线程无法走到 `semaphore_up`，子线程一直等在信号量上。实现 `sys_get_time` 后 25/25 全通过。
2. **检测时机与防止误判**：等待边只在真正可能阻塞时记录；固定点算法把“持有者当前可运行/已可推进”视为可解除阻塞，避免把即将被运行中线程 `up` 的等待误判为死锁。
3. **阻塞互斥锁的所有权转移**：`unlock` 时直接把持有者改为等待队列首线程，避免“先置空闲再唤醒重锁”造成竞态或丢失唤醒。
4. **调试与验证**：在开发过程中用内核打印跟踪信号量 up/down 与检测结果，确认根因与检测逻辑；最终移除调试打印并重新运行全部测试。

## 四、测试结果

`make -C ci-user test CHAPTER=8` 输出：

```
Test passed: 25/25
```

其中包含 `deadlock test mutex 1 OK!`、`deadlock test semaphore 1 OK!`、`deadlock test semaphore 2 OK!`，其余章节的测试也全部通过；`reports/` 下 lab1–lab5 报告齐全。
