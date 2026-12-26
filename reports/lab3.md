# 实验三：进程管理（ch5）

## 一、实验目标

在第五章（支持进程创建与 fork/waitpid 的进程管理系统）中完成：

1. `sys_spawn`：以可执行文件名直接创建新进程，不复用 fork+exec 的拷贝路径；
2. `sys_set_priority`：设置当前进程调度优先级；
3. 同时补齐 ch4 遗留的 `sys_get_time`、`sys_mmap`、`sys_munmap`（ch5 检查器除 trace 外继承 ch4 全部测试项）。

## 二、实现思路

### 1. 用户内存访问辅助

ch5 的进程地址空间是按进程维护的。`sys_get_time` 用 `PageTable::from_token(current_user_token())` 逐页检查 `TimeVal` 范围已映射且页表项可写，再通过 `translated_byte_buffer` 把跨页的用户区间翻译成物理页切片，按字节拷贝写入，避免跨页直接写指针。`sys_mmap/sys_munmap` 沿用第四章设计：参数校验（页对齐、长度非零、权限低 3 位非零、区间不越过 `TRAP_CONTEXT_BASE`、目标区间无有效 PTE 冲突），构造 `MapPermission::U` 加 R/W/X 权限；`MemorySet` 增加 `unmap_area` 仅在 vpn 范围完全匹配时解除。

### 2. sys_spawn

- `sys_spawn` 先用 `translated_str` 读取用户态路径字符串，经 `get_app_data_by_name` 找到 ELF 数据；
- `TaskControlBlock::spawn(elf_data)`：调用 `MemorySet::from_elf` 建立全新的用户地址空间，分配 pid 与内核栈，初始化 `TaskControlBlockInner`（`parent = Some(Arc::downgrade(self))`、`base_size/heap_bottom/program_brk = user_sp`、优先级默认 16），把新 TCB 加入父进程的 `children` 列表，并用 `TrapContext::app_init_context(...)` 设置入口点、用户栈、内核栈顶和 `trap_handler`，返回 `Arc<TaskControlBlock>`；
- `sys_spawn` 最后 `add_task` 把新进程加入就绪队列并返回其 pid；找不到程序返回 -1。
- 与 fork+exec 的区别：spawn 不需要复制父进程的内存与上下文，父进程可继续执行，只做父子关系登记，因此后续 `waitpid` 能正常回收。

### 3. sys_set_priority

- 优先级小于 2（0、1、负数）返回 -1；
- 合法值写入当前进程 `TaskControlBlockInner` 的 `priority` 字段并返回该值（`ch5_setprio` 断言 `set_priority(10)==10`、`set_priority(isize::MAX)==isize::MAX`、`0/1/-10 → -1`）；
- 默认优先级 16，`fork` 时子进程继承父进程优先级；当前调度器保持 FIFO 轮转（`ch5_stride*` 为不计分的附加演示，`ch5_setprio` 仅校验返回值）。

### 4. 一致性处理

- ch5 分支没有 `sys_trace` 系统调用编号，检查器 `ch5.py` 也去掉了 trace 测试项，因此不需要实现 trace；为避免 `#![deny(warnings)]` 报未使用函数，ch5 中不保留 ch4 的 `user_byte` 辅助函数，只保留 `check_user_buf`。
- `priority` 通过 `priority()` 读取参与 `sys_set_priority` 返回值，避免 dead_code 警告。

## 三、遇到的问题与解决

1. **ch5 的 TCB 结构与 ch4 不同**：ch5 的 TCB 带父子关系与进程状态，ch4 基于 TaskManager 的实现需要按 ch5 的 `TaskControlBlockInner` 重写。
2. **spawn 需要初始化 trap context**：`MemorySet::from_elf` 只建立地址空间，必须像 `TaskControlBlock::new` 一样写入 `TrapContext::app_init_context`，并设置 `task_cx = TaskContext::goto_trap_return(kernel_stack_top)`，否则新进程第一次调度无法进入用户态。
3. **父子关系**：spawn 必须把新进程推入父进程 `children`，否则 `sys_waitpid` 认为没有该子进程；退出时由父进程回收。
4. **编译期告警**：`#![deny(warnings)]` 会拒绝未使用的辅助函数，因此按 ch5 实际需要裁剪。

## 四、测试

待 WSL Ubuntu 环境安装完成后，在仓库根执行 `make -C ci-user test CHAPTER=5` 验证输出包含：

- `Test spawn0 OK!`
- `Test wait OK!`
- `Test waitpid OK!`
- `Test set_priority OK!`

以及 ch2/ch3/ch4 的既有期望输出（trace 相关除外），并确认 `reports/lab1.md`、`lab2.md`、`lab3.md` 存在。
