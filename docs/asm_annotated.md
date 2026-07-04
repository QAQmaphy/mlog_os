# mlog_os 汇编代码注释

> 编译: `cargo build` (debug 模式, 未优化)
> 反汇编: `llvm-objdump -d target/target_mlogos/debug/mlog_os`

---

## x86-64 汇编快速入门 (针对 MIPS 背景)

如果你是学 MIPS 入门的，以下是 x86-64 的核心差异：

| 概念 | MIPS | x86-64 |
|------|------|--------|
| 指令格式 | `op dst, src1, src2` (三地址) | `op src, dst` (二地址, 结果存回 dst) |
| 寄存器 | `$t0-$t9`, `$a0-$a3`, `$v0` | `rax, rcx, rdx, rbx, rsi, rdi, r8-r15` |
| 函数参数 | `$a0, $a1, $a2, $a3` | `rdi, rsi, rdx, rcx, r8, r9` |
| 返回值 | `$v0` | `rax` |
| 栈指针 | `$sp` | `rsp` |
| 跳转 | `j label` / `jr $ra` | `jmp addr` / `ret` |
| 函数调用 | `jal func` | `call func` |
| 访存 | `lw $t0, offset($s0)` | `mov (%rax), rcx` |
| 比较+分支 | `beq $t0, $t1, label` | `cmp a, b` → `je/ jne/ ...` |

### x86 寄存器命名规则

x86 寄存器可以用不同宽度访问同一寄存器：

```
64-bit:  rax  ──────────────────────────────── (8 字节)
32-bit:         eax  ────────────────          (低 4 字节, 高 4 字节自动清零)
16-bit:                ax  ──────              (低 2 字节)
8-bit:                      al  ──            (低 1 字节)
8-bit high:              ah  ──               (第 2 字节, 仅部分寄存器)
```

### x86 内存寻址模式

x86 支持复杂的内存地址计算，一条指令就能完成:

```
格式:  disp(base, index, scale)
含义:  地址 = base + index * scale + disp

例子:  0xf00(%rcx, %rdx, 2)
       地址 = %rcx + %rdx * 2 + 0xf00
       
       即: rcx是基地址, rdx是索引, 2是每个元素大小(字节), 0xf00是额外偏移
```

这相当于 MIPS 中需要 `multu` + `addu` + `lw` 多条指令才能完成的操作。

### x86 条件跳转

x86 没有 MIPS 的 `beq/bne` 那种"比较并跳转"的单条指令，需要两步:

1. `cmp A, B` — 计算 A - B，只设置标志位(EFLAGS)，不存结果
2. `je/ jne/ jb/ jae/ ...` — 根据标志位跳转

常用条件跳转:

| 指令 | 含义 | 等价于 MIPS |
|------|------|------------|
| `je` (jump if equal) | ZF=1 即相等 | `beq` |
| `jne` (jump if not equal) | ZF=0 即不等 | `bne` |
| `jb` (jump if below) | CF=1 即无符号小于 | `bltu` |
| `jae` (jump if above or equal) | CF=0 即无符号 ≥ |无对应|
| `ja` (jump if above) | 无符号大于 | `bgtu` |
| `jbe` (jump if below or equal) | 无符号 ≤ | 无对应 |
| `jl` (jump if less) | 有符号小于 | `blt` |
| `jo` (jump if overflow) | OF=1 | 无对应 (MIPS 用异常) |

---

## 1. `_start` — 内核入口点

对应 Rust 源码:
```rust
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    vga_buffer::print_something();
    loop {}
}
```

```asm
00000000002032e0 <_start>:
; ===== 函数序言 =====
  2032e0: 50                   pushq   %rax
  ; pushq: 将 rax 的 64 位值压入栈顶
  ; 这里并非要保存 rax 的值，而是为了满足 x86-64 ABI 的
  ; 栈对齐要求（函数调用前 rsp 必须 16 字节对齐）
  ; push 后 rsp = rsp - 8

  ; ===== 调用 print_something =====
  2032e1: e8 0a 02 00 00       callq   0x2034f0 <print_something>
  ; callq: 相当于 MIPS 的 jal
  ;   1) 将下一条指令地址(0x2032e6)压入栈(作为返回地址)
  ;   2) 跳转到 0x2034f0 (print_something)
  ; e8 是 call 的操作码, 后面 4 字节是相对偏移:
  ;   e8 0a 02 00 00 → call 0x2032e6 + 0x20a = 0x2034f0

  ; ===== 无限循环 (loop {}) =====
  2032e6: eb fe                jmp     0x2032e6 <_start+0x6>
  ; jmp: 无条件跳转, 相当于 MIPS 的 j
  ; eb fe: eb=jmp, fe=-2 (补码表示)
  ; 跳转到自己的地址 = 死循环, 内核永远停在这里

  ; ===== 对齐填充 =====
  2032e8: cc                   int3
  ; int3: 调试断点指令, 如果 CPU 执行到这是致命错误
  ; 后续 7 个 int3 都是对齐填充, 保证下一个函数入口 16 字节对齐
  ; cc 是 x86 专门用来做填充的单字节指令
```

