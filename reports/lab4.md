# 实验四：文件系统与扩展（ch6）

## 一、实验目标

在第六章（支持文件系统 easy-fs，提供 open/read/write/close 与文件操作）的基础上完成：

1. easy-fs 支持硬链接计数与 link/unlink；
2. 实现 `sys_fstat`、`sys_linkat`、`sys_unlinkat`；
3. 保留并同步第四章、第五章的 `sys_get_time`、`sys_trace`、`sys_mmap`、`sys_munmap`、`sys_spawn`、`sys_set_priority`（ch6 检查器继承 ch2–ch5 的期望输出，仅去掉 trace 相关测试）。

## 二、实现思路

### 1. easy-fs 的 nlink 与硬链接

- `DiskInode` 增加 `nlink: u32` 字段，新创建的 inode 以及根目录 inode 初始化 `nlink = 1`。
- `EasyFileSystem` 增加 `get_inode_id(block_id, block_offset)`，根据 inode 所在块号与块内偏移反算 inode 编号。
- `Inode` 增加 `get_inode_id`、`nlink`、`is_dir`、`link`、`unlink`：
  - `link(name, new_name)`：新名字不能已存在；把新目录项追加到目录末尾（必要时扩展目录文件大小），目标 inode 的 `nlink += 1`；
  - `unlink(name)`：查找目录项并删除，把后续目录项前移保持连续，目录大小减一项；目标 inode 的 `nlink -= 1`，当 `nlink` 归零时 `clear` 并回收其数据块。

### 2. 文件操作系统调用

- `os/src/fs/inode.rs` 的 `OSInode` 实现 `File::stat`：返回 `Stat { dev: 0, ino: inode.get_inode_id(), mode: DIR/FILE, nlink: inode.nlink() }`。
- `os/src/fs/mod.rs` 的 `File` trait 增加默认 `stat()`（返回 `StatMode::NULL` 的空 stat），新增 `Stat::new` 构造函数，并导出 `ROOT_INODE`。
- `sys_fstat`：校验 fd 有效后取出 `File::stat()`，通过 `translated_byte_buffer` 将字节写回用户态 `Stat` 地址；跨页时按切片逐字节拷贝。
- `sys_linkat` / `sys_unlinkat`：用 `resolve_parent` 解析路径（去掉前导 `/`，按 `/` 分隔逐级 `ROOT_INODE.find(...)` 进入目录），分别调用当前目录的 `link` / `unlink`；`linkat` 要求新旧文件位于同一目录；失败返回 -1。

### 3. 继承的前序章节内容

ch6 的基础代码包含 ch5 的 Arc TCB、进程表、fork/exec/waitpid/spawn 等，因此同步保留 ch4/ch5 已实现的系统调用：

- `sys_get_time`：`get_time_us` 拆分秒/微秒并跨页安全写回用户态；
- `sys_trace`：0 读、1 写、2 计数（ch6 检查器已去掉 trace 测试项，实现保留）；
- `sys_mmap` / `sys_munmap`：参数校验（页对齐、非零长度、权限低 3 位、区间不越过 `TRAP_CONTEXT_BASE`、目标区间无已映射 PTE 冲突），配合 `MemorySet::unmap_area`；
- `sys_spawn`、`sys_set_priority`：按 ch5 的设计实现。

## 三、遇到的问题与解决

1. **easy-fs 原来没有 nlink**：硬链接无法判断何时释放 inode/数据块，增加了 `nlink` 字段并在创建 inode 处统一初始化为 1；`fs.img` 由 `make` 用同一套 easy-fs 代码生成，布局变化自动一致。
2. **目录项删除后要保持连续**：`unlink` 删除目录项后把后面的目录项全部前移，并同步减少目录 size。
3. **nlink 归零回收**：用 `clear_size` 取出待释放的数据块，再逐个 `dealloc_data`，否则多次 open/unlink 后会泄露磁盘块。
4. **ch6 检查器不是只有文件系统测试**：`EXPECTED_6` 是 ch5 期望输出加上 `Test file0 OK!` 等 4 项并去掉 `Test set_priority OK!`，因此仍必须实现 get_time/mmap/munmap/spawn 等。

## 四、测试

待 nightly-2024-05-02 工具链安装完成后，在 ch6 分支补齐 `reports/lab1.md`–`lab4.md`，并在仓库根执行：

```bash
make -C ci-user test CHAPTER=6
```

验证输出包含：

- `Test file0 OK!`
- `Test fstat OK!`
- `Test link OK!`
- `Test mass open/unlink OK!`

以及 ch2–ch5 的既有期望输出（trace 相关除外）。
