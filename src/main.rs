#![no_std] //不链接rust标准库
#![no_main] //禁用所有rust层级的入口点

mod vga_buffer;
use core::panic::PanicInfo;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}

static HELLO: &[u8] = b"Fuck Mircosoft!";

//使用no_mangle来实现禁用名称重整,来保证编译器输出一个_start的函数
//使用"C"来保证编译器使用c语言的调用约定
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    vga_buffer::print_something();
    loop {}
}