---

## 2. `rust_begin_unwind` — Panic 处理器

对应 Rust 源码:
```rust
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}
```

```asm
00000000002032d0 <rust_begin_unwind>:
  ; ===== 函数序言 =====
  2032d0: 50                   pushq   %rax
  ; 保存 rax (也是为了栈对齐)

  2032d1: 48 89 3c 24          movq    %rdi, (%rsp)
  ; movq  %rdi, (%rsp): 将 rdi (第一个参数, &PanicInfo指针) 存入栈顶
  ; (%rsp) 表示以 rsp 的值为地址去访问内存, 相当于 MIPS 的 0($sp)
  ; q = quad-word = 64 位

  ; ===== 无限循环 =====
  2032d5: eb fe                jmp     0x2032d5 <rust_begin_unwind+0x5>
  ; panic 后死循环, 和 _start 一样

  ; ===== 对齐填充 =====
  2032d7: cc
  ...
```

---

## 3. `ColorCode::new` — 构造颜色字节

对应 Rust 源码:
```rust
fn new(foreground: Color, background: Color) -> ColorCode {
    ColorCode((background as u8) << 4 | (foreground as u8))
}
```

调用约定: `rdi = foreground (即 di/dil = 前景色)`, `rsi = background (即 si/sil = 背景色)`
返回: `al = 8位颜色代码`

```asm
0000000000203310 <ColorCode::new>:
  ; ===== 栈帧分配 =====
  203310: 48 83 ec 02          subq    $0x2, %rsp
  ; subq: 减法, rsp = rsp - 2, 在栈上分配 2 字节空间
  ; 48 83 ec 02: 48=REX前缀(64位), 83=sub立即数, ec=rsp, 02=减2

  ; ===== 参数暂存到寄存器 =====
  203314: 40 88 f0             movb    %sil, %al
  ; movb: 传送 1 字节 → al = sil (背景色, 第二个参数的 8 位部分)
  ; rsi 是 64 位, sil 是 rsi 的低 8 位 (参看寄存器命名规则)

  203317: 40 88 f9             movb    %dil, %cl
  ; cl = dil (前景色, 第一个参数的 8 位部分)

  ; ===== 参数 spill 到栈上 (debug 模式的冗余操作) =====
  20331a: 88 0c 24             movb    %cl, (%rsp)
  ; 将前景色 (cl) 存到 rsp+0 位置

  20331d: 88 44 24 01          movb    %al, 0x1(%rsp)
  ; 将背景色 (al) 存到 rsp+1 位置

  ; ===== 核心计算: (bg << 4) | fg =====
  203321: c0 e0 04             shlb    $0x4, %al
  ; shlb: 逻辑左移 (shift left), al = al << 4
  ; 背景色占高 4 位, 所以左移 4 位
  ; 类似 MIPS 的 sll, 但 x86 只能移 1 位或 cl 寄存器中的值,
  ; 这里的 $0x4 是立即数 (x86 允许这个特例)

  203324: 08 c8                orb     %cl, %al
  ; orb: 按位或, al = al | cl → 合并前景色(低 4 位)
  ; 结果: al = (bg << 4) | fg

  ; ===== 函数返回 =====
  203326: 48 83 c4 02          addq    $0x2, %rsp
  ; addq: 加法, rsp = rsp + 2, 释放栈上 2 字节
  ; (debug 模式下栈帧管理非常保守)

  20332a: c3                   retq
  ; ret: 相当于 MIPS 的 jr $ra
  ; 从栈顶弹出返回地址并跳转
```

---

## 4. `Writer::write_byte` — 向 VGA 缓冲区写一个字节

这是核心函数。对应 Rust 源码:

```rust
pub fn write_byte(&mut self, byte: u8) {
    match byte {
        b'\n' => self.new_line(),
        byte => {
            if self.column_position >= BUFFER_WIDTH {  // BUFFER_WIDTH = 80
                self.new_line();
            }
            let row = BUFFER_HEIGHT - 1;               // = 24 (第 25 行)
            let col = self.column_position;
            let color_code = self.color_code;
            self.buffer.chars[row][col] = ScreenChar {
                ascii_character: byte,
                color_code,
            };
            self.column_position += 1;
        }
    }
}
```

`Writer` 的内存布局:
```
偏移    大小   字段
+0      8      buffer: &'static mut Buffer  (指向 VGA 缓冲区 0xB8000)
+8      8      column_position: usize       (当前列位置)
+16     1      color_code: ColorCode        (前景色 | 背景色)
```

调用约定: `rdi = &mut self 指针 `, `rsi = byte`

