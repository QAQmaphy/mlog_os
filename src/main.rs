#![no_std] //不链接rust标准库
#![no_main] //禁用所有rust层级的入口点
#![reexport_test_harness_main = "test_main"]
#![feature(custom_test_frameworks)]
#![test_runner(mlog_os::test_runner)]

use core::panic::PanicInfo;
use mlog_os::println;

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    println!("{}", _info);
    loop {}
}

#[cfg(test)]
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    mlog_os::test_panic_handler(info)
}
//使用no_mangle来实现禁用名称重整,来保证编译器输出一个_start的函数
//使用"C"来保证编译器使用c语言的调用约定
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    println!("helloooo");
    mlog_os::init();
    x86_64::instructions::interrupts::int3();
    #[cfg(test)]
    test_main();
    println!("work");
    loop {}
}
