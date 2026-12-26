# 实验一：系统调用跟踪（ch3）

## 一、实验目标

在第三章（无分页的多道程序系统）中实现 `sys_trace` 系统调用（编号 410），支持三类请求：

- `trace_read(addr)`：读取用户地址 `addr` 处一个字节，合法返回字节值，非法地址返回 `None`；
- `trace_write(addr, data)`：向用户地址 `addr` 写入 `data as u8`，成功返回 `0`，非法地址返回 `-1`；
- `count_syscall(id)`：查询当前任务对系统调用 `id` 的累计调用次数（包含 `sys_trace` 自身）。

## 二、实现思路

### 1. 系统调用计数

- 在 `os/src/config.rs` 增加 `pub const MAX_SYSCALL_NUM: usize = 512;`。
- 在任务控制块 `TaskControlBlock`（`os/src/task/task.rs`）增加字段 `pub syscall_times: [u32; MAX_SYSCALL_NUM]`，任务创建时清零。
- 在 `TaskManager`（`os/src/task/mod.rs`）中实现私有的 `add_syscall_count` / `get_syscall_count` 方法，并通过当前 `current_task` 定位当前任务的计数表；对外暴露同名公开包装函数。
- 在 `syscall()` 分发入口（`os/src/syscall/mod.rs`）先执行 `crate::task::add_syscall_count(syscall_id)`，再进入具体系统调用的处理。这样任何系统调用（包括 `count_syscall` 自身调用的 `sys_trace`）都会被计数，满足“trace 请求自身也计数”的语义。

### 2. 用户地址合法性判断

第三章没有页表，用户程序被加载到 `APP_BASE_ADDRESS + app_id * APP_SIZE_LIMIT` 起的一固定区间；用户栈是 `loader.rs` 中 `USER_STACK` 静态数组的对应 4 KiB 区域。因此在 `os/src/loader.rs` 增加：

- `get_app_mem_range(app_id) -> (usize, usize)`：应用加载区间；
- `get_user_stack_range(app_id) -> (usize, usize)`：该任务用户栈区间。

`sys_trace` 中用当前任务号取出这两个区间，仅当地址落在任一区间内才视为合法；否则读返回 `None`（内核返回 -1），写返回 `-1`。内核地址（如 `0x80200000`）与非用户区间因此都被拒绝。

### 3. sys_trace 实现

- `trace_request == 0`：`unsafe { (addr as *const u8).read_volatile() }`；
- `trace_request == 1`：`unsafe { (addr as *mut u8).write_volatile(data as u8) }`，返回 0；
- `trace_request == 2`：`id < MAX_SYSCALL_NUM` 时返回 `get_syscall_count(id)`，否则返回 0；
- 其他请求返回 -1。

## 三、遇到的问题与解决

1. **每个任务独立计数**：把计数数组放进 `TaskControlBlock` 而不是全局数组，任务切换后计数自然隔离。
2. **`count_syscall` 要统计自身**：计数动作放在 `syscall()` 的统一入口处，先计数、再分发，`sys_trace` 自己也被计入。
3. **非法地址拦截**：第三章没有 MMU，内核能直接访问整个物理地址空间，因此必须在软件层检查地址范围；分别用应用加载区间和用户栈区间判断，避免误读内核内存。

## 四、测试

待 WSL Ubuntu 环境安装完成后，在仓库根执行 `make -C ci-user test CHAPTER=3` 进行验证，并通过 `cargo run`/检查器输出确认 `ch3_trace` 的 “string from task trace test” 与 “Test trace OK!” 均出现。