```asm
0000000000203330 <Writer::write_byte>:
  ; ===== 栈帧分配: 0x58 = 88 字节 =====
  203330: 48 83 ec 58          subq    $0x58, %rsp
  ; rsp = rsp - 88, 在栈上分配局部变量空间

  ; ===== 保存 self 指针 =====
  203334: 48 89 7c 24 20       movq    %rdi, 0x20(%rsp)
  ; 将 self 指针 (rdi) 存到 [rsp+0x20], 即栈偏移 32 字节处
  ; 0x20(%rsp) = MIPS 中的 32($sp)

  ; ===== 保存 byte 参数 =====
  203339: 40 88 f0             movb    %sil, %al
  ; al = sil (byte, 第二个参数的 8 位部分)

  20333c: 88 44 24 2f          movb    %al, 0x2f(%rsp)
  ; 将 byte 存到 [rsp+0x2f] (栈偏移 47)

  ; ===== 再次保存参数 (debug 模式冗余) =====
  203340: 48 89 7c 24 30       movq    %rdi, 0x30(%rsp)
  ; 在栈偏移 48 处再保存 self 指针

  203345: 88 44 24 3f          movb    %al, 0x3f(%rsp)
  ; 在栈偏移 63 处再保存 byte

  ; ============================================================
  ; match byte { ... }
  ; ============================================================

  ; ----- 比较 byte 是否是 '\n' (0x0a) -----
  203349: 3c 0a                cmpb    $0xa, %al
  ; cmpb: 单字节比较, 计算 al - 0x0a, 设置标志位
  ; 相当于 MIPS: subu $at, al, 0x0a (但不存结果)

  20334b: 75 0c                jne     0x203359 <write_byte+0x29>
  ; jne (jump if not equal): ZF=0 时跳转
  ; 即 byte != '\n' → 跳到 0x203359
  ; 若 byte == '\n' → 继续往下执行 (调用 new_line)

  ; ----- byte == '\n' 分支: 调用 new_line -----
  20334d: 48 8b 7c 24 20       movq    0x20(%rsp), %rdi
  ; rdi = [rsp+0x20] → 恢复 self 指针作为第一个参数

  203352: e8 89 01 00 00       callq   0x2034e0 <Writer::new_line>
  ; call: 调用 new_line(&mut self)

  203357: eb 0e                jmp     0x203367 <write_byte+0x37>
  ; 跳到函数返回 (跳过普通字节的处理)

  ; ----- byte != '\n' 分支 (0x203359) -----
  ; 检查 column_position >= 80 (BUFFER_WIDTH)
  203359: 48 8b 44 24 20       movq    0x20(%rsp), %rax
  ; rax = self 指针

  20335e: 48 83 78 08 50       cmpq    $0x50, 0x8(%rax)
  ; cmpq: 64 位比较
  ; 比较 [rax+8] (即 self.column_position) 和 0x50 (80)
  ; 0x8(%rax) = self + 偏移 8 = Writer.column_position

  203363: 73 36                jae     0x20339b <write_byte+0x6b>
  ; jae (jump if above or equal, 无符号): CF=0 时跳转
  ; 即 column >= 80 → 跳到 0x20339b 调用 new_line

  203365: eb 05                jmp     0x20336c <write_byte+0x3c>
  ; column < 80 → 跳到 0x20336c (正常写字符)

  ; ===== 函数出口 (0x203367) =====
  ; 从 new_line / 写完之后会跳到这里
  203367: 48 83 c4 58          addq    $0x58, %rsp
  ; 释放 88 字节栈空间

  20336b: c3                   retq
  ; 返回调用者

  ; ============================================================
  ; 正常写字符逻辑 (column < 80, byte != '\n')
  ; 对应代码: let row = 24; let col = self.column_position;
  ;          self.buffer.chars[24][col] = ScreenChar { ... };
  ;          self.column_position += 1;
  ; ============================================================

  ; ----- 准备 row = 24 常量 -----
  20336c: 48 8b 4c 24 20       movq    0x20(%rsp), %rcx
  ; rcx = self 指针

  203371: 48 c7 44 24 40 18 00 00 00    movq    $0x18, 0x40(%rsp)
  ; movq: 将 0x18 (24) 存到 [rsp+0x40]
  ; c7 是 mov 立即数的编码, 0x18 是 BUFFER_HEIGHT-1

  ; ----- 读取 self.column_position -----
  20337a: 48 8b 41 08          movq    0x8(%rcx), %rax
  ; rax = [rcx+8] = self.column_position
  ; 0x8(%rcx) 表示地址 rcx+8

  20337e: 48 89 44 24 10       movq    %rax, 0x10(%rsp)
  ; 保存到 [rsp+0x10], 这是局部变量 col

  203383: 48 89 44 24 48       movq    %rax, 0x48(%rsp)
  ; 再保存一份到 [rsp+0x48] (debug 冗余)

  ; ----- 读取 self.color_code -----
  203388: 8a 49 10             movb    0x10(%rcx), %cl
  ; cl = [rcx+16], 即 self.color_code (偏移 16 = 8+8)
  ; Writer 布局: 偏移 0→buffer(8字节), 偏移 8→column_position(8字节), 偏移 16→color_code(1字节)

  20338b: 88 4c 24 1f          movb    %cl, 0x1f(%rsp)
  ; 存到 [rsp+0x1f]

  20338f: 88 4c 24 57          movb    %cl, 0x57(%rsp)
  ; 再存一份 (debug 冗余)

  ; ----- 边界检查: col < 80 (debug 模式下对数组索引做越界检查) -----
  203393: 48 83 f8 50          cmpq    $0x50, %rax
  ; 比较 rax (= col) 和 0x50 (= 80)

  203397: 72 0e                jb      0x2033a7 <write_byte+0x77>
  ; jb (jump if below, 无符号): CF=1 时跳转, 即 col < 80 → 安全, 跳到写入代码
  ; 如果 col >= 80 → 触发 panic_bounds_check

  203399: eb 4a                jmp     0x2033e5 <write_byte+0xb5>
  ; 跳到边界panic路径

  ; ----- 如果 column >= 80 的分支 (0x20339b) -----
  ; 对应源码: if column >= 80 { self.new_line(); }
  20339b: 48 8b 7c 24 20       movq    0x20(%rsp), %rdi
  2033a0: e8 3b 01 00 00       callq   0x2034e0 <Writer::new_line>
  ; self.new_line()

  2033a5: eb c5                jmp     0x20336c <write_byte+0x3c>
  ; 跳回去继续正常写字符逻辑

  ; ============================================================
  ; ⭐ 核心: 向 VGA 缓冲区写入一个字符 (行=24, 列=col)
  ; 源码: self.buffer.chars[24][col] = ScreenChar { ascii, color }
  ; ============================================================

  2033a7: 48 8b 44 24 20       movq    0x20(%rsp), %rax
  ; rax = self 指针

  2033ac: 48 8b 54 24 10       movq    0x10(%rsp), %rdx
  ; rdx = col (column_position)

  2033b1: 40 8a 74 24 1f       movb    0x1f(%rsp), %sil
  ; sil = color_code (用作颜色字节)

  2033b6: 40 8a 7c 24 2f       movb    0x2f(%rsp), %dil
  ; dil = byte (要显示的 ASCII 字符)

  2033bb: 48 8b 08             movq    (%rax), %rcx
  ; rcx = [rax] = self.buffer (buffer 字段的指针值, 即 0xB8000)

  ; ----- 🔴 写入 ASCII 字符 (偏移+0) -----
  2033be: 40 88 bc 51 00 0f 00 00    movb    %dil, 0xf00(%rcx,%rdx,2)
  ; 这是最关键的一条指令! 让我们拆解:
  ;   movb 源, dst: 传送 1 字节
  ;   dst = 0xf00(%rcx, %rdx, 2)
  ;        = %rcx + %rdx*2 + 0xf00
  ;        = 0xB8000 + col*2 + 0xF00
  ;   ================================================
  ;   为什么偏移是 0xF00?
  ;   VGA 文本模式: 80列×25行, 每字符 2 字节 (ASCII + 颜色)
  ;   row=24, 一行 = 80*2 = 160 = 0xA0 字节
  ;   前 24 行的偏移 = 24 * 160 = 3840 = 0xF00
  ;   加上 col*2 → 定位到第 24 行的第 col 列的字符单元
  ;   ================================================
  ;   这是二维数组 ch[24][col] 被编译器优化后的结果:
  ;   编译器在编译期算出了 row*80*2 = 0xF00

  ; ----- 🔴 写入颜色码 (偏移+1) -----
  2033c6: 40 88 b4 51 01 0f 00 00    movb    %sil, 0xf01(%rcx,%rdx,2)
  ; movb sil → 地址 0xF01 + base + col*2
  ; VGA 每个字符单元 = [ASCII(1字节)][COLOR(1字节)]
  ; 第 0 字节是 ASCII, 第 1 字节是颜色
  ; 0xF01 = 0xF00 + 1, 正是颜色字节的偏移

  ; ============================================================
  ; column_position += 1
  ; ============================================================

  2033ce: 48 8b 48 08          movq    0x8(%rax), %rcx
  ; rcx = self.column_position (当前值)

  2033d2: 48 89 c8             movq    %rcx, %rax
  ; rax = 当前 column_position (方便后面操作)

  2033d5: 48 83 c0 01          addq    $0x1, %rax
  ; rax = column_position + 1

  2033d9: 48 89 44 24 08       movq    %rax, 0x8(%rsp)
  ; 将新值暂存到 [rsp+8]

  2033de: 48 39 c8             cmpq    %rcx, %rax
  ; 比较新旧值: new >= old? (检查是否溢出翻转)

  2033e1: 72 2b                jb      0x20340e <write_byte+0xde>
  ; jb: 如果 new < old → 溢出, 跳转到溢出 panic

  2033e3: eb 16                jmp     0x2033fb <write_byte+0xcb>
  ; 无溢出 → 跳到保存新值的代码

  ; ===== 边界检查失败 → panic (0x2033e5) =====
  2033e5: 48 8b 7c 24 10       movq    0x10(%rsp), %rdi    ; rdi = col (作为参数1)
  2033ea: be 50 00 00 00       movl    $0x50, %esi          ; esi = 80 (作为参数2)
  2033ef: 48 8d 15 aa d2 00 00 leaq    0xd2aa(%rip), %rdx  ; rdx = 错误信息字符串地址
  2033f6: e8 4d 02 00 00       callq   core::panicking::panic_bounds_check
  ; 调用标准库的 panic! (数组越界), 不会返回

  ; ===== 保存 self.column_position = 新值 (0x2033fb) =====
  2033fb: 48 8b 44 24 20       movq    0x20(%rsp), %rax    ; rax = self
  203400: 48 8b 4c 24 08       movq    0x8(%rsp), %rcx     ; rcx = 新 column
  203405: 48 89 48 08          movq    %rcx, 0x8(%rax)
  ; [rax+8] = rcx, 即 self.column_position = 新值 (类似 MIPS sw)

  203409: e9 59 ff ff ff       jmp     0x203367 <write_byte+0x37>
  ; 跳到函数返回

  ; ===== 溢出 panic (0x20340e) =====
  20340e: 48 8d 3d a3 d2 00 00 leaq    0xd2a3(%rip), %rdi  ; 错误字符串
  203415: e8 76 a4 00 00       callq   core::panicking::panic_const_add_overflow
  ; 不返回
```

