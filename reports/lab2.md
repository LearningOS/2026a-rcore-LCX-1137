# 实验二：地址空间与内存相关系统调用（ch4）

## 一、实验目标

在第四章（引入 SV39 页表的地址空间）中完成以下系统调用：

1. `sys_get_time`：在虚拟内存下向用户 `TimeVal` 写入秒与微秒；
2. `sys_trace`：在虚拟内存下支持用户内存读写与系统调用计数跟踪；
3. `sys_mmap`：为用户映射一段匿名内存；
4. `sys_munmap`：解除用户映射。

## 二、实现思路

### 1. sys_get_time

- 通过 `get_time_us()` 读取微秒数并拆分为 `TimeVal { sec, usec }`。
- 用 `PageTable::from_token(current_user_token())` 逐页检查 `TimeVal` 所在范围：必须已映射且页表项具有 `W` 权限；未映射或不可写返回 -1。
- 用 `translated_byte_buffer` 把用户空间 `TimeVal` 范围翻译为可写字节切片（`TimeVal` 可能跨两个物理页），再按字节拷贝写入，避免跨页直接指针访问产生错误。`tz` 忽略，成功返回 0。

### 2. sys_trace

- 通过当前任务页表 `translate` 把用户地址翻译为页表项，要求页表项 `V` 位有效且 `U` 位为用户页。
- 读请求（0）要求 `R` 位，读取物理页对应字节；写请求（1）要求 `W` 位，写入物理页对应字节；失败返回 -1。
- 计数请求（2）返回 per-task `syscall_times[id]`；`syscall()` 分发入口统一累加计数，因此 `sys_trace` 自身也被统计。
- 对内核高地址（如 `0x80200000`）因页表无映射返回 `None`；`isize::MAX` 虽与 TRAMPOLINE 页表索引低位相同，但无 `U` 位同样返回 `None`。

### 3. sys_mmap

- 参数检查：`start` 必须页对齐；`len > 0`；`prot` 只能是 `R|W|X` 低 3 位之一且非零（`prot & !0b111 != 0` 或 0 返回 -1）；`start >= PAGE_SIZE`；`start + len` 溢出检查且不高于用户区上界（`TRAP_CONTEXT_BASE`）。
- 冲突检查：把 `[start, start+len)` 按页向上取整后逐 VPN 在当前用户页表中 `translate`，只要任一页 `is_valid()` 就返回 -1（`unmap` 后残留的空 PTE 不算冲突）。
- 权限转换：`MapPermission::U` 恒置，`prot` 的 1/2/4 位分别对应 `R`/`W`/`X`。
- 通过 `TaskManager::mmap` 在任务 `MemorySet` 上调用 `insert_framed_area`，按页分配物理帧并建立页表映射。`prot=2`（只写）会生成 RISC-V 保留编码 W=1、R=0，访问时触发缺页异常并杀死程序，符合测试预期。

### 4. sys_munmap

- 参数检查：`start` 与 `len` 均须页对齐，`len > 0`，加法不溢出。
- 在 `MemorySet` 新增 `unmap_area(start, end)`：只有当存在页范围恰好等于 `[start.floor(), end.ceil())` 的 `MapArea` 时，将其从 `areas` 中移除并逐页调用 `unmap_one`（释放帧、清空 PTE）；否则返回 false。
- 这样部分解除、未对齐解除都会返回 -1，与 `ch4_unmap2` 测试一致；整段解除成功返回 0，与 `ch4_unmap` 及 `ch4_trace1` 测试一致。

### 5. 系统调用计数

- `TaskControlBlock` 增加 `syscall_times: [u32; MAX_SYSCALL_NUM]`（`MAX_SYSCALL_NUM = 500`，第四章内置），在 `TaskControlBlock::new` 中初始化为 0；`TaskManager` 提供累加/读取接口并在 `syscall()` 入口统一计数。

## 三、遇到的问题与解决

1. **残留空 PTE**：`munmap` 之后页表的叶子 PTE 仍保留一个空表项，若用 `translate().is_some()` 判断会被误认为已有映射，因此冲突检测改用 `pte.is_valid()`。
2. **高地址与 TRAMPOLINE 索引碰撞**：SV39 页表只用 VPN 低 27 位做索引，`isize::MAX` 与 `TRAMPOLINE` 索引相同，只检查 valid 会把内核 trampoline 误当用户页；增加 `U` 位检查后正确拒绝。
3. **TimeVal 跨页**：用户传入的 `TimeVal` 指针可能跨两个 4 KiB 页，逐页翻译为非连续物理页后拼接写入，避免直接 `*ts = ...` 在内核页表下写错位置。

## 四、测试

待 WSL Ubuntu 环境安装完成后，在仓库根执行 `make -C ci-user test CHAPTER=4` 验证以下输出：

- `Test 04_1 OK!`
- `Test 04_4 test OK!`
- `Test 04_5 ummap OK!`
- `Test 04_6 ummap2 OK!`
- `Test trace_1 OK!`

并确认不会出现 `Test 04_2 fail!`、`Test 04_3 fail!` 等失败输出。