### write_byte 的关键点

1. **变长立即数的写法**: `$0x50` 是立即数 80，`$0xa` 是 10 (`\n`)
2. **x86 单条指令的多操作数寻址**: `0xf00(%rcx,%rdx,2)` 一条指令完成了 `base + index*scale + displacement` 四个值的计算
3. **二维数组编译优化**: Rust 源码写的是 `buffer.chars[24][col]`，但编译器直接算出 `24 * 80 * 2 = 3840 = 0xF00`，生成常量偏移
4. **debug 模式**: 编译器大量重复 spill/restore 变量到栈上 (因为这些是 -O0 下 "每个变量都有独立地址" 的要求)，release 模式下这些都会被消除

---

## 5. `Writer::new_line` — 换行 (TODO 桩)

对应 Rust 源码:
```rust
fn new_line(&mut self) { /* TODO */ }
```

```asm
00000000002034e0 <Writer::new_line>:
  ; ===== 栈操作 (纯形式, 无实质工作) =====
  2034e0: 50                   pushq   %rax
  ; 压栈对齐 (同时保存 rax)

  2034e1: 48 89 3c 24          movq    %rdi, (%rsp)
  ; 将 self 指针写入栈顶 (无意义的 spill)

  2034e5: 58                   popq    %rax
  ; 弹出栈顶到 rax (恢复 rax)

  2034e6: c3                   retq
  ; 直接返回 — 这不就是空函数吗!
```

`new_line` 的 TODO 状态在汇编中清晰可见：它什么都不做，立即返回。

---

## 6. `Writer::write_string` — 输出字符串

对应 Rust 源码:
```rust
pub fn write_string(&mut self, s: &str) {
    for byte in s.bytes() {
        match byte {
            0x20..=0x7e | b'\n' => self.write_byte(byte),
            _ => self.write_byte(0xfe),
        }
    }
}
```

调用约定: `rdi = &mut self`, `rsi = 字符串数据指针 `, `rdx = 字符串长度(字节数)`

```asm
0000000000203420 <Writer::write_string>:
  ; ===== 栈帧: 0x58 = 88 字节 =====
  203420: 48 83 ec 58          subq    $0x58, %rsp

  ; ===== 保存参数 =====
  203424: 48 89 54 24 08       movq    %rdx, 0x8(%rsp)
  ; 字符串长度 → [rsp+8]

  203429: 48 89 f0             movq    %rsi, %rax
  ; rax = 字符串指针

  20342c: 48 8b 74 24 08       movq    0x8(%rsp), %rsi
  ; rsi = 字符串长度 (恢复出来, debug 模式有时候会乱序)

  203431: 48 89 44 24 10       movq    %rax, 0x10(%rsp)
  ; 字符串指针 → [rsp+0x10]

  203436: 48 89 f8             movq    %rdi, %rax
  ; rax = self

  203439: 48 8b 7c 24 10       movq    0x10(%rsp), %rdi
  ; rdi = 字符串指针

  20343e: 48 89 44 24 18       movq    %rax, 0x18(%rsp)
  ; self → [rsp+0x18]

  ; 再次保存 (debug 冗余)
  203443: 48 89 44 24 38       movq    %rax, 0x38(%rsp)
  203448: 48 89 7c 24 40       movq    %rdi, 0x40(%rsp)
  20344d: 48 89 74 24 48       movq    %rsi, 0x48(%rsp)

  ; ===== 创建字节迭代器: s.bytes() =====
  203452: e8 69 01 00 00       callq   str::bytes
  ; 返回一个迭代器 (rax:rdx), 它可以逐个产生 u8 字节

  ; ===== 调用 into_iter =====
  203457: 48 89 c7             movq    %rax, %rdi
  20345a: 48 89 d6             movq    %rdx, %rsi
  20345d: e8 2e 01 00 00       callq   IntoIterator::into_iter
  ; 将 Bytes 转为 Iterator

  ; 迭代器存入 [rsp+0x20]
  203462: 48 89 44 24 20       movq    %rax, 0x20(%rsp)
  203467: 48 89 54 24 28       movq    %rdx, 0x28(%rsp)

  ; ============================================================
  ; 循环: for byte in s.bytes() { ... }
  ; 每次循环从这里开始
  ; ============================================================

  ; ----- 获取下一个字节: iterator.next() -----
  20346c: 48 8d 7c 24 20       leaq    0x20(%rsp), %rdi
  ; leaq: Load Effective Address, 类似 MIPS 的 la (load address)
  ; 不访问内存! 只是把地址值 0x20+rsp 放入 rdi
  ; rdi = &迭代器 (作为 next 的参数)

  203471: e8 3a 01 00 00       callq   Iterator::next
  ; 返回: al = 是否有值 (0=无/1=有), dl = 字节值 (如果 al==1)

  ; ----- 提取 Option 的判别字节 -----
  203476: 24 01                andb    $0x1, %al
  ; al = al & 1, 提取最低位 (Option 的 Some/None 标记)

  203478: 88 44 24 36          movb    %al, 0x36(%rsp)
  ; 存判别标记

  20347c: 88 54 24 37          movb    %dl, 0x37(%rsp)
  ; 存字节值

  ; ----- 检查 Option 是 Some 还是 None -----
  203480: 8a 44 24 36          movb    0x36(%rsp), %al   ; al = 判别标记
  203484: 24 01                andb    $0x1, %al          ; al = al & 1
  203486: 0f b6 c0             movzbl  %al, %eax
  ; movzbl: Move Zero-extend Byte to Long
  ; 将 8 位 al 零扩展到 32 位 eax (高 24 位填 0)
  ; 这样 testq 才能正确检查 64 位值

  203489: 48 a9 01 00 00 00    testq   $0x1, %rax
  ; testq: 按位与 rax & 1, 只设置标志位, 不存结果
  ; 相当于 MIPS 的 andi $at, rax, 1 (但不存结果的版本)

  20348f: 74 14                je      0x2034a5 <write_string+0x85>
  ; je (jump if equal, ZF=1): rax & 1 == 0 → None → 跳到返回
  ; 这是 for 循环的退出条件

  ; ============================================================
  ; byte 有值 (Some(byte)) → 进入匹配
  ; ============================================================

  ; ----- 提取 byte -----
  203491: 8a 4c 24 37          movb    0x37(%rsp), %cl
  ; cl = byte 值

  203495: 88 4c 24 07          movb    %cl, 0x7(%rsp)     ; 存到栈

  ; ----- 检查: byte >= 0x20 (空格) ? -----
  20349d: b0 20                movb    $0x20, %al
  ; al = 0x20 = ' ' (空格, 第一个可打印 ASCII)

  20349f: 38 c8                cmpb    %cl, %al
  ; 比较 al(0x20) 和 cl(byte), 计算 0x20 - byte

  2034a1: 76 11                jbe     0x2034b4 <write_string+0x94>
  ; jbe (jump if below or equal): 0x20 <= byte → 跳到下一步检查 0x7e
  ; 即 byte 在 [0x20, 0xff] 范围, 可能合法

  2034a3: eb 05                jmp     0x2034aa <write_string+0x8a>
  ; byte < 0x20 → 跳到检查是否是换行符

  ; ============================================================
  ; 分支: byte < 0x20 → 检查是否是 '\n' (0x0a)
  ; ============================================================
  2034aa: 8a 44 24 07          movb    0x7(%rsp), %al     ; al = byte
  2034ae: 3c 0a                cmpb    $0xa, %al
  ; 比较 byte 和 0x0a (\n)

  2034b0: 74 0a                je      0x2034bc <write_string+0x9c>
  ; byte == '\n' → 跳到 write_byte(byte) 合法输出

  2034b2: eb 1b                jmp     0x2034cf <write_string+0xaf>
  ; byte != '\n' 且 byte < 0x20 → 非法字符, 跳到输出 0xfe

  ; ============================================================
  ; 分支: byte >= 0x20 → 检查是否 <= 0x7e
  ; ============================================================
  2034b4: 8a 44 24 07          movb    0x7(%rsp), %al     ; al = byte
  2034b8: 3c 7e                cmpb    $0x7e, %al
  ; 比较 byte 和 0x7e (~)

  2034ba: 77 ee                ja      0x2034aa <write_string+0x8a>
  ; ja (jump if above, 无符号): byte > 0x7e → 跳到换行符检查
  ; 如果 byte <= 0x7e → 继续往下 (合法 ASCII 可打印字符)

  ; ============================================================
  ; ✅ 合法字符 (0x20-0x7e 或 0x0a) → 直接输出
  ; ============================================================
  2034bc: 8a 44 24 07          movb    0x7(%rsp), %al     ; al = byte
  2034c0: 48 8b 7c 24 18       movq    0x18(%rsp), %rdi   ; rdi = self
  2034c5: 0f b6 f0             movzbl  %al, %esi
  ; esi = 零扩展 byte 到 32 位 (作为 write_byte 的参数)
  2034c8: e8 63 fe ff ff       callq   Writer::write_byte
  2034cd: eb 9d                jmp     0x20346c <write_string+0x4c>
  ; 循环回到顶部, 取下一个字节

  ; ============================================================
  ; ❌ 非法字符 → 输出 0xfe (■) 作为替代
  ; ============================================================
  2034cf: 48 8b 7c 24 18       movq    0x18(%rsp), %rdi   ; rdi = self
  2034d4: be fe 00 00 00       movl    $0xfe, %esi
  ; esi = 0xfe (254, 不可打印字符的替代符号)
  2034d9: e8 52 fe ff ff       callq   Writer::write_byte
  2034de: eb 8c                jmp     0x20346c <write_string+0x4c>
  ; 循环回到顶部

  ; ===== 循环结束 → 函数返回 =====
  2034a5: 48 83 c4 58          addq    $0x58, %rsp         ; 释放栈帧
  2034a9: c3                   retq                        ; 返回
```

### write_string 的 ASCII 判断逻辑

从汇编可以清楚看到 Rust 的 `match` 如何翻译:

```
if byte >= 0x20 {
    if byte <= 0x7e {
        → write_byte(byte)       // 可打印 ASCII
    } else {
        → if byte == '\n' { write_byte('\n') }
          else { write_byte(0xfe) }  // ■ 替代符
    }
} else {
    if byte == '\n' { write_byte('\n') }
    else { write_byte(0xfe) }       // ■ 替代符
}
```

---

## 7. `print_something` — 演示函数

对应 Rust 源码:
```rust
pub fn print_something() {
    let mut writer = Writer {
        column_position: 0,
        color_code: ColorCode::new(Color::Yellow, Color::Black),
        buffer: unsafe { &mut *(0xb8000 as *mut Buffer) },
    };
    writer.write_byte(b'H');
    writer.write_string("ello ");
    writer.write_string("Wöwwwrld!");
}
```

```asm
00000000002034f0 <print_something>:
  ; ===== 栈帧: 0x28 = 40 字节 =====
  2034f0: 48 83 ec 28          subq    $0x28, %rsp

  ; ===== ColorCode::new(Yellow=14, Black=0) =====
  2034f4: bf 0e 00 00 00       movl    $0xe, %edi
  ; edi = 14 = Yellow (前景色, 第一个参数)
  ; movl 写入 32 位时, 高 32 位自动清零 → rdi = 14

  2034f9: 31 f6                xorl    %esi, %esi
  ; esi = 0 = Black (背景色, 第二个参数)
  ; xorl esi, esi 是"清零"的惯用写法, 比 movl $0, esi 更短 (2字节 vs 5字节)
  ; 相当于 MIPS 的 xor $si, $si, $si

  2034fb: e8 10 fe ff ff       callq   ColorCode::new
  ; rax = ColorCode (低 8 位 al = 颜色字节)
  ; Yellow(0xe) | Black(0)<<4 = 0x0e

  ; ----- 保存颜色代码 -----
  203500: 88 44 24 0f          movb    %al, 0xf(%rsp)
  ; 颜色代码 → [rsp+0xf]

  ; ============================================================
  ; 裸指针空值检查 (debug 模式独有)
  ; 对应: 0xb8000 as *mut Buffer — Rust 插入的空指针检查
  ; ============================================================
  203504: b8 00 80 0b 00       movl    $0xb8000, %eax
  ; eax = 0x000B8000 (VGA 文本模式缓冲区物理地址)

  203509: 48 83 f8 00          cmpq    $0x0, %rax
  ; 比较 rax 和 0 → 检查指针是否为空

  20350d: 0f 94 c0             sete    %al
  ; sete (set if equal): ZF=1 → al=1, ZF=0 → al=0
  ; 即: 如果 rax==0 (空指针) → al=1, 否则 → al=0
  ; 类似 MIPS 的 slt + xori 组合

  203510: 24 ff                andb    $-0x1, %al
  ; al = al & 0xFF → 什么都不做 (恒等变换, debug 模式冗余)

  203512: 34 ff                xorb    $-0x1, %al
  ; al = al ^ 0xFF → 按位取反
  ; 如果之前 al=1(空指针) → al=0xFE (非零)
  ; 如果之前 al=0(非空)   → al=0xFF (非零)

  203514: a8 01                testb   $0x1, %al
  ; testb: 检查 al & 1, 只设标志位
  ; 空指针 → al=0xFE → 0xFE & 1 = 0 → ZF=1
  ; 非空   → al=0xFF → 0xFF & 1 = 1 → ZF=0

  203516: 75 02                jne     0x20351a <print_something+0x2a>
  ; jne: ZF=0 (非空指针) → 跳转到正常代码
  ; ZF=1 (空指针) → 继续往下, 调用 panic

  203518: eb 5b                jmp     0x203575 <print_something+0x85>
  ; 跳到 panic

  ; ============================================================
  ; ✅ 指针非空 → 构造 Writer 结构体并输出
  ; ============================================================
  ; Writer 布局: [buffer:8][column:8][color:1], 合计 17 字节
  ; 栈上: [rsp+0x10]=buffer, [rsp+0x18]=column, [rsp+0x20]=color

  ; ---- Writer.color_code = 之前算好的颜色 ----
  20351a: 8a 44 24 0f          movb    0xf(%rsp), %al
  ; al = 颜色代码 (0x0e)

  ; ---- Writer.column_position = 0 ----
  20351e: 48 c7 44 24 18 00 00 00 00   movq    $0x0, 0x18(%rsp)
  ; [rsp+0x18] = 0 → column_position = 0

  ; ---- Writer.color_code (正式写入) ----
  203527: 88 44 24 20          movb    %al, 0x20(%rsp)
  ; [rsp+0x20] = color_code

  ; ---- Writer.buffer = 0xB8000 ----
  20352b: b8 00 80 0b 00       movl    $0xb8000, %eax     ; eax = 0xB8000
  203530: 48 89 44 24 10       movq    %rax, 0x10(%rsp)
  ; [rsp+0x10] = 0xB8000 → buffer 指针字段

  ; ============================================================
  ; writer.write_byte(b'H');   // 0x48 = 'H'
  ; ============================================================
  203535: 48 8d 7c 24 10       leaq    0x10(%rsp), %rdi
  ; rdi = rsp + 0x10 = &writer (指向栈上 Writer 结构体的起始)
  ; leaq: 只算地址不访存, 等价 MIPS: addi $a0, $sp, 16

  20353a: be 48 00 00 00       movl    $0x48, %esi
  ; esi = 0x48 = 'H'

  20353f: e8 ec fd ff ff       callq   Writer::write_byte(&mut writer, b'H')

  ; ============================================================
  ; writer.write_string("ello ");
  ; 字符串数据在只读数据段 .rodata (地址 0x200e6f)
  ; ============================================================
  203544: 48 8d 7c 24 10       leaq    0x10(%rsp), %rdi
  ; rdi = &writer (参数1)

  203549: 48 8d 35 1f d9 ff ff leaq    -0x26e1(%rip), %rsi
  ; rsi = rip - 0x26e1 = 0x203550 - 0x26e1 = 0x200e6f
  ; 这是 "ello " 字符串在内存中的地址
  ; RIP 相对寻址: 让代码与加载地址无关 (位置无关代码 PIC)

  203550: ba 05 00 00 00       movl    $0x5, %edx
  ; edx = 5 = "ello " 的字节长度

  203555: e8 c6 fe ff ff       callq   Writer::write_string

  ; ============================================================
  ; writer.write_string("Wöwwwrld!");
  ; ============================================================
  20355a: 48 8d 7c 24 10       leaq    0x10(%rsp), %rdi    ; &writer
  20355f: 48 8d 35 0e d9 ff ff leaq    -0x26f2(%rip), %rsi ; 字符串地址
  203566: ba 0a 00 00 00       movl    $0xa, %edx
  ; edx = 10 = "Wöwwwrld!" 的字节长度
  ; 注意: 'ö' 是 UTF-8 编码, 占 2 字节 (0xC3 0xB6)

  20356b: e8 b0 fe ff ff       callq   Writer::write_string

  ; ===== 清理栈帧并返回 =====
  203570: 48 83 c4 28          addq    $0x28, %rsp
  ; 释放 40 字节栈空间

  203574: c3                   retq
  ; 返回 _start

  ; ===== 空指针 panic 路径 (0x203575) =====
  203575: 48 8d 3d 54 d1 00 00 leaq    0xd154(%rip), %rdi
  ; 错误信息字符串地址

  20357c: e8 a0 01 00 00       callq   core::panicking::panic_null_pointer_dereference
  ; 调用 panic, 不会返回
```

---

## 一图看懂调用链

```
_start
  ├── call  print_something
  │     ├── call  ColorCode::new(Yellow=14, Black=0)
  │     ├── call  write_byte(&writer, 'H')
  │     │     └── [cmp '\n'?] [cmp col>=80?]
  │     │           → *(0xB8000 + 0xF00 + col*2) = 'H'
  │     │           → *(0xB8000 + 0xF00 + col*2 + 1) = 颜色码
  │     │           → column_position++
  │     ├── call  write_string(&writer, "ello ")
  │     │     └── 循环: next_byte → match → write_byte (×5)
  │     └── call  write_string(&writer, "Wöwwwrld!")
  │           └── 循环: next_byte → match → write_byte (×10, 'ö' = 0xC3 0xB6)
  └── jmp  $     (死循环)

panic → rust_begin_unwind → jmp $ (死循环)
```

---

## 重点回顾: 二维数组寻址优化

源码中写入 VGA 缓冲区的最核心操作:

```rust
let row = BUFFER_HEIGHT - 1;   // = 24  (编译期常量)
let col = self.column_position; // = 运行时值 (0~79)
self.buffer.chars[row][col] = ScreenChar { ... };
```

在汇编中被编译成**一条指令**完成二维索引计算:

```asm
movb  %dil,  0xf00(%rcx,%rdx,2)   ; 写 ASCII 字符
movb  %sil,  0xf01(%rcx,%rdx,2)   ; 写颜色码
```

地址 = **基址** + **列索引 × 2(每字符2字节)** + **行偏移 0xF00(24×80×2)**

`0xF00 = 3840` 这个值完全由编译器在编译期算出 (row × width × sizeof(ScreenChar))，运行时零开销。这就是 Rust/LLVM 对二维数组的优化能力。
